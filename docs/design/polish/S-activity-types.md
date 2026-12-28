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

## Addendum 1 (2026-12-28): the full catalogue

The owner: "Can we research and build more types into Nimrag?" This table REPLACES the one in
section 1; everything else there stays (labels are ours, no codes are added from it).

Sources: the activity lists in Garmin's public owner's manuals for Descent G2, Instinct 3,
tactix 8 and Venu X1 (read 2026-12-28), which hold type names only, no numbers. Marked `+`: sports not in those
lists, added because people do them here. Left out on purpose: watch apps that are not a sport
(Tides, Track Me, Navigate, Project Wpt.), `Garmin Share`, `Tactical`, `Jumpmaster`.

| group | types |
| --- | --- |
| running | running, trail_running, track_running, indoor_track_running, treadmill_running, indoor_running, virtual_running, ultra_running, obstacle_racing, running_with_dog, orienteering+ |
| cycling | cycling, road_cycling, mountain_biking, gravel_cycling, indoor_cycling, virtual_cycling, bike_commuting, bike_touring, cyclocross, bmx, e_biking, e_mountain_biking, handcycling, indoor_handcycling, cycling_with_dog |
| walking | walking, indoor_walking, walking_with_dog, nordic_walking+, hiking, hiking_with_dog, rucking, mountaineering, expedition, adventure_race |
| gym | strength, cardio, hiit, cross_training+, elliptical, stair_climbing, floor_climbing, indoor_rowing, indoor_skiing, jump_rope, yoga, pilates, mobility, stretching+, dance+, gymnastics+ |
| climbing | climbing, indoor_climbing, bouldering |
| racket | padel, tennis, badminton, squash, table_tennis, pickleball, racquetball, platform_tennis, beach_tennis+ |
| team | football, futsal+, handball+, basketball, volleyball, beach_volleyball+, floorball+, ice_hockey, field_hockey, rugby, american_football, baseball, softball, cricket, lacrosse, ultimate_disc |
| swimming | pool_swimming, open_water_swimming, swimming, water_polo+, winter_bathing+ |
| water | rowing, kayaking, paddling, stand_up_paddling, rafting (label "Whitewater"), sailing, sailing_expedition, surfing, windsurfing, kitesurfing, wakeboarding, wakesurfing, water_skiing, tubing, boating, fishing |
| diving | snorkeling, scuba_diving, freediving |
| winter | cross_country_skiing, skate_skiing, alpine_skiing, backcountry_skiing, snowboarding, backcountry_snowboarding, ice_skating, snowshoeing, skijoring, sledding+ |
| combat | boxing, mixed_martial_arts, martial_arts+, fencing+ |
| outdoor | golf, disc_golf, horse_riding, inline_skating, skateboarding+, archery, hunting, gardening+ |
| motor | motorcycling, motocross, atv, overlanding, snowmobiling, flying |
| mind | meditation, breathwork |
| other | triathlon, swimrun, multisport, bowling+, gaming, training, other |

Notes for the build:
- `kind`: as before, by group and only for what already had that kind. running group -> run;
  cycling group -> cycle; walking, indoor_walking, walking_with_dog, nordic_walking, rucking -> walk;
  hiking, hiking_with_dog -> hike; pool_/open_water_/swimming -> swim; strength -> strength; training
  as today; all others other. e-bikes: `kind` cycle for the page, but e_biking and
  e_mountain_biking must not set cycling records. Check what the existing codes do today and
  leave activities already recorded unchanged.
- A glyph and a colour per group (new ones: racket, team, water, diving, winter, combat, climbing,
  outdoor, motor, mind). Padel shares the racket glyph.
- About 130 types: the dialog must stay quick to use. Search matches label and synonyms: give types a
  short `aliases` list where people say it differently, including the Danish names (fodbold,
  håndbold, svømning, løb, gåtur, cykling, styrketræning, ridning, vinterbadning, skiløb, klatring, roning,
  soccer, spinning, paddle tennis -> padel, SUP). Match without accents and case.
  Groups are collapsed by default under "Used before" and the search field.
- Tests: every type has a glyph through its group; every alias points to one type only; "padel",
  "paddle", "fodbold" and "handbold" find the right type.

## Addendum 2 (2026-12-28): the watch's own name for the activity

Evidence, from the owner's own watch files only (raw decode, no profile): message 18 (session)
field 110, a string, holds the name of the activity as it stands in the watch's list. Seen with
sport codes: 1 "Run" (16 files), 2 "Bike" (15), 17 "Hike" (3), 5 "Pool Swim" (3), 10 "Strength" (4), 27 "Horseback" (2),
41 "Kayak" (1), 0 "Heart" (1), 60 "Health Snapshot" (1). Message 12 field 3 repeats it. The owner can name an
activity on the watch freely (Instinct 2 manual, "Creating a Custom Activity"), and the watch may be
set to another language.

- Add the field to `profile_nimrag.rs` (own name: `watch_activity_name`) with this evidence as the
  comment, and record it in docs/LICENSING.md's section on the map. Read it so that it works with
  Nimrag's map AND with a generated profile, whatever that calls the field: go by message and field
  number and require a string. Trim, drop control characters, at most 64 characters.
- Store it with the derived activity (new nullable column in migration 0023) and have existing
  files derived again by the mechanism the repo already uses for that; `fit_messages` keeps the raw
  fields, so no upload is needed. Say in the report what the first start after the update does and
  how long it takes on the sample data. The seed gets names too.
- Which type (replaces "Order" in section 2):
  1. the owner's choice for this activity;
  2. the owner's rule;
  3. a watch code Nimrag names. The name may only refine it within the same `kind` ("Trail Run" on a
     running code -> trail_running); it never changes the kind;
  4. generic or unnamed code: the name, matched to a label or alias ("Padel" -> padel). A copy's
     number is ignored: "Bike(2)" reads "Bike";
  5. no match: type `other`, but the title is the watch's name ("Heart"), not "Other";
  6. no name either: "Other" with the "Choose type" hint.
  Match whole names only, without case and accents. `type_from` gains "name" (4 and 5).
- Aliases: Garmin's own short names from the manuals' lists ("Bike", "Bike Indoor", "Pool Swim",
  "Open Water", "MTB", "eBike", "eMTB", "Row Indoor", "Stair Stepper", "XC Classic Ski", "SUP",
  "Soccer/Football", "Horseback", "Track Run", "Walk Indoor" ...) plus the Danish ones.
- Rules get the name as part of their key: `activity_type_rules (user_id, sport, sub_sport,
  watch_name, type_key, updated_at)`, `watch_name` '' when there is none. So an "Other" copy named
  "Heart" can have a rule too. `same_code` is called `same_watch_activity` in the API; refused only
  when the code is generic AND there is no name (or the name is itself an alias of `other`). Checkbox text: "Use this for all
  activities recorded as “Heart” on the watch".
- New catalogue type `health_snapshot` (group other, label "Health Snapshot"): it is a two-minute
  measurement, so it stays in the list but is left out of records and training counts.
- Tests: each of the nine names above; "Padel" on a generic and on an unknown code; "Bike(2)"; a
  custom name on a running code stays a run; a rule by name; a file without the field.

## Addendum 3 (2026-12-28): additions from open lists. The catalogue is frozen after this

The owner: "use the open data you can find, also from Strava etc." Compared with addendum 1: Strava's
public API reference (SportType), Android Health Connect (ExerciseSessionRecord), Apple HealthKit
(HKWorkoutActivityType), Gadgetbridge's ActivityKind (names only; its Garmin code numbers are NOT
used, see docs/LICENSING.md rule 3) and OpenStreetMap's `sport` values. Only names were taken. Single exercises
(push-ups, plank), sleep and app states are left out.

ADD to the groups of addendum 1:

| group | added types |
| --- | --- |
| running | cross_country_running, track_and_field, hybrid_racing |
| cycling | recumbent_cycling, downhill_biking |
| walking | race_walking, geocaching |
| gym | core_training, functional_training, weightlifting, calisthenics, aerobics, step_aerobics, boot_camp, circuit_training, barre, trampoline, physical_therapy, virtual_rowing, zumba, ballet, ballroom_dancing, pole_dance |
| team | beach_football, beach_handball, australian_football, gaelic_football, netball, korfball, roller_hockey, dodgeball, tug_of_war |
| swimming | water_aerobics, artistic_swimming, fin_swimming |
| water | canoeing, dragon_boating, jet_skiing |
| winter | biathlon, curling, roller_skiing, snowkiting |
| combat | kickboxing, muay_thai, judo, karate, taekwondo, jujitsu, wrestling, kendo |
| outdoor | roller_skating, parkour, shooting, paintball, laser_tag, petanque, croquet, mini_golf, kick_scooter |
| motor | karting, auto_racing (and move `flying` to air) |
| air (new group) | flying, paragliding, hang_gliding, skydiving |
| wheelchair (new group) | wheelchair_walking, wheelchair_running |
| mind | tai_chi |
| games (new group) | bowling (moved from other), billiards, darts, table_football, shuffleboard, chess, gaming (moved from other) |

- `kind`: cross_country_running, track_and_field -> run (track_and_field without records), recumbent_cycling, downhill_biking
  -> cycle; race_walking -> walk; everything else added here -> other. Wheelchair types are other:
  their pace must not set running or walking records.
- Aliases also cover the other services' names, split at capitals and underscores and compared without
  spaces, so a file or import that says it their way is recognised: Strava (`WeightTraining`,
  `NordicSki`, `IceSkate`, `EBikeRide`, `Kitesurf`, `Workout` -> training, `Crossfit` -> cross_training,
  `HybridRacing`, `Velomobile` -> recumbent_cycling, `PhysicalTherapy` ...), Health Connect
  (`BIKING_STATIONARY`, `ROWING_MACHINE`, `FRISBEE_DISC`, `GUIDED_BREATHING` ...) and Apple
  (`traditionalStrengthTraining`, `downhillSkiing`, `equestrianSports`, `mindAndBody` -> meditation ...).
  "spinning" -> indoor_cycling, "Hyrox" -> hybrid_racing. Test: every Strava SportType and
  every Health Connect type resolves to a type (write the names in the test).
- Danish aliases for the added ones where the word differs (dart, kegle/bowling, brydning, rulleskøjter,
  rulleski, faldskærm, kano, vandgymnastik, atletik, orienteringsløb, petanque ...).

## Review changes (2026-12-28)

- The "Use this for all" checkbox is on by default only when the watch's activity is one Nimrag does
  not know (or a rule is already set). For a known one ("Run") it is off: saving one mislabelled run
  must never change every run.
- Migration 0023 fills `watch_name` for stored activities from the raw fields in `fit_messages`; no
  `reparse` is needed on the server or in the phone's copy.
