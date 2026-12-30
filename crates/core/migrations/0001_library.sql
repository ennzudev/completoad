-- Marks the file as a library: "Toad" in ASCII. `APPLICATION_ID` is the same number in the code.
PRAGMA application_id = 1416585572;

CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    store TEXT NOT NULL,
    store_id TEXT NOT NULL,
    name TEXT NOT NULL,
    UNIQUE (store, store_id)
) STRICT;

CREATE TABLE achievements (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games (id),
    store_id TEXT NOT NULL,
    name TEXT NOT NULL,
    unlocked INTEGER NOT NULL CHECK (unlocked IN (0, 1)),
    -- Seconds since 1970 in UTC. NULL when the store does not say when.
    unlocked_at INTEGER CHECK (unlocked_at IS NULL OR unlocked = 1),
    UNIQUE (game_id, store_id)
) STRICT;

CREATE TABLE medals (
    game_id INTEGER PRIMARY KEY REFERENCES games (id),
    awarded_at INTEGER NOT NULL,
    -- Who gave the date: `store`, `app` (approximate) or `person`.
    date_source TEXT NOT NULL
) STRICT;
