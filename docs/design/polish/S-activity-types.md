# S. More activity types, and changing the type

## Why

The owner (2026-12-28), with a screenshot of a padel session titled "Other": "Nimrag needs to
support more activity types like Garmin. This was a padel session." Two causes:

1. The public build (and so the phone's copy) names only the nine sports of Nimrag's own FIT map.
   Every other watch code arrives without a name and reads "Other" with a heart.
2. A session recorded with the watch's "Other" profile can never be corrected.

## Rules that limit the solution

- Clean room (docs/LICENSING.md): do NOT add sport or sub-sport numbers from memory, the FIT SDK,
  `core/src/fit/generated`, `private/` or any published table. The only numbers allowed are those
  already committed (`sport_code` / `sub_sport_code` in `server/src/connect/rows.rs`, the map in
  `profile_nimrag.rs`, `kind_of`). A code we have no evidence for stays unnamed; the owner names it
  once and Nimrag remembers it (section 3). That is how padel gets its name.
- Raw data stays raw: `activities.sport` etc. are never changed. An override is a separate row.
- Never edit an applied migration (0001-0022). New: `0023_activity_types.sql`.

## 1. One catalogue of types (server, new `web_api/activity_types.rs`)

A static list; each entry: `key` (stable snake_case), `label` (English, sentence case), `group`,
`kind` (the existing eight values, which decide the page's behaviour and stay as they are).

| group | types |
| --- | --- |
| running | running, trail_running, track_running, treadmill_running, indoor_running |
| cycling | cycling, road_cycling, mountain_biking, gravel_cycling, indoor_cycling, e_biking, virtual_cycling |
| walking | walking, indoor_walking, hiking, mountaineering, snowshoeing, rucking |
| gym | strength, cardio, hiit, elliptical, stair_climbing, indoor_rowing, yoga, pilates, stretching, dance, jump_rope |
| racket | padel, tennis, badminton, squash, table_tennis, pickleball |
| team | football, basketball, handball, volleyball, floorball, ice_hockey, rugby, american_football, cricket |
| water | pool_swimming, open_water_swimming, swimming, rowing, kayaking, paddling, stand_up_paddling, sailing, surfing, rafting, boating, fishing |
| winter | cross_country_skiing, alpine_skiing, snowboarding, ice_skating |
| combat | boxing, martial_arts |
| outdoor | horse_riding, golf, disc_golf, climbing, bouldering, inline_skating, skateboarding |
| other | multisport, meditation, breathwork, training, other |

`kind`: running* -> run; cycling group -> cycle; walking and indoor_walking, rucking -> walk; hiking ->
hike; the three swimming types -> swim; strength -> strength; what `kind_of` calls "training" today
stays training; everything else -> other. No existing activity may change kind because of this list.

`from_watch(sport, sport_name, sub_sport, sub_sport_name) -> Option<&Type>`: by code first (reuse
the committed name/code functions, do not write a second table of numbers), then by name (Connect
type keys such as `padel`, `tennis_v2`, `rock_climbing` that `type_sport` leaves as a bare name:
strip a `_v2` suffix and map a few aliases). Sub sport wins where it says more (trail, treadmill,
yoga). A test walks every (sport, sub) the old `kind_of` knew and proves kind is unchanged.

## 2. The effective type everywhere

Order: the owner's choice for this activity > the owner's rule for this watch code > the watch.

Put this in ONE function used by every reader that today calls `kind_of` or reads a.sport for
meaning: activities list + filter + detail, days, records, race predictions, battery shading, today,
strength page, and the energy/health day cards. grep for `kind_of` and `.sport`. Load the user's
choices and rules once per request, not per row. Records and predictions must follow it: a run
changed to a walk leaves the run records and forecast. If anything is cached (`activity_efforts`),
make sure the cache does not freeze the old type.

The API adds to `ActivityListItem`, `ActivityDetail` and the other activity shapes: `type_key`,
`type_label`, `type_group`, `type_from`: "you" | "rule" | "watch" | "unknown". `kind`,
`sport_name`, `sub_sport_name` stay (kind = the effective kind).

A walk/run changed to e.g. padel keeps its map and distance (has_track decides the map); a
"strength" change without sets must not show an empty strength page as if broken.

## 3. Changing it

- Migration 0023: `activity_type_choices (user_id, activity_ident, type_key, updated_at)` and
  `activity_type_rules (user_id, sport, sub_sport, type_key, updated_at)`; STRICT, WITHOUT ROWID,
  user_id like the other per-user tables. `activity_ident` is the same ident strength edits use.
- `PATCH /api/activities/{id}/type` `{ "type": "padel" | null, "same_code": bool }`. null = back to
  what the watch says (with `same_code`: also remove the rule). `same_code: true` writes a rule for
  the activity's (sport, sub_sport) instead of a choice, and is refused (400) when the watch code is
  generic (0) or missing, or when the code is one Nimrag already names. Unknown type key -> 400.
  Answers the new activity detail type fields.
- `GET /api/activity-types`: the catalogue, plus `used`: the type keys the user has activities of,
  most used first.
- Offline: add the PATCH to the `Edit::parse` allowlist, `DeviceState` (new fields `#[serde(default)]`
  as `Option`, so an older server's answer without them leaves the phone's rows alone), the outbox
  pull, and docs/design/offline-edits.md.
- Every place that lists per-user tables: user delete, user-0 adoption, admin counts, export,
  restore (newer `updated_at` wins, as strength edits), the FK/ownership tests. grep
  `strength_set_overrides` and treat both tables the same way.

## 4. Web (phone and desktop layouts both)

- Titles, breadcrumb, lists, Today strip, day cards, records: the type's label. Trail and treadmill
  runs keep "Run" as the title with the sub sport where it is shown today, so nothing existing
  reads worse; check `activityTitle`, `kindNoun`, `subSportText`, `kindName` and use one helper.
- Icons: a glyph and a colour per group for the types without their own (racket, team, water,
  winter, combat, outdoor, gym). Draw them in the style of the existing icons in `components`
  (24 px grid, same stroke); own drawings, no copied artwork. Existing icons and colours stay.
- Activity page: a "Change type" button in the page's header menu or beside the title; when
  `type_from` is "unknown", a clear line under the title: "Nimrag does not know this sport yet."
  with the button "Choose type".
- The dialog: search field, the types the user already uses first, then the groups. When the watch
  sent a non-generic code Nimrag has no name for: a checkbox, on by default, "Use this for all
  activities recorded with the same watch profile". When a choice or rule is set: "Use the watch's
  type" to undo. Keyboard, focus and aria as the existing dialogs. Works at 360 px.
- Filter: the existing chips stay; add chips for the other types the user has activities of (from
  `used`), so "Padel" appears once there is a padel session. `?type=` accepts a type key too; an
  unknown value falls back to all, as now.
- Search matches the new label.

## 5. Tests

Server: catalogue (unique keys, valid groups/kinds), kind unchanged for old codes, precedence, rule
applies to old and later activities with the code, rule refused for generic, undo, two users do not
see each other's, records and predictions follow a change, delete/export/restore/adoption, offline
edit replay + state pull (also a state without the new fields). Web: titles, dialog, checkbox only
when it may be used, filter chips, unknown hint. Generated TypeScript regenerated.
Build and test with `NIMRAG_FIT_PROFILE=none` as well as the default.
