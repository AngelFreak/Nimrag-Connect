# R. The app's screen without the server, a log that shows the latest lines, map retries

## Why

The owner (2026-12-09, 0.8.8): "we still have really slow syncing times when the server is not
available". Their pasted log (7 Dec 09:20–13:30) shows every watch sync, including one while the
server name did not resolve, finishing in about 4 s. Three findings:

1. **The log share cuts the newest lines.** `logReport` (`ui/watch/SyncHistoryPage.kt`) writes the
   whole log oldest first; pasted into a chat it stops at about 20 000 characters, so the latest
   (relevant) lines never arrive. Every log the owner sent was cut there.
2. **The screen waits on an unreachable server.** `WebSourcePolicy` (`ui/shell/logic/`) and
   `NimragApp.kt` pick the server's web app whenever `isOnline()` (`ServerWebView.kt`, INTERNET
   capability only) and nothing waits to upload. Online but without the server (away from home,
   tailnet down, DNS failing), the server's page opens; its service worker serves the shell, so
   `webState.unreachable` never fires, and the page waits on API calls. The phone's copy only takes
   over after a sync's upload fails (`switchToLocalNow`). The session probe at start
   (`AccountManager.checkSession`, `PROBE_TIMEOUT_MS` 6 s via `HttpUrlTransport`, DNS not bounded)
   keeps `AuthPhase.Starting` → the "Checking" screen for that long.
3. **The offline map retries every 15 min** with "Not enough free space on the phone"
   (`engine/logic/OfflineMap.kt`, `FREE_SPACE_MARGIN` 200 MB + the 78 MB file); the owner's phone
   has less than that free. A failure does not move the next check.

## 1. Log share: the newest lines always fit

- `logReport` keeps the newest lines that fit in **15 000 characters** (header included), in time
  order (oldest of those first, as now), and when lines were left out writes one line after the
  header: `(N older lines left out)`. Pure function; unit tests (short log unchanged; long log keeps
  the newest, the count line is right, the result is ≤ 15 000 chars).

## 2. The phone's copy as soon as the server does not answer

- `isOnline()` for the web source uses the same rule as the engine:
  `ReachabilityRules.networkUsable` (INTERNET + VALIDATED, or a VPN over a validated network).
- A **server check** for the screen: `GET {server}/api/health` with `BoundedDns` and a total budget
  of **2.5 s** (connect + answer), off the main thread. Run it when the app opens or comes back
  (ON_RESUME, at most every 30 s) while the source is or would be the server and the phone's copy
  is ready. A failure (no answer in time, DNS, connect, 5xx) sets `remoteFailed` → the phone's copy
  shows at once; a success clears nothing else (existing rules decide). Also report the result to
  the engine's `Reachability` (success / failure), and read it: if the engine saw the server fail
  in the last 60 s (`serverDown()`), choose the phone's copy without waiting for the check. Find
  how the UI reaches engine objects (controller / Hub) and use that; keep the decision itself in
  `WebSourcePolicy` as a pure function with tests (new inputs: `serverDown`, check result).
- The session probe: use `BoundedDns` in `HttpUrlTransport` for the probe client (total budget
  2.5 s for the probe). When the probe fails for network reasons while starting, the phase must not
  hold the "Checking" screen: if the phone's copy is ready, the copy shows (check what
  `AuthMachine` does with a network failure in `Starting` today and keep its sign-in semantics;
  never sign the person out because the server was unreachable).
- Going back to the server keeps today's rule (`backToServerOnResume`), plus the check must have
  succeeded.
- Log one line when the screen switches to the phone's copy because the server did not answer
  ("Server not reachable; showing this phone's copy"), no address.

## 3. Offline map retries

- A "Not enough free space" result waits **6 hours** before the next try (persist the time with the
  other map state; a change of the switch, or free space rising enough at the next check, starts at
  once). Other failures (network) keep today's timing but never more often than every 15 min.
- The Watch tab subtitle for this state: `On · needs 280 MB free (120 MB free)` (the real numbers:
  file size + margin, and the free space), instead of a generic error. Log the free-space failure
  at most once per 6 h.
- Unit tests for the retry rule and the subtitle text.

## Checks

Android `:app:testPublicDebugUnitTest` and `:app:assemblePublicDebug` (public flavour only); no
Rust or web change expected (if any, run their checks too). Clean room: never `private/` or
`core/src/fit/generated/`. Synthetic data only.
