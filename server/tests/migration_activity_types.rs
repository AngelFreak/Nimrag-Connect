//! Migration 0023 fills `activities.watch_name` from the raw session fields `fit_messages` keeps, so
//! activities stored before it (on the server and in the phone's copy) get their name at once.

use nimrag_server::db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;

async fn pool_at(dir: &std::path::Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(dir.join(db::DB_FILE))
        .create_if_missing(true)
        .foreign_keys(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap()
}

async fn migrate(pool: &SqlitePool, up_to: i64) {
    let mut m = sqlx::migrate!("./migrations");
    m.migrations = m
        .migrations
        .iter()
        .filter(|x| x.version <= up_to)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    m.run(pool).await.unwrap();
}

async fn exec(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn stored_activities_get_the_watch_name_from_their_raw_fields() {
    let dir = tempfile::tempdir().unwrap();
    let pool = pool_at(dir.path()).await;
    migrate(&pool, 22).await;
    exec(&pool, "PRAGMA foreign_keys = OFF").await;
    // (hash, field 110 of the session messages in order, expected name)
    let cases: [(char, &[&str], Option<&str>); 6] = [
        (
            'a',
            &[r#"{"110":{"t":"string","v":"Padel","raw":""}}"#],
            Some("Padel"),
        ),
        ('b', &[r#"{"5":{"t":"enum","v":0,"raw":"00"}}"#], None),
        ('c', &[r#"{"110":{"t":"string","v":"  ","raw":""}}"#], None),
        ('d', &[r#"{"110":{"t":"uint8","v":7,"raw":"07"}}"#], None),
        (
            'e',
            &[
                r#"{"110":{"t":"string","v":null,"raw":""}}"#,
                r#"{"110":{"t":"string","v":" Tennis ","raw":""}}"#,
            ],
            Some("Tennis"),
        ),
        ('f', &[], None),
    ];
    for (c, sessions, _) in &cases {
        let sha = c.to_string().repeat(64);
        exec(
            &pool,
            &format!(
                "INSERT INTO activities (sha256, start_ts, num_sessions) VALUES ('{sha}', 1, 1)"
            ),
        )
        .await;
        for (i, fields) in sessions.iter().enumerate() {
            exec(
                &pool,
                &format!(
                    "INSERT INTO fit_messages (sha256, chain_idx, msg_idx, global, local, byte_offset, fields, developer)
                     VALUES ('{sha}', 0, {i}, 18, 0, 0, '{fields}', '[]')"
                ),
            )
            .await;
        }
    }
    migrate(&pool, i64::MAX).await;
    for (c, _, want) in &cases {
        let got: Option<String> =
            sqlx::query_scalar("SELECT watch_name FROM activities WHERE sha256 = ?")
                .bind(c.to_string().repeat(64))
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(got.as_deref(), *want, "{c}");
    }
}
