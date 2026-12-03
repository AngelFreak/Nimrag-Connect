# O. Tap into the details: In focus cards, and single days in every range view

## Why

The owner (2026-12-03): the In focus cards on Today can't be tapped to open their details, and a
range view (Sleep score 7d / 4w / 1y, and the same on the other metric pages) has no way to pick
one day. Garmin Connect's Sleep Score 7d page shows a "sleep times" chart (one bar per night
from bedtime to wake time, with average bedtime and wake lines), the average bedtime and wake
time, and a list of the nights (weekday, date, score, duration); each night opens that night.
Nimrag should do the same in its own words and look. Don't copy Garmin's texts or assets.

## 1. In focus cards open their page (`web/src/pages/today/FocusCarousel.tsx`)

- Tapping anywhere on a slide's card opens its detail page:
  Energy → the Energy day view of today (the same target the Energy tile uses, see `CARD_LINK` in
  `tiles.tsx`); Readiness → `/training/readiness`; Sleep → `/sleep/{date of the shown night}`
  (latest night when unknown: `/sleep`); HRV → `/hrv`.
- Swiping must keep working: a horizontal drag must NOT count as a tap (only a press that moved
  less than ~10 px). The dots stay separate buttons. Keyboard: each card is reachable and opens
  with Enter (a real `<Link>` that covers the card is the preferred way, like `tile-link` in
  `tiles.tsx`; nested interactive elements inside a slide must still work or be removed).
- A small chevron or "Details" affordance in the card header so it reads as tappable (reuse
  whatever the tiles do; no new colours).
- Tests: tapping each slide navigates to its page; a drag of 40 px does not navigate.

## 2. Sleep range view (`web/src/pages/health/SleepRangeView.tsx`, server `web_api/sleep.rs`)

Server (`GET /api/sleep/history`, `SleepBucket`, `SleepHistoryStats`):
- For `group=day` buckets with a night: `bed_at` and `wake_at` (RFC 3339 in the user's zone,
  the night's start and end, as the one-night endpoint reports them), else null. Month/week
  buckets: null.
- Stats: `avg_bedtime` and `avg_wake` as "HH:MM" local (null without nights). Average the clock
  times circularly around midnight (a 23:30 and a 00:30 bedtime average to 00:00, not 12:00).
- Regenerate the TS types; server tests for both (incl. the midnight case).

Web, phone and desktop:
- 7d and 4w: a new first card **"Sleep times"**: one vertical bar per night from bedtime to wake
  time on a clock axis (evening at the top, morning at the bottom, e.g. 20:00 → 12:00, widened
  when a night falls outside), a solid line at the average bedtime and a dashed line at the average
  wake time, and below the chart the two figures "Avg bedtime" / "Avg wake time". Use the sleep
  colour token. Each bar is tappable (opens that night). Accessible: an `aria-label` summary on
  the chart, like the other charts.
- 7d, 4w and 1y: a **list of the period's nights, newest first** (1y: months): each row a card or
  list item with the weekday + date (1y: month name), the score and the time asleep, the whole
  row one link: a night → `/sleep/{date}`; a month (1y) → the 4w period ending on that month's
  last day (`/sleep?range=4w&end=YYYY-MM-DD`; check `usePeriod` for the exact query parameter).
  Nights without data are not listed. Keep the existing "Show the numbers as a table" details
  only if it still adds something; otherwise remove it (the list replaces it).
- Tapping a point of the score chart or a bar of the duration chart opens that night too (if the
  shared chart components make this simple; otherwise skip and say so).

## 3. Same for the other range views (`web/src/pages/metrics/RangeBody.tsx`, `MetricView.tsx`)

- For day buckets (`data.bucket === 'day'`), the existing rows/table of a range (`rangeRows`)
  become a list of days, newest first, each row one link to that metric's day view
  (`/metrics/{metric}?range=1d&end=YYYY-MM-DD`: check `period.ts` for the exact form, the same
  form the HRV view uses for its days). Week/month buckets link to the period that covers them
  (as in §2) when the page has such a range, else they stay plain rows.
- Bars/points tappable as in §2 when simple.
- Tests: a 7d steps range lists 7 days newest first and a row navigates to that day.

## Checks

`cargo fmt --check`, the sleep/web_api server test targets plus a full `cargo test -p nimrag-server`
compile, clippy clean on touched files (main has 5 old lints in history.rs, settings.rs,
health_status.rs: leave them), and in `web/`: typecheck, lint, vitest, build. Use synthetic data in
tests only.
