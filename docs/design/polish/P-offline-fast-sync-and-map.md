# P. Offline: a fast watch sync, and the map on the phone

## Why

The owner (2026-12-03, Pixel 9a, 0.8.7): without the Nimrag server (phone offline, or the server
not reachable) a watch sync sits on "Pulling 1 of 4 files" for a long time; with the server it
takes seconds. And in "This phone's copy" activity maps have no map, only the route on black.

Investigation (read-only, 2026-12-03): no network call sits on the `nimrag-ble` thread or between
"file stored" and "next file requested". The likely stall is the watch waiting for the phone's
reply to its duty requests at sync time:
- GPS assist (`engine/gps/GpsAssist.kt`, `GpsAssistSource.kt`, `UrlConnectionGpsHttp.kt`): fetched
  through the Nimrag server; `connection()` returns null (instant "unavailable") only when there is
  no network at all; `UploadPolicy.networkAllows` checks `hasInternet` but not `VALIDATED`, so on
  a network where the server is simply unreachable the request waits its 10 s timeout (plus DNS),
  and `refreshKnown` (25 s timeouts per stale cached file) is queued on the same single
  `nimrag-gps` worker ahead of the next watch request.
- Weather (`engine/phone/WeatherBridge.kt`, `WeatherRules.kt`): connect 8 s + read 15 s, no
  network check at all.
- The core allows one outstanding request (`core/src/client/session.rs`), so late duty replies
  queue with downloads; the watch's own wait is bounded by `REPLY_DEADLINE_MS` 30 s.

## 1. Duties fail fast when the network or server is not there

- A small shared `Reachability` (engine-wide, in `engine/logic` or `engine/store` next to similar
  helpers): `networkUsable()` = the active network has `NET_CAPABILITY_INTERNET` AND
  `NET_CAPABILITY_VALIDATED` (or is a VPN whose underlying network is validated; tailnet must keep
  working); `serverDown()` = a request to the Nimrag server failed to connect/resolve in the last
  60 s (any client may report a failure; a success clears it). Unit-test the rules (pure function
  of inputs + clock, like the other `*Rules`/`*Policy` objects).
- GPS assist: when `!networkUsable()` or (the source is the Nimrag server and `serverDown()`),
  answer from the phone's cache at once if it holds usable data (as today's cache rules allow),
  else answer `GpsAssistUnavailable` at once, without a request. Connect timeout for the request
  2.5 s (read may stay longer); resolve DNS within the same budget (e.g. resolve on a helper with a
  bounded wait). `refreshKnown` runs on its own executor (or is skipped while `serverDown()`), so a
  watch request never waits behind it.
- Weather: same gate (`!networkUsable()` → use the remembered forecast if the rules allow, else
  "no forecast" at once); connect timeout 2.5 s.
- UploadWorker and other server clients: report connect failures/successes to `Reachability`;
  their own timeouts may stay, they are off the sync path. Connect timeout for uploads may drop to
  5 s (read stays).
- Log one line when a duty is answered without trying the network, with the reason ("no
  validated network" / "server unreachable in the last minute"); no addresses or tokens.
- Tests: JVM unit tests for the gate and for GPS/weather answering at once when offline (with a
  fake http that would hang: the test must finish in well under a second).

## 2. The map on the phone

The server serves `/tiles/map.pmtiles` (78 MB today; one file, range requests; see
`server/src/main.rs` `--tiles-dir`, `api.rs` `tiles_dir`). The phone's local server
(`server/src/embedded.rs` `start`, used by `ffi/src/local_server.rs` and
`android/.../engine/local/LocalServerFactory.kt`) has no tiles, so the web's `tilesAvailable()`
(`web/src/components/MapView.tsx`) finds none offline.

- Embedded server: serve `<data_dir>/tiles/*.pmtiles` exactly like the server does
  (`with_tiles_dir(data_dir.join("tiles"))`; a missing folder = 404 as on the server). Rust test.
- Android: an "Offline map" choice in the Watch screen's DATA RETENTION section (next to "Server
  history on this phone"): **On (Wi-Fi only)** by default, **Off**. Subtitle shows the state:
  "On · 78 MB on this phone", "On · downloading 34%", "On · waits for Wi-Fi", "Off".
  - When On, the network is unmetered and validated, and the user is signed in: check the
    server's `/tiles/map.pmtiles` (HEAD or a 1-byte range GET with the same auth the app's other
    server requests use; check how `/tiles` is authenticated on the server and use what works).
    If the size or `ETag`/`Last-Modified` differs from the stored copy (or there is none), download
    it to `local-server/tiles/map.pmtiles.part` with resume (Range from the part's length), then
    fsync and rename to `map.pmtiles`. Check at most once a day, plus when the switch is turned on.
    A 404 means the server has no map: keep any old copy, show "On · the server has no map".
  - Off: delete the copy (and any `.part`).
  - Runs on the upload worker's thread or its own; never on the BLE thread; stops cleanly when the
    network changes.
  - Unit tests for the decision rules (download / resume / skip / delete), JVM like the others.
- Web: nothing should be needed (the local server answers `/tiles/map.pmtiles`); verify that
  `tilesAvailable` succeeds against the local server (range request answered 206 with a non-HTML
  type) and add a server/embedded test for the range answer.

## Checks

- `cargo fmt --check`; `cargo test -p nimrag-server` (at least the embedded/tiles targets) and
  `cargo test -p nimrag-ffi`; clippy clean on touched files (main has 5 old lints in history.rs,
  settings.rs, health_status.rs: leave them).
- Android: `./gradlew :app:testPublicDebugUnitTest` (or the repo's unit test task; check
  `android/README` or gradle tasks) and `:app:assemblePublicDebug` build.
- Never build or test with the `personal` flavour; never touch `private/` or
  `core/src/fit/generated/`.
