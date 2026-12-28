//! The watch battery over time.
//!
//! * `POST /api/device/battery` (device token): the phone sends the watch's level as it read it
//!   at each sync, `{"readings":[{"ts_ms":..,"percent":..}]}`. At most [`MAX_READINGS`] per call;
//!   percent 0 to 100; the time within the last [`MAX_AGE_DAYS`] days and not more than
//!   [`MAX_FUTURE_S`] seconds ahead. A reading already stored is ignored. Answers `{"stored": n}`
//!   with n the rows that were new.
//! * `GET /api/watch/battery?from&to` (signed-in user, local dates): the readings of both sources
//!   (`watch_battery`, origin `sync`, and the FIT `battery` table, origin `activity`) merged,
//!   thinned to at most [`MAX_POINTS`], the activities of the range for shading, and the
//!   drain figures from [`stats`].
//!
//! The arithmetic is in [`stats`] and [`thin`], plain functions with unit tests.

use super::{round1, ApiJson, Ctx, RangeParams};
use crate::api::{ApiError, AppState, Device};
use crate::auth::DataUser;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

type Res<T> = Result<T, ApiError>;

/// Most readings one `POST /api/device/battery` call may carry.
pub const MAX_READINGS: usize = 1000;
/// Oldest reading accepted, in days before now.
pub const MAX_AGE_DAYS: i64 = 400;
/// How far ahead of the server's clock a reading may be, in seconds.
pub const MAX_FUTURE_S: i64 = 600;
/// Most points one `GET /api/watch/battery` answer carries.
pub const MAX_POINTS: usize = 1500;
/// Between activities: less than this many hours of usable stretches gives no figure.
pub const MIN_HOURS_BETWEEN: f64 = 12.0;
/// During activities: less than this many hours of usable stretches gives no figure.
pub const MIN_HOURS_IN_ACTIVITY: f64 = 0.5;
/// Two readings further apart than this are not one stretch (a charge may hide in the gap).
/// Three days, so the stretch from one activity's last reading to the next activity's first
/// counts while the watch only records its level inside activities.
pub const MAX_GAP_S: i64 = 72 * 3600;
/// A stretch still counts as "between activities" when activities take up at most this much of
/// it (the tail of the activity a reading was taken in, the start of the next one).
pub const MAX_ACTIVITY_IN_GAP_S: i64 = 30 * 60;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/device/battery", post(store))
        .route("/api/watch/battery", get(battery))
}

// ---- POST /api/device/battery -----------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct BatteryReading {
    /// Unix milliseconds.
    pub ts_ms: i64,
    pub percent: f64,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryUpload {
    pub readings: Vec<BatteryReading>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryStored {
    /// Readings that were new (the others were already here).
    pub stored: u32,
}

/// Why one reading is not acceptable, or `None` when it is.
pub fn reading_problem(r: &BatteryReading, now: i64) -> Option<String> {
    if !r.percent.is_finite() || !(0.0..=100.0).contains(&r.percent) {
        return Some("percent must be between 0 and 100".into());
    }
    let ts = r.ts_ms.div_euclid(1000);
    if ts < now - MAX_AGE_DAYS * 86_400 {
        return Some(format!("a reading is older than {MAX_AGE_DAYS} days"));
    }
    if ts > now + MAX_FUTURE_S {
        return Some("a reading is in the future".into());
    }
    None
}

/// Check one upload against the rules; the error says which one broke.
pub fn validate(readings: &[BatteryReading], now: i64) -> Result<(), String> {
    if readings.len() > MAX_READINGS {
        return Err(format!("at most {MAX_READINGS} readings per call"));
    }
    match readings.iter().find_map(|r| reading_problem(r, now)) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// Store readings for a user; returns how many were new. Used by the endpoint and by the
/// phone's own copy (`embedded`).
pub async fn insert(pool: &SqlitePool, uid: i64, readings: &[BatteryReading]) -> Res<u32> {
    let mut tx = pool.begin().await?;
    let mut stored = 0u32;
    for r in readings {
        let done = sqlx::query(
            "INSERT OR IGNORE INTO watch_battery (user_id, ts, percent) VALUES (?, ?, ?)",
        )
        .bind(uid)
        .bind(r.ts_ms.div_euclid(1000))
        .bind(r.percent)
        .execute(&mut *tx)
        .await?;
        stored += u32::try_from(done.rows_affected()).unwrap_or(0);
    }
    tx.commit().await?;
    Ok(stored)
}

async fn store(
    device: Device,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<BatteryUpload>,
) -> Res<Json<BatteryStored>> {
    let uid = device.user_id.ok_or_else(|| {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "this device token is not assigned to a user",
        )
    })?;
    validate(&req.readings, state.now()).map_err(ApiError::bad_request)?;
    let stored = insert(&state.pool, uid, &req.readings).await?;
    Ok(Json(BatteryStored { stored }))
}

// ---- the arithmetic ---------------------------------------------------------------

/// One level reading, Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub ts: i64,
    pub percent: f64,
    pub from_activity: bool,
}

/// An activity stretch, Unix seconds (`start < end`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    /// Average drop per 24 hours (percentage points, positive) over the stretches between
    /// readings that are (almost) free of activities and show no charging; `None` under 12 hours
    /// of them.
    pub per_day_between_activities: Option<f64>,
    /// The same per hour, over the stretches between two readings inside one activity;
    /// `None` under half an hour of them.
    pub per_hour_in_activities: Option<f64>,
}

/// Drain figures from readings sorted by time.
///
/// Each pair of neighbouring readings is one stretch. A stretch that rises is charging and is
/// left out, as is one longer than [`MAX_GAP_S`] or with no time in it. A stretch with both
/// readings inside one activity counts for "during activities"; one in which activities take up
/// at most [`MAX_ACTIVITY_IN_GAP_S`] and at most a tenth of its time counts for "between" (so the
/// stretch from one activity's last reading to the next one's first counts); any other is left
/// out. A figure
/// is the sum of the drops over the sum of the hours, scaled to 24 hours for the daily one.
pub fn stats(points: &[Point], activities: &[Span]) -> Stats {
    let (mut drop_between, mut secs_between) = (0.0_f64, 0_i64);
    let (mut drop_in, mut secs_in) = (0.0_f64, 0_i64);
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let gap = b.ts - a.ts;
        if gap <= 0 || gap > MAX_GAP_S || b.percent > a.percent {
            continue;
        }
        let drop = a.percent - b.percent;
        let inside = activities.iter().any(|s| a.ts >= s.start && b.ts <= s.end);
        let busy: i64 = activities
            .iter()
            .map(|s| (b.ts.min(s.end) - a.ts.max(s.start)).max(0))
            .sum();
        if inside {
            drop_in += drop;
            secs_in += gap;
        } else if busy <= MAX_ACTIVITY_IN_GAP_S && busy * 10 <= gap {
            drop_between += drop;
            secs_between += gap;
        }
    }
    let hours = |s: i64| s as f64 / 3600.0;
    Stats {
        per_day_between_activities: (hours(secs_between) >= MIN_HOURS_BETWEEN)
            .then(|| round1(drop_between / hours(secs_between) * 24.0)),
        per_hour_in_activities: (hours(secs_in) >= MIN_HOURS_IN_ACTIVITY)
            .then(|| round1(drop_in / hours(secs_in))),
    }
}

/// At most `max` points: every n-th one, the first and the last always kept.
pub fn thin<T: Clone>(points: &[T], max: usize) -> Vec<T> {
    if points.len() <= max || max < 2 {
        return points.to_vec();
    }
    // ceil(len / step) <= max - 1, plus the last one.
    let step = points.len().div_ceil(max - 1);
    let mut out: Vec<T> = points.iter().step_by(step).cloned().collect();
    let last = points.len() - 1;
    if !last.is_multiple_of(step) {
        out.push(points[last].clone());
    }
    out
}

/// The two sources merged, sorted; at the same second the sync reading wins.
pub fn merge(sync: Vec<(i64, f64)>, activity: Vec<(i64, f64)>) -> Vec<Point> {
    let mut all: Vec<Point> = sync
        .into_iter()
        .map(|(ts, percent)| Point {
            ts,
            percent,
            from_activity: false,
        })
        .chain(activity.into_iter().map(|(ts, percent)| Point {
            ts,
            percent,
            from_activity: true,
        }))
        .collect();
    // Stable: the sync readings come first, so `dedup_by_key` keeps them.
    all.sort_by_key(|p| p.ts);
    all.dedup_by_key(|p| p.ts);
    all
}

// ---- GET /api/watch/battery -------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum BatteryOrigin {
    /// Read by the phone at a sync.
    Sync,
    /// From an activity file.
    Activity,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryPoint {
    /// RFC 3339 in the owner's zone.
    pub ts: String,
    pub percent: f64,
    pub origin: BatteryOrigin,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryActivity {
    pub id: String,
    pub kind: String,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryLatest {
    pub ts: String,
    pub percent: f64,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryStats {
    /// Average drop per 24 hours between activities (positive number); `null` with too little
    /// data (under 12 hours of stretches without activity or charging).
    pub per_day_between_activities: Option<f64>,
    /// Average drop per hour inside activities (positive number); `null` with too little data.
    pub per_hour_in_activities: Option<f64>,
    /// The newest reading the server holds, whatever the range.
    pub latest: Option<BatteryLatest>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct BatteryResponse {
    pub sample: bool,
    pub from: String,
    pub to: String,
    pub today: String,
    pub points: Vec<BatteryPoint>,
    pub activities: Vec<BatteryActivity>,
    pub stats: BatteryStats,
}

/// The newest reading of both sources.
pub async fn latest(pool: &SqlitePool, uid: i64) -> Res<Option<(i64, f64)>> {
    let newest: Option<(i64, f64)> = sqlx::query_as(
        "SELECT ts, percent FROM (
             SELECT ts, percent FROM watch_battery WHERE user_id = ?1
             UNION ALL
             SELECT ts, percent FROM battery WHERE user_id = ?1 AND ts IS NOT NULL
         ) ORDER BY ts DESC LIMIT 1",
    )
    .bind(uid)
    .fetch_optional(pool)
    .await?;
    Ok(newest)
}

/// `(sha256, sport name, start, end timestamp, timer seconds)` of an activity.
type ActivityRow = (
    String,
    Option<String>,
    i64,
    Option<i64>,
    Option<f64>,
    String,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

async fn battery(
    user: DataUser,
    State(state): State<AppState>,
    Query(p): Query<RangeParams>,
) -> Res<Json<BatteryResponse>> {
    let ctx = Ctx::new(&state, user.id).await?;
    let (from, to) = ctx.range(&p)?;
    let (lo, hi) = (ctx.day_bounds(from).0, ctx.day_bounds(to).1);

    let sync: Vec<(i64, f64)> = sqlx::query_as(
        "SELECT ts, percent FROM watch_battery WHERE user_id = ? AND ts >= ? AND ts < ? ORDER BY ts",
    )
    .bind(ctx.uid)
    .bind(lo)
    .bind(hi)
    .fetch_all(&ctx.pool)
    .await?;
    let activity: Vec<(i64, f64)> = sqlx::query_as(
        "SELECT ts, percent FROM battery WHERE user_id = ? AND ts >= ? AND ts < ? ORDER BY ts",
    )
    .bind(ctx.uid)
    .bind(lo)
    .bind(hi)
    .fetch_all(&ctx.pool)
    .await?;
    let points = merge(sync, activity);

    // The activities that touch the range. The end is the file's own timestamp; the timer time
    // is the fallback when that is missing or not after the start.
    let rows: Vec<ActivityRow> = sqlx::query_as(
        "SELECT sha256, sport_name, start_ts, ts, total_timer_s, COALESCE(activity_key, sha256),
                sport, sub_sport, sub_sport_name, watch_name FROM activities_current
         WHERE user_id = ? AND start_ts IS NOT NULL AND start_ts < ? ORDER BY start_ts",
    )
    .bind(ctx.uid)
    .bind(hi)
    .fetch_all(&ctx.pool)
    .await?;
    let mut spans = Vec::new();
    let mut activities = Vec::new();
    let types = ctx.types().await?;
    for (id, sport_name, start, ts, timer, ident, sport, sub, sub_name, watch_name) in rows {
        let end = ts
            .filter(|t| *t > start)
            .or_else(|| timer.map(|t| start + t.round() as i64))
            .filter(|e| *e > start);
        let Some(end) = end else { continue };
        if end <= lo {
            continue;
        }
        spans.push(Span { start, end });
        activities.push(BatteryActivity {
            id,
            // The type key the owner sees; a sport nobody names keeps the watch's own word.
            kind: {
                let e = types.resolve(&crate::web_api::activity_types::Code {
                    ident: &ident,
                    sport,
                    sport_name: sport_name.as_deref(),
                    sub,
                    sub_name: sub_name.as_deref(),
                    watch_name: watch_name.as_deref(),
                });
                match (e.from, sport_name) {
                    (crate::web_api::activity_types::TypeFrom::Unknown, Some(n)) => n,
                    (crate::web_api::activity_types::TypeFrom::Unknown, None) => "activity".into(),
                    _ => e.key.to_owned(),
                }
            },
            start: ctx.ts(start),
            end: ctx.ts(end),
        });
    }

    let figures = stats(&points, &spans);
    let latest = latest(&ctx.pool, ctx.uid).await?;
    let shown: Vec<BatteryPoint> = thin(&points, MAX_POINTS)
        .into_iter()
        .map(|p| BatteryPoint {
            ts: ctx.ts(p.ts),
            percent: p.percent,
            origin: if p.from_activity {
                BatteryOrigin::Activity
            } else {
                BatteryOrigin::Sync
            },
        })
        .collect();
    Ok(Json(BatteryResponse {
        sample: ctx.sample(),
        from: crate::settings::date_string(from),
        to: crate::settings::date_string(to),
        today: crate::settings::date_string(ctx.today()),
        points: shown,
        activities,
        stats: BatteryStats {
            per_day_between_activities: figures.per_day_between_activities,
            per_hour_in_activities: figures.per_hour_in_activities,
            latest: latest.map(|(ts, percent)| BatteryLatest {
                ts: ctx.ts(ts),
                percent,
            }),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(ts: i64, percent: f64) -> Point {
        Point {
            ts,
            percent,
            from_activity: false,
        }
    }
    const H: i64 = 3600;

    #[test]
    fn steady_drain_between_activities_is_scaled_to_a_day() {
        // 1 % every 6 h over 24 h: 4 % in 24 h.
        let pts: Vec<Point> = (0..=4).map(|i| p(i * 6 * H, 100.0 - i as f64)).collect();
        let s = stats(&pts, &[]);
        assert_eq!(s.per_day_between_activities, Some(4.0));
        assert_eq!(s.per_hour_in_activities, None);
    }

    #[test]
    fn under_twelve_hours_gives_no_daily_figure() {
        let pts = [p(0, 90.0), p(11 * H, 88.0)];
        assert_eq!(stats(&pts, &[]).per_day_between_activities, None);
        let pts = [p(0, 90.0), p(12 * H, 88.0)];
        assert_eq!(stats(&pts, &[]).per_day_between_activities, Some(4.0));
    }

    #[test]
    fn rises_are_charging_and_ignored() {
        // 12 h losing 1 %, a charge from 89 to 100, then 12 h losing 1 % again.
        let pts = [
            p(0, 90.0),
            p(12 * H, 89.0),
            p(13 * H, 100.0),
            p(25 * H, 99.0),
        ];
        // The two 12 h stretches count (1 % each), the 1 h charge is skipped: 2 % in 24 h.
        assert_eq!(stats(&pts, &[]).per_day_between_activities, Some(2.0));
    }

    #[test]
    fn stretches_touching_an_activity_are_left_out_of_the_daily_figure() {
        let pts = [
            p(0, 90.0),
            p(12 * H, 88.0),
            p(14 * H, 80.0),
            p(26 * H, 78.0),
        ];
        // An activity from 12:30 to 13:30 sits inside the 12..14 h stretch.
        let act = [Span {
            start: 12 * H + 1800,
            end: 13 * H + 1800,
        }];
        let s = stats(&pts, &act);
        // 0..12 h: 2 %, 14..26 h: 2 %; over 24 h that is 4 % a day.
        assert_eq!(s.per_day_between_activities, Some(4.0));
        // Neither of its readings is inside the activity.
        assert_eq!(s.per_hour_in_activities, None);
    }

    #[test]
    fn the_stretch_from_one_activity_to_the_next_counts_between() {
        // Readings only inside two activities, 30 h apart (the watch's own FIT readings).
        let act = [
            Span { start: 0, end: H },
            Span {
                start: 31 * H,
                end: 32 * H,
            },
        ];
        let pts = [
            p(0, 90.0),
            p(H - 300, 84.0),
            p(31 * H + 300, 79.0),
            p(32 * H, 73.0),
        ];
        let s = stats(&pts, &act);
        // 84 -> 79 over 30 h (with 10 min of activity in it): 4 % a day.
        assert_eq!(s.per_day_between_activities, Some(4.0));
    }

    #[test]
    fn inside_an_activity_gives_percent_per_hour() {
        let act = [Span {
            start: 0,
            end: 2 * H,
        }];
        let pts = [p(0, 90.0), p(H, 84.0), p(2 * H, 78.0)];
        let s = stats(&pts, &act);
        assert_eq!(s.per_hour_in_activities, Some(6.0));
        assert_eq!(s.per_day_between_activities, None);
    }

    #[test]
    fn too_little_inside_an_activity_gives_none() {
        let act = [Span {
            start: 0,
            end: 2 * H,
        }];
        let pts = [p(0, 90.0), p(600, 89.0)];
        assert_eq!(stats(&pts, &act).per_hour_in_activities, None);
    }

    #[test]
    fn long_gaps_and_equal_times_are_skipped() {
        let pts = [p(0, 90.0), p(73 * H, 60.0), p(73 * H, 59.0)];
        let s = stats(&pts, &[]);
        assert_eq!(s.per_day_between_activities, None);
    }

    #[test]
    fn empty_and_single_inputs() {
        assert_eq!(stats(&[], &[]).per_day_between_activities, None);
        assert_eq!(stats(&[p(0, 50.0)], &[]).per_hour_in_activities, None);
    }

    #[test]
    fn thinning_keeps_first_and_last_and_the_limit() {
        let v: Vec<i64> = (0..10_000).collect();
        let t = thin(&v, MAX_POINTS);
        assert!(t.len() <= MAX_POINTS, "{}", t.len());
        assert_eq!(t[0], 0);
        assert_eq!(*t.last().unwrap(), 9_999);
        assert!(t.windows(2).all(|w| w[0] < w[1]));
        let small: Vec<i64> = (0..MAX_POINTS as i64).collect();
        assert_eq!(thin(&small, MAX_POINTS), small);
        for n in [1501, 1502, 2999, 3000, 3001, 4499] {
            let v: Vec<i64> = (0..n).collect();
            let t = thin(&v, MAX_POINTS);
            assert!(t.len() <= MAX_POINTS, "n={n} gave {}", t.len());
            assert_eq!(*t.last().unwrap(), n - 1);
        }
    }

    #[test]
    fn merge_sorts_and_prefers_the_sync_reading_at_the_same_second() {
        let m = merge(vec![(10, 80.0), (30, 78.0)], vec![(20, 79.0), (30, 77.0)]);
        let got: Vec<(i64, f64, bool)> = m
            .iter()
            .map(|p| (p.ts, p.percent, p.from_activity))
            .collect();
        assert_eq!(
            got,
            vec![(10, 80.0, false), (20, 79.0, true), (30, 78.0, false)]
        );
    }

    #[test]
    fn validation_rules() {
        let now = 1_800_000_000;
        let r = |ts_s: i64, percent: f64| BatteryReading {
            ts_ms: ts_s * 1000,
            percent,
        };
        assert!(validate(
            &[
                r(now, 50.0),
                r(now - 399 * 86_400, 0.0),
                r(now + 600, 100.0)
            ],
            now
        )
        .is_ok());
        assert!(validate(&[r(now, 100.5)], now).is_err());
        assert!(validate(&[r(now, -1.0)], now).is_err());
        assert!(validate(&[r(now, f64::NAN)], now).is_err());
        assert!(validate(&[r(now - 401 * 86_400, 50.0)], now).is_err());
        assert!(validate(&[r(now + 601, 50.0)], now).is_err());
        let many = vec![r(now, 50.0); MAX_READINGS + 1];
        assert!(validate(&many, now).is_err());
        assert!(validate(&many[..MAX_READINGS], now).is_ok());
    }
}
