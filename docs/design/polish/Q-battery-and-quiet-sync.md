# Q. Watch battery chart, and no empty second sync

## Why

The owner (2026-12-09): "my watch battery is draining crazy fast. are we pulling too much?"
The watch's own battery readings (FIT `battery` messages, only inside activity files) show GPS
activities at 6–12 %/h (the same as before Nimrag) and, between activities, about 5 %/day now vs
about 1.6 %/day in late October. Overnight with 15-minute syncs only 1 % in 15 h. We cannot see
the drain between activities because the watch records its level only in activity files. Two
changes: stop a sync that is almost always empty, and record the battery level at every sync so
the owner (and we) can see where the battery goes.

## 1. No empty second sync (core: `core/src/client/sync.rs`)

Every phone-started sync (log: "Sync started (asked by the phone)") is followed at once by a
second full cycle "asked by the watch" that lists the directory again and nearly always finds 0
files. Cause in `SyncMachine`: the watch sends a SyncRequest (5037) while the phone's cycle runs;
`on_watch_request` queues it (`self.queued = Some(SyncTrigger::Watch {..})`) and `start_queued`
runs it as a full cycle when the first one ends.

Rule: when a cycle ends and the queued trigger is a `Watch` request that ARRIVED WHILE that cycle
was running, and the finished cycle listed the directory (it was not a FileAvailable-only cycle),
drop the queued request instead of starting a new cycle. Keep everything else as it is: a
`Caller` trigger queued during a cycle still runs; FileAvailable announcements (5009) still run
their short cycle; a Watch request that arrives when the machine is Idle still starts a cycle.
Files the watch writes during a sync without announcing them are picked up by the next sync
(auto-sync or the watch's next request); that is accepted.

Emit an event or anomaly-free log line the Android side can log once: "The watch asked again
during the sync; skipped (nothing new expected)". Core unit tests: phone sync + watch 5037 during
the cycle → exactly one cycle; watch 5037 when idle → a cycle; Caller queued during a cycle →
second cycle; a 5009 during the cycle → its file is fetched.

## 2. Battery at every sync

### Phone (Android, `engine/ble/WatchLink.kt`, `engine/store`)
- At the start of every sync cycle (any trigger), ask the watch for its battery (the existing
  `Input.RequestBattery`), at most once per 10 minutes. Pushed battery reports (BatteryReport
  .Status) count too.
- Each reading (unix ms, percent 0–100) goes into a small table in the engine's DB
  (`EngineDb`, new table, keep the last 60 days) with an `uploaded` flag.
- The `UploadWorker` sends unsent readings in batches to `POST /api/device/battery`
  (`{"readings":[{"ts_ms":..,"percent":..}]}`, device token) and marks them sent on 2xx;
  same backoff/reachability rules as the other device requests (`Reachability` from spec P).
- The phone's local server gets every reading too, so the chart works in "This phone's copy":
  use whatever path the local server already uses for phone-side data (check `LocalServerHost`
  / `LocalServerFactory` and `ffi/src/local_server.rs`; add a small FFI call if needed).

### Server (`server/`)
- Migration 0022: table `watch_battery (user_id INTEGER NOT NULL, ts INTEGER NOT NULL (unix s),
  percent REAL NOT NULL, PRIMARY KEY (user_id, ts)) STRICT, WITHOUT ROWID`. Add it wherever
  per-user tables are listed (user delete, export/restore: export it as user data in the Nimrag
  export like the other sample tables; check how `battery` is handled and do the same).
- `POST /api/device/battery`: device token with a user; at most 1000 readings per call; percent
  0–100, ts within the last 400 days and not more than 10 minutes in the future; duplicates
  ignored (INSERT OR IGNORE). Answers `{ "stored": n }`.
- `GET /api/watch/battery?from=YYYY-MM-DD&to=YYYY-MM-DD` (signed-in user, local dates): points
  `{ts (RFC 3339), percent, origin: "sync" | "activity"}` merged from `watch_battery` and the FIT
  `battery` table (origin "activity"), sorted, thinned to at most 1500 points; the activities in
  the range (`{id, kind, start, end}`) for shading; and stats:
  `per_day_between_activities` (average drop per 24 h over the stretches that contain no
  activity and no charging, i.e. ignore rises; null when under 12 h of such stretches),
  `per_hour_in_activities` (same idea inside activities), `latest` `{ts, percent}`.
  Write the arithmetic as a pure function with unit tests.
- ts-rs types; server tests for the endpoint, validation, merge, thinning and stats.

### Web (`web/`)
- New page `/devices/battery` "Watch battery": range bar 1d / 7d / 4w (as the other range pages),
  a line chart of the level (0–100 %) over time with activity stretches shaded and a legend, the
  latest level, "Between activities: −X % a day" and "During activities: −Y % an hour", and one
  sentence when there are too few readings yet ("Battery readings start with the next syncs").
  Phone and desktop layouts like the other pages.
- The web Watch page (`/devices`) gets a row/card "Battery · 54 % · −5 % a day" that opens it.
- Tests for the page (synthetic data).

### Android Watch tab
- In the WATCH section, a row "Battery" with "54 % · −5 % a day" (from the latest reading and
  the server/local stats if easily available; else just the latest %), opening the web page
  `/devices/battery` the way the app opens other web pages (check how the app navigates its
  WebView to a route; reuse it).

## Checks

`cargo fmt --check`; `cargo test -p nimrag-core` (or the core crate's name), `-p nimrag-server`,
`-p nimrag-ffi`; clippy clean on touched files (main has 5 old lints in history.rs, settings.rs,
health_status.rs: leave them); web typecheck, lint, vitest, build; Android
`:app:testPublicDebugUnitTest` and `:app:assemblePublicDebug`. Public flavour only. Synthetic data
only. Never `private/` or `core/src/fit/generated/`.
