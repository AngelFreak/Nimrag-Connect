-- The watch's battery level as the phone read it at each sync (`POST /api/device/battery`).
-- The FIT `battery` table only has readings from inside activity files; this one shows the level
-- between activities. `ts` is Unix seconds. Not derived from files, so a re-derive leaves it alone.
CREATE TABLE watch_battery (
    user_id INTEGER NOT NULL,
    ts      INTEGER NOT NULL,
    percent REAL NOT NULL,
    PRIMARY KEY (user_id, ts)
) STRICT, WITHOUT ROWID;
