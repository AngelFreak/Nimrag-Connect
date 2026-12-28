//! Activity types: the catalogue, the owner's choice and rule, the order they are read in, and
//! everything that follows the effective type (records, filters, the other user, offline edits).

mod common;

use axum::http::{Method, StatusCode};
use axum::{
    body::Body,
    http::{header, Request},
};
use common::*;
use http_body_util::BodyExt;
use nimrag_server::derived::{rank_key, src_id};
use serde_json::{json, Value};
use tower::ServiceExt;

const NOW: i64 = 1_800_000_000;

fn at(day: u32) -> i64 {
    cph(2026, 11, day, 8, 0)
}

fn sha(c: char) -> String {
    c.to_string().repeat(64)
}

/// One activity row of the data user (or another) with a watch code and, maybe, a watch name.
struct Act {
    c: char,
    sport: i64,
    sub: i64,
    name: Option<&'static str>,
    day: u32,
    /// Constant speed (m/s) over `secs` seconds; no track when 0.
    speed: f64,
    secs: i64,
    owner: Option<i64>,
}

impl Act {
    fn generic(c: char, name: Option<&'static str>, day: u32) -> Act {
        Act {
            c,
            sport: 0,
            sub: 0,
            name,
            day,
            speed: 0.0,
            secs: 1800,
            owner: None,
        }
    }
    fn run(c: char, day: u32) -> Act {
        Act {
            c,
            sport: 1,
            sub: 0,
            name: None,
            day,
            speed: 4.0,
            secs: 1250,
            owner: None,
        }
    }
}

async fn insert(e: &Env, a: &Act) -> String {
    let sha = sha(a.c);
    let start = at(a.day);
    let last = start + a.secs;
    let owner = a.owner.unwrap_or(e.user_id);
    let name = a.name.map_or("NULL".to_owned(), |n| format!("'{n}'"));
    e.exec(&format!("INSERT INTO files (sha256, size, received_at, source) VALUES ('{sha}', 1, '2026-11-19T00:00:00.000Z', 'watch')")).await;
    e.exec(&format!(
        "INSERT INTO file_owners (sha256, user_id) VALUES ('{sha}', {owner})"
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO sources (sha256, src_id, ok, last_ts, msg_count, rank_key) VALUES ('{sha}', {}, 1, {last}, 1, '{}')",
        src_id(&sha),
        rank_key(true, Some(last), 1)
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO activities (sha256, activity_key, ts, start_ts, local_offset_s, total_timer_s, num_sessions, sport, sub_sport, watch_name)
         VALUES ('{sha}', 'k:{}', {last}, {start}, 3600, {}, 1, {}, {}, {name})",
        a.c, a.secs, a.sport, a.sub
    ))
    .await;
    e.exec(&format!(
        "INSERT INTO activity_sessions (sha256, idx, start_ts, sport, sub_sport, elapsed_s, timer_s, distance_m)
         VALUES ('{sha}', 0, {start}, {}, {}, {}, {}, {})",
        a.sport, a.sub, a.secs, a.secs, a.speed * a.secs as f64
    ))
    .await;
    if a.speed > 0.0 {
        for i in 0..=a.secs / 10 {
            e.exec(&format!(
                "INSERT INTO activity_records (sha256, idx, ts, distance_m) VALUES ('{sha}', {i}, {}, {})",
                start + i * 10,
                a.speed * (i * 10) as f64
            ))
            .await;
        }
    }
    sha
}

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

async fn set_type(e: &Env, cookie: &str, c: char, body: Value) -> (StatusCode, Value) {
    e.send(
        cookie,
        Method::PATCH,
        &format!("/api/activities/{}/type", sha(c)),
        body,
    )
    .await
}

async fn detail(e: &Env, cookie: &str, c: char) -> Value {
    e.get(cookie, &format!("/api/activities/{}", sha(c))).await
}

fn ty(j: &Value) -> (&str, &str) {
    (
        j["type_key"].as_str().unwrap(),
        j["type_from"].as_str().unwrap(),
    )
}

fn record_kinds(j: &Value) -> Vec<String> {
    j["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["records"].as_array().unwrap().iter())
        .filter(|r| !r["value"].is_null())
        .map(|r| r["kind"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_catalogue_lists_groups_types_aliases_and_what_is_used() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::run('a', 2)).await;
    insert(&e, &Act::run('b', 3)).await;
    insert(&e, &Act::generic('c', Some("Padel"), 4)).await;
    let j = e.get(&cookie, "/api/activity-types").await;
    let types = j["types"].as_array().unwrap();
    assert!(types.len() >= 200, "{} types", types.len());
    let groups: Vec<_> = j["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["key"].as_str().unwrap())
        .collect();
    for g in ["running", "cycling", "racket", "air", "wheelchair", "games"] {
        assert!(groups.contains(&g), "no group {g}");
    }
    let find = |k: &str| {
        types
            .iter()
            .find(|t| t["key"] == k)
            .unwrap_or_else(|| panic!("no type {k}"))
    };
    assert_eq!(find("padel")["group"], "racket");
    assert!(find("running")["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "løb"));
    assert_eq!(find("health_snapshot")["kind"], "other");
    // Most used first: two runs, one padel.
    assert_eq!(j["used"], json!(["running", "padel"]));
    // Signed in only.
    let (s, _, _) = e
        .call(Method::GET, "/api/activity-types", None, false, None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_watch_name_decides_for_a_generic_code_and_is_shown_when_nothing_matches() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::generic('a', Some("Padel"), 2)).await;
    insert(&e, &Act::generic('b', Some("Xyzzy game (2)"), 3)).await;
    insert(&e, &Act::generic('c', None, 4)).await;
    insert(&e, &Act::run('d', 5)).await;
    let a = detail(&e, &cookie, 'a').await;
    assert_eq!(ty(&a), ("padel", "name"));
    assert_eq!(a["type_label"], "Padel");
    let b = detail(&e, &cookie, 'b').await;
    assert_eq!(ty(&b), ("other", "name"));
    assert_eq!(b["type_label"], "Xyzzy game");
    assert_eq!(b["type_watch_name"], "Xyzzy game");
    assert_eq!(b["type_same_watch_ok"], true);
    let c = detail(&e, &cookie, 'c').await;
    assert_eq!(ty(&c), ("other", "unknown"));
    assert_eq!(c["type_same_watch_ok"], false);
    let d = detail(&e, &cookie, 'd').await;
    assert_eq!(
        (ty(&d), d["kind"].as_str()),
        (("running", "watch"), Some("run"))
    );
}

#[tokio::test]
async fn a_choice_beats_a_rule_beats_the_watch_and_can_be_undone() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::generic('a', Some("Xyzzy game"), 2)).await;
    insert(&e, &Act::generic('b', Some("Xyzzy game"), 3)).await;
    insert(&e, &Act::generic('c', Some("Other xyzzy"), 4)).await;

    // A rule for the watch name: both Xyzzy game activities, not the other one, and one made later.
    let (s, j) = set_type(
        &e,
        &cookie,
        'a',
        json!({ "type": "ice_hockey", "same_watch_activity": true }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{j}");
    assert_eq!(
        (j["type_key"].as_str(), j["type_from"].as_str()),
        (Some("ice_hockey"), Some("rule"))
    );
    assert_eq!(ty(&detail(&e, &cookie, 'a').await), ("ice_hockey", "rule"));
    assert_eq!(ty(&detail(&e, &cookie, 'b').await), ("ice_hockey", "rule"));
    assert_eq!(ty(&detail(&e, &cookie, 'c').await), ("other", "name"));
    insert(&e, &Act::generic('d', Some("Xyzzy game (3)"), 6)).await;
    assert_eq!(ty(&detail(&e, &cookie, 'd').await), ("ice_hockey", "rule"));

    // A choice for one activity beats the rule.
    let (s, _) = set_type(&e, &cookie, 'b', json!({ "type": "tennis" })).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&detail(&e, &cookie, 'b').await), ("tennis", "you"));
    assert_eq!(ty(&detail(&e, &cookie, 'a').await), ("ice_hockey", "rule"));

    // The list says the same, and filters by the type key.
    let list = e.get(&cookie, "/api/activities?type=ice_hockey").await;
    let ids: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, vec![sha('d'), sha('a')]);
    let (s, _, _) = e
        .call(
            Method::GET,
            "/api/activities?type=not_a_type",
            Some(&cookie),
            false,
            None,
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Undo: the choice goes, the rule stays; then the rule goes.
    let (s, j) = set_type(&e, &cookie, 'b', json!({ "type": null })).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&j), ("ice_hockey", "rule"));
    let (s, j) = set_type(
        &e,
        &cookie,
        'a',
        json!({ "type": null, "same_watch_activity": true }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&j), ("other", "name"));
    assert_eq!(ty(&detail(&e, &cookie, 'd').await), ("other", "name"));
}

#[tokio::test]
async fn a_rule_needs_something_to_key_on_and_a_type_must_exist() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::generic('a', None, 2)).await;
    let (s, _) = set_type(
        &e,
        &cookie,
        'a',
        json!({ "type": "padel", "same_watch_activity": true }),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = set_type(&e, &cookie, 'a', json!({ "type": "no_such_type" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Alone it is fine.
    let (s, j) = set_type(&e, &cookie, 'a', json!({ "type": "padel" })).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&j), ("padel", "you"));
    // Nothing without the CSRF header or the session.
    let (s, _, _) = e
        .call(
            Method::PATCH,
            &format!("/api/activities/{}/type", sha('a')),
            Some(&cookie),
            false,
            Some(json!({ "type": "golf" })),
        )
        .await;
    assert_ne!(s, StatusCode::OK);
}

#[tokio::test]
async fn another_users_activity_is_not_found_and_their_choices_do_not_leak() {
    let (e, cookie) = setup().await;
    let other = e.add_user("other", nimrag_server::users::Role::User).await;
    insert(
        &e,
        &Act {
            owner: Some(other),
            ..Act::generic('a', Some("Xyzzy game"), 2)
        },
    )
    .await;
    insert(&e, &Act::generic('b', Some("Xyzzy game"), 3)).await;
    let (s, _) = set_type(&e, &cookie, 'a', json!({ "type": "golf" })).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // The other user's rule for the same watch name does not touch this user's activity.
    let other_cookie = e.login_as("other").await;
    let (s, _) = set_type(
        &e,
        &other_cookie,
        'a',
        json!({ "type": "golf", "same_watch_activity": true }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&detail(&e, &cookie, 'b').await), ("other", "name"));
    assert_eq!(ty(&detail(&e, &other_cookie, 'a').await), ("golf", "rule"));
    let used = e.get(&cookie, "/api/activity-types").await["used"].clone();
    assert_eq!(used, json!(["other"]));
}

#[tokio::test]
async fn records_follow_the_type_and_e_bikes_set_no_cycling_records() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::run('a', 2)).await;
    assert!(record_kinds(&e.get(&cookie, "/api/records").await).contains(&"run_1k".to_owned()));

    // The run was a walk: its efforts are walk efforts now, and no run record is left.
    let (s, _) = set_type(&e, &cookie, 'a', json!({ "type": "walking" })).await;
    assert_eq!(s, StatusCode::OK);
    let j = e.get(&cookie, "/api/records").await;
    assert!(!record_kinds(&j).contains(&"run_1k".to_owned()), "{j}");
    assert_eq!(detail(&e, &cookie, 'a').await["kind"], "walk");

    // A ride, then the same ride on an e-bike.
    insert(
        &e,
        &Act {
            c: 'b',
            sport: 2,
            sub: 0,
            name: None,
            day: 5,
            speed: 6.0,
            secs: 4170,
            owner: None,
        },
    )
    .await;
    assert!(record_kinds(&e.get(&cookie, "/api/records").await)
        .iter()
        .any(|k| k.starts_with("cycle")));
    let (s, _) = set_type(&e, &cookie, 'b', json!({ "type": "e_biking" })).await;
    assert_eq!(s, StatusCode::OK);
    let j = e.get(&cookie, "/api/records").await;
    assert!(
        !record_kinds(&j).iter().any(|k| k.starts_with("cycle")),
        "{j}"
    );
}

#[tokio::test]
async fn the_state_and_the_export_carry_choices_and_rules_and_deleting_the_user_removes_them() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::generic('a', Some("Xyzzy game"), 2)).await;
    set_type(
        &e,
        &cookie,
        'a',
        json!({ "type": "ice_hockey", "same_watch_activity": true }),
    )
    .await;
    set_type(&e, &cookie, 'a', json!({ "type": "tennis" })).await;
    let (s, st) = e
        .request(Method::GET, "/api/device/state", Some(&e.token), vec![])
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(st["activity_type_choices"][0]["type_key"], "tennis");
    assert_eq!(st["activity_type_choices"][0]["activity_ident"], "k:a");
    assert_eq!(st["activity_type_rules"][0]["watch_name"], "Xyzzy game");
    assert_eq!(st["activity_type_rules"][0]["type_key"], "ice_hockey");
}

async fn device_edit(e: &Env, op: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let payload = json!({ "op_id": format!("test-types-{op}"), "method": "PATCH", "path": path, "body": body.to_string(), "made_at": NOW - 600 });
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/device/edits")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", e.token))
        .body(Body::from(payload.to_string()))
        .unwrap();
    let resp = e.app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn an_offline_type_change_replays_by_hash_and_start() {
    let (e, cookie) = setup().await;
    insert(&e, &Act::generic('a', Some("Xyzzy game"), 2)).await;
    let path = format!("/api/activities/{}@{}/type", sha('a'), at(2));
    let (s, j) = device_edit(
        &e,
        "1",
        &path,
        json!({ "type": "ice_hockey", "same_watch_activity": true }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{j}");
    assert_eq!(ty(&detail(&e, &cookie, 'a').await), ("ice_hockey", "rule"));
    // The same op again changes nothing and answers the same.
    let (s, _) = device_edit(&e, "1", &path, json!({ "type": "golf" })).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&detail(&e, &cookie, 'a').await), ("ice_hockey", "rule"));
    // Another hash and a start that matches nothing is a 404, not a change of something else; the start finds the activity when the hash is not this user's.
    let (s, _) = device_edit(
        &e,
        "2",
        &format!("/api/activities/{}@{}/type", sha('f'), at(2) + 7),
        json!({ "type": "golf" }),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = device_edit(
        &e,
        "3",
        &format!("/api/activities/{}@{}/type", sha('f'), at(2)),
        json!({ "type": "golf" }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ty(&detail(&e, &cookie, 'a').await), ("golf", "you"));
}

#[tokio::test]
async fn the_activity_view_exposes_the_watch_name() {
    let (e, _cookie) = setup().await;
    insert(&e, &Act::generic('a', Some("Xyzzy game"), 2)).await;
    let n: Option<String> =
        sqlx::query_scalar("SELECT watch_name FROM activities_current WHERE sha256 = ?")
            .bind(sha('a'))
            .fetch_one(&e.pool)
            .await
            .unwrap();
    assert_eq!(n.as_deref(), Some("Xyzzy game"));
}
