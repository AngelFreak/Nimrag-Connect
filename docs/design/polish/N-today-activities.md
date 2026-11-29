# N. Today's activities strip on the home page

## Why

The owner wants today's activities as a small strip at the top of the home page, like Garmin
Connect's home screen: one compact card per activity, with a sport disc, the name, the main figure,
a line of two more figures, and a small outline of the route. Tapping it opens the activity.
(Use our own words and look; don't copy Garmin's texts or assets.)

## 1. Server: `today_activities` in `GET /api/today` (`server/src/web_api/today.rs`)

- New field `today_activities: Vec<TodayActivity>`:
  `TodayActivity { activity: ActivityListItem, outline: Option<Vec<[f32; 2]>> }` (ts-rs export
  like the other types; regenerate the web types the way the repo does).
- The activities that START on the user's local today (`ctx.day_bounds(today)`, the same notion
  `list_items` uses), newest first, at most 5 (use `list_items`).
- `outline`: the route as a shape only, never coordinates. From the same track points as
  `/api/activities/{id}/track` (reuse its reader), projected flat (x = lon × cos(mid-lat), y = lat),
  then scaled so the larger side spans 0..1, the other side centred in 0..1, y pointing DOWN
  (north up). Thin it to at most 64 points (keep first and last; a simple Douglas–Peucker or even
  spacing is fine). `None` when the activity has fewer than 2 GPS points. No latitude/longitude or
  bounds leave the server in this field.
- Sample/demo mode: whatever `today` does for sample data, keep `today_activities` consistent
  (empty is fine).
- Tests in `server/tests/` (there are today tests already): an activity today appears with an
  outline in 0..1 and ≤ 64 points; one from yesterday does not; an indoor one has `outline: null`;
  more than 5 → 5, newest first.

## 2. Web: `TodayActivities` (`web/src/pages/today/`)

- Shown in `PhoneToday.tsx` right after `TimezoneNotice`, before `FocusCarousel`; and on the
  desktop Today (`DesktopOverview.tsx`) at the top of its main column. Nothing at all (no heading)
  when the list is empty.
- A section with heading "Today's activities" in the same style as the other Today section headings.
- Each activity is one card (the shared `Card`), the whole card one link to `activityHref(a)`
  (from `pages/activities/ActivityRows.tsx`), accessible name = the title plus the figures:
  - left: `SportDisc` (from `pages/activities/SportDisc.tsx`), about 44 px;
  - middle, three lines: the title (`activityTitle(a)`, as the activity list uses), then the main
    figure large (distance when there is one, else duration), then a small muted line with two more
    figures joined by " · " (runs/walks/hikes: duration · pace; cycling: duration · average speed;
    swims: duration · pace per 100 m if the list has it; strength: sets · volume; others: duration ·
    calories). Reuse the activity list's formatters (`pages/activities/format.ts`, `listStats`):
    figures exactly as the activity list shows them; skip a missing figure, never write
    "unavailable" in this strip;
  - right: a small route outline (SVG, about 96 × 64, `viewBox="0 0 1 1"` with
    `preserveAspectRatio="xMidYMid meet"`, stroke in the muted text colour, ~2 px with
    `vector-effect: non-scaling-stroke`, round joins, a small dot at the end), `aria-hidden`.
    No outline → nothing on the right.
- More than 3 activities: show 3 and a link "N more today" to `/activities`.
- Compact: the card is about 88–100 px tall on a 412 px wide phone; it must not push In focus far
  down. Dark and light themes via the existing tokens; no new colours.
- Tests (`TodayPage.test.tsx` or a new test file): hidden when empty; one card per activity with the
  link and the right figures for a run and for a strength session; outline drawn only when present;
  "2 more today" with 5 activities.

## Checks

`cargo fmt --check`, `cargo test -p nimrag-server` (or at least the today/activities targets plus a
full compile of tests), clippy clean on touched files (main has 5 old lints in history.rs,
settings.rs, health_status.rs: leave them), and in `web/`: typecheck, lint, vitest, build.
