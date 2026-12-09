//! The watch battery: `POST /api/device/battery` (validation, duplicates, users) and
//! `GET /api/watch/battery` (merge of both sources, thinning, activities, stats), against
//! hand-made rows. Synthetic data only.

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use nimrag_server::derived::{rank_key, src_id};
use serde_json::{json, Value};

/// Pinned to Thursday 2026-11-19 20:00 in Copenhagen (UTC+1), owner signed in, zone set.
async fn setup() -> (Env, String) {
    let e = env_at(cph(2026, 11, 19, 20, 0)).await;
    let cookie = e.login().await;
    let (s, _) = e
        .send(
            &cookie,
            Method::PATCH,
            "/api/settings",
            json!({ "timezone": "Europe/Copenhagen" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    (e, cookie)
}

async fn post(e: &Env, token: Option<&str>, body: Value) -> (StatusCode, Value) {
    use axum::{
        body::Body,
        http::{header, Request},
    };
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/device/battery")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let resp = e
        .app
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn reading(ts_s: i64, percent: f64) -> Value {
    json!({ "ts_ms": ts_s * 1000, "percent": percent })
}

async fn sync_row(e: &Env, ts: i64, percent: f64) {
    e.exec(&format!(
        "INSERT INTO watch_battery (user_id, ts, percent) VALUES ({}, {ts}, {percent})",
        e.user_id
    ))
    .await;
}

async fn fit_row(e: &Env, ts: i64, percent: f64) {
    e.exec(&format!(
        "INSERT INTO battery (user_id, ts, percent, src) VALUES ({}, {ts}, {percent}, 1)",
        e.user_id
    ))
    .await;
}

/// An activity of the data user from `start` for `secs` seconds.
async fn activity(e: &Env, c: char, start: i64, secs: i64) -> String {
    let sha = c.to_string().repeat(64);
    let end = start + secs;
    e.exec(&format!(
        "INSERT INTO files (sha256, size, received_at, source) VALUES ('{sha}', 1, '2026-11-19T00:00:00.000Z', 'watch')"
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO file_owners (sha256, user_id) VALUES ('{sha}', {})",
        e.user_id
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO sources (sha256, src_id, ok, last_ts, msg_count, rank_key) VALUES ('{sha}', {}, 1, {end}, 1, '{}')",
        src_id(&sha),
        rank_key(true, Some(end), 1)
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO activities (sha256, activity_key, ts, start_ts, local_offset_s, total_timer_s, num_sessions, sport, sport_name)
         VALUES ('{sha}', 'k:{c}', {end}, {start}, 3600, {secs}, 1, 1, 'running')"
    ))
    .await;
    sha
}

fn at(day: u32, h: u32, m: u32) -> i64 {
    cph(2026, 11, day, h, m)
}

#[tokio::test]
async fn upload_stores_readings_once_and_answers_the_new_count() {
    let (e, _) = setup().await;
    let token = e.token_for(e.user_id).await;
    let now = e.now();
    let (s, j) = post(
        &e,
        Some(&token),
        json!({ "readings": [reading(now - 600, 80.0), reading(now - 300, 79.0)] }),
    )
    .await;
    assert_eq!((s, j["stored"].as_u64()), (StatusCode::OK, Some(2)));
    let (s, j) = post(
        &e,
        Some(&token),
        json!({ "readings": [reading(now - 300, 79.0), reading(now - 10, 78.0)] }),
    )
    .await;
    assert_eq!((s, j["stored"].as_u64()), (StatusCode::OK, Some(1)));
    // Milliseconds are cut to seconds; a second reading in the same second is a duplicate.
    let (_, j) = post(
        &e,
        Some(&token),
        json!({ "readings": [{ "ts_ms": (now - 10) * 1000 + 999, "percent": 70.0 }] }),
    )
    .await;
    assert_eq!(j["stored"], 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watch_battery WHERE user_id = ?")
        .bind(e.user_id)
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert_eq!(n, 3);
    // An empty list is fine.
    let (s, j) = post(&e, Some(&token), json!({ "readings": [] })).await;
    assert_eq!((s, j["stored"].as_u64()), (StatusCode::OK, Some(0)));
}

#[tokio::test]
async fn upload_validates_and_stores_nothing_when_one_reading_is_bad() {
    let (e, _) = setup().await;
    let token = e.token_for(e.user_id).await;
    let now = e.now();
    let bad = [
        json!([reading(now, 100.5)]),
        json!([reading(now, -0.5)]),
        json!([reading(now - 401 * 86_400, 50.0)]),
        json!([reading(now + 601, 50.0)]),
        json!([reading(now - 60, 50.0), reading(now + 3600, 50.0)]),
    ];
    for readings in bad {
        let (s, _) = post(&e, Some(&token), json!({ "readings": readings })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{readings}");
    }
    let many: Vec<Value> = (0..1001).map(|i| reading(now - 2000 + i, 50.0)).collect();
    let (s, _) = post(&e, Some(&token), json!({ "readings": many })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let ok: Vec<Value> = (0..1000).map(|i| reading(now - 2000 + i, 50.0)).collect();
    let (s, j) = post(&e, Some(&token), json!({ "readings": ok })).await;
    assert_eq!((s, j["stored"].as_u64()), (StatusCode::OK, Some(1000)));
    let (s, _) = post(&e, Some(&token), json!({ "nope": 1 })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Edges: 10 minutes ahead and 400 days back are still accepted.
    let (s, _) = post(
        &e,
        Some(&token),
        json!({ "readings": [reading(now + 600, 1.0), reading(now - 400 * 86_400, 99.0)] }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watch_battery")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert_eq!(n, 1002, "the rejected calls stored nothing");
}

#[tokio::test]
async fn upload_needs_a_device_token_with_a_user() {
    let (e, cookie) = setup().await;
    let body = json!({ "readings": [reading(e.now() - 60, 50.0)] });
    let (s, _) = post(&e, None, body.clone()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = post(&e, Some("not-a-token"), body.clone()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let unassigned = nimrag_server::tokens::create(&e.pool, "phone", None)
        .await
        .unwrap()
        .1;
    let (s, _) = post(&e, Some(&unassigned), body.clone()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // A session cookie is not a device token.
    let (s, _, _) = e
        .call(
            Method::POST,
            "/api/device/battery",
            Some(&cookie),
            true,
            Some(body),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn readings_belong_to_the_token_user() {
    let (e, cookie) = setup().await;
    let other = e.add_user("anna", nimrag_server::users::Role::User).await;
    let token = e.token_for(other).await;
    let (s, _) = post(
        &e,
        Some(&token),
        json!({ "readings": [reading(e.now() - 60, 41.0)] }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let j = e
        .get(&cookie, "/api/watch/battery?from=2026-11-19&to=2026-11-19")
        .await;
    assert_eq!(j["points"].as_array().unwrap().len(), 0);
    assert!(j["stats"]["latest"].is_null());
}

#[tokio::test]
async fn empty_range_has_no_points_and_null_stats() {
    let (e, c) = setup().await;
    let j = e.get(&c, "/api/watch/battery").await;
    assert_eq!(j["sample"], false);
    assert_eq!(
        (j["from"].as_str(), j["to"].as_str(), j["today"].as_str()),
        (Some("2026-11-13"), Some("2026-11-19"), Some("2026-11-19"))
    );
    assert_eq!(j["points"], json!([]));
    assert_eq!(j["activities"], json!([]));
    assert!(j["stats"]["per_day_between_activities"].is_null());
    assert!(j["stats"]["per_hour_in_activities"].is_null());
    assert!(j["stats"]["latest"].is_null());
}

#[tokio::test]
async fn needs_a_signed_in_data_user_and_checks_the_range() {
    let (e, c) = setup().await;
    let (s, _, _) = e
        .call(Method::GET, "/api/watch/battery", None, false, None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    for uri in [
        "/api/watch/battery?from=2026-11-19&to=2026-11-18",
        "/api/watch/battery?from=nope",
        "/api/watch/battery?from=2025-01-01&to=2026-11-19",
    ] {
        let (s, _, _) = e.call(Method::GET, uri, Some(&c), false, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{uri}");
    }
}

#[tokio::test]
async fn merges_both_sources_sorted_with_their_origin() {
    let (e, c) = setup().await;
    sync_row(&e, at(18, 8, 0), 90.0).await;
    sync_row(&e, at(18, 20, 0), 88.0).await;
    fit_row(&e, at(18, 12, 0), 89.0).await;
    // Same second in both: the sync reading wins.
    fit_row(&e, at(18, 20, 0), 87.0).await;
    // Outside the range (the day before) and in the future of the range end.
    sync_row(&e, at(16, 8, 0), 99.0).await;
    let j = e
        .get(&c, "/api/watch/battery?from=2026-11-18&to=2026-11-19")
        .await;
    let pts: Vec<(String, f64, String)> = j["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["ts"].as_str().unwrap().to_owned(),
                p["percent"].as_f64().unwrap(),
                p["origin"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        pts,
        vec![
            ("2026-11-18T08:00:00+01:00".into(), 90.0, "sync".into()),
            ("2026-11-18T12:00:00+01:00".into(), 89.0, "activity".into()),
            ("2026-11-18T20:00:00+01:00".into(), 88.0, "sync".into()),
        ]
    );
    // Latest is over everything, whatever the range.
    assert_eq!(j["stats"]["latest"]["percent"], 88.0);
    assert_eq!(j["stats"]["latest"]["ts"], "2026-11-18T20:00:00+01:00");
}

#[tokio::test]
async fn thins_to_at_most_1500_points_keeping_the_ends() {
    let (e, c) = setup().await;
    let start = at(19, 0, 0);
    let mut sql = String::new();
    for i in 0..3000 {
        sql.push_str(&format!(
            "INSERT INTO watch_battery (user_id, ts, percent) VALUES ({}, {}, {});",
            e.user_id,
            start + i * 20,
            90.0 - (i as f64) / 100.0
        ));
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&e.pool)
        .await
        .unwrap();
    let j = e
        .get(&c, "/api/watch/battery?from=2026-11-19&to=2026-11-19")
        .await;
    let pts = j["points"].as_array().unwrap();
    assert!(pts.len() <= 1500 && pts.len() > 1000, "{}", pts.len());
    assert_eq!(pts[0]["percent"], 90.0);
    assert_eq!(pts.last().unwrap()["percent"], 90.0 - 2999.0 / 100.0);
    // The figures use every reading, not the thinned ones: 30 % over 16 h 39 m 40 s.
    let per_day = j["stats"]["per_day_between_activities"].as_f64().unwrap();
    assert_eq!(per_day, 43.2);
}

#[tokio::test]
async fn lists_the_activities_of_the_range_and_figures_around_them() {
    let (e, c) = setup().await;
    // 17 Nov 08:00 to 18 Nov 08:00 steady 1 % per 6 h (4 %/day) with no activity.
    for i in 0..=4 {
        sync_row(&e, at(17, 8, 0) + i * 6 * 3600, 95.0 - i as f64).await;
    }
    // An hour-long run on the 18th from 10:00; the watch dropped 6 % during it.
    let sha = activity(&e, 'a', at(18, 10, 0), 3600).await;
    fit_row(&e, at(18, 10, 0), 91.0).await;
    fit_row(&e, at(18, 10, 30), 88.0).await;
    fit_row(&e, at(18, 11, 0), 85.0).await;
    // One activity outside the range.
    activity(&e, 'b', at(10, 10, 0), 3600).await;

    let j = e
        .get(&c, "/api/watch/battery?from=2026-11-17&to=2026-11-18")
        .await;
    let acts = j["activities"].as_array().unwrap();
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0]["id"], sha.as_str());
    assert_eq!(acts[0]["kind"], "running");
    assert_eq!(acts[0]["start"], "2026-11-18T10:00:00+01:00");
    assert_eq!(acts[0]["end"], "2026-11-18T11:00:00+01:00");
    // Inside the run: 6 % in one hour.
    assert_eq!(j["stats"]["per_hour_in_activities"], 6.0);
    // Between: the four 6 h stretches (4 % in 24 h) and 08:00 -> 10:00 on the 18th (91 to 91, so
    // no drop, and it ends where the run starts: it does not touch it): 4 % over 26 h, 3.7 a day.
    assert_eq!(j["stats"]["per_day_between_activities"], 3.7);
    assert_eq!(j["stats"]["latest"]["percent"], 85.0);
}

#[tokio::test]
async fn a_charge_is_not_counted_as_drain() {
    let (e, c) = setup().await;
    sync_row(&e, at(18, 0, 0), 60.0).await;
    sync_row(&e, at(18, 12, 0), 58.0).await;
    sync_row(&e, at(18, 13, 0), 100.0).await; // charging
    sync_row(&e, at(19, 1, 0), 98.0).await;
    let j = e
        .get(&c, "/api/watch/battery?from=2026-11-18&to=2026-11-19")
        .await;
    // 2 % + 2 % over 24 h of usable stretches.
    assert_eq!(j["stats"]["per_day_between_activities"], 4.0);
}

#[tokio::test]
async fn devices_shows_the_newest_of_both_sources() {
    let (e, c) = setup().await;
    fit_row(&e, at(18, 12, 0), 70.0).await;
    let j = e.get(&c, "/api/devices").await;
    assert_eq!(j["watch"]["battery_percent"], 70.0);
    sync_row(&e, at(19, 8, 0), 66.0).await;
    let j = e.get(&c, "/api/devices").await;
    assert_eq!(j["watch"]["battery_percent"], 66.0);
}
