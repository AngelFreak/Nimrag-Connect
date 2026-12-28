-- The owner's activity types (docs/design/polish/S-activity-types.md). The activity's own columns
-- (`sport`, `sub_sport`, ...) are never changed: what the owner says is a separate row.
--
-- `activity_type_choices`: one activity. `activity_ident` is what strength edits use too
-- (`activity_key`, else the file hash), so a choice survives a re-parse and a newer file.
-- `activity_type_rules`: every activity recorded as one thing on the watch: the sport code, the sub
-- sport code (-1 when the file carries none) and the watch's own name for the activity
-- (`watch_name`, '' when it has none, a copy's "(2)" left off), so an "Other" copy named "Heart"
-- can have a rule too. `type_key` is a key of the catalogue in `web_api/activity_types.rs`; a key a
-- build does not know is ignored, so an older server reads a newer database safely.
CREATE TABLE activity_type_choices (
    user_id        INTEGER NOT NULL DEFAULT 0,
    activity_ident TEXT NOT NULL,
    type_key       TEXT NOT NULL,
    updated_at     INTEGER NOT NULL,
    PRIMARY KEY (user_id, activity_ident)
) STRICT, WITHOUT ROWID;

CREATE TABLE activity_type_rules (
    user_id    INTEGER NOT NULL DEFAULT 0,
    sport      INTEGER NOT NULL,
    sub_sport  INTEGER NOT NULL,
    watch_name TEXT NOT NULL DEFAULT '',
    type_key   TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, sport, sub_sport, watch_name)
) STRICT, WITHOUT ROWID;

-- The name the watch itself gives the activity (session field 110 of the FIT file; NULL when the
-- watch did not write one, or for a Garmin Connect activity). New files get it when they are
-- derived. Existing ones get it here from the raw fields `fit_messages` keeps, so the server and the
-- phone's copy need neither an upload nor a `reparse`. `activities_current` is `SELECT a.*`, so it
-- carries the column without a new view.
ALTER TABLE activities ADD COLUMN watch_name TEXT;
UPDATE activities SET watch_name = (
    SELECT substr(trim(json_extract(m.fields, '$."110".v')), 1, 64)
    FROM fit_messages m
    WHERE m.sha256 = activities.sha256
      AND m.global = 18
      AND json_extract(m.fields, '$."110".t') = 'string'
      AND trim(COALESCE(json_extract(m.fields, '$."110".v'), '')) <> ''
    ORDER BY m.chain_idx, m.msg_idx
    LIMIT 1
);

-- The best efforts cache now holds the run and the ride efforts of every run and ride, so a
-- changed type finds them (see `records::load_efforts`). It is a cache: the next request
-- computes it again.
DELETE FROM activity_efforts;
DELETE FROM activity_efforts_done;

-- `activities_current` looks up, for every activity, the other files of the same activity by this
-- expression. Without the index each lookup reads the whole table.
CREATE INDEX activities_ident ON activities (COALESCE(activity_key, sha256));
