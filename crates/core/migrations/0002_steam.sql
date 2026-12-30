-- NULL when the store does not say.
ALTER TABLE games ADD COLUMN playtime_minutes INTEGER;
-- 0 when the store no longer lists the game.
ALTER TABLE games ADD COLUMN in_library INTEGER NOT NULL DEFAULT 1 CHECK (in_library IN (0, 1));

ALTER TABLE achievements ADD COLUMN description TEXT;
-- 1 when the store no longer lists the achievement.
ALTER TABLE achievements ADD COLUMN removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1));

-- Whose games these are. Only one account per store.
CREATE TABLE accounts (
    store TEXT NOT NULL PRIMARY KEY,
    store_id TEXT NOT NULL
) STRICT;

-- The games a sync has not finished with.
CREATE TABLE sync_queue (
    id INTEGER PRIMARY KEY,
    store TEXT NOT NULL,
    store_id TEXT NOT NULL,
    name TEXT NOT NULL,
    playtime_minutes INTEGER,
    program INTEGER NOT NULL CHECK (program IN (0, 1)),
    -- 1 when its achievements arrived incomplete, so it waits for the next sync.
    incomplete INTEGER NOT NULL DEFAULT 0 CHECK (incomplete IN (0, 1)),
    UNIQUE (store, store_id)
) STRICT;
