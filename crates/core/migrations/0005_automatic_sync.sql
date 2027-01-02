-- When the last sync ended, and when the last one that asked about every game did. Seconds since
-- 1970 in UTC. NULL if nobody knows.
ALTER TABLE accounts ADD COLUMN synced_at INTEGER;
ALTER TABLE accounts ADD COLUMN checked_at INTEGER;
-- 1 while a sync that asks about every game has not ended.
ALTER TABLE accounts ADD COLUMN checking INTEGER NOT NULL DEFAULT 0 CHECK (checking IN (0, 1));

-- When the sync asks about the game: 1, first; 2, after those, because it already failed once; 3,
-- at the end, because it was already incomplete. NULL when it has already asked.
ALTER TABLE sync_queue ADD COLUMN turn INTEGER CHECK (turn BETWEEN 1 AND 3);
-- How many times in a row the store failed when it was asked about the game.
ALTER TABLE sync_queue ADD COLUMN failures INTEGER NOT NULL DEFAULT 0;
-- 1 when the person does not want to hear again that it is incomplete.
ALTER TABLE sync_queue ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1));

-- Until now, every sync asked about every game.
UPDATE sync_queue SET turn = 1 WHERE NOT incomplete;
UPDATE accounts SET checking = EXISTS (
    SELECT 1 FROM sync_queue WHERE sync_queue.store = accounts.store AND NOT sync_queue.incomplete
);

-- The programs without achievements. They do not enter the library, and without this they would seem
-- new every time.
CREATE TABLE left_out (
    store TEXT NOT NULL,
    store_id TEXT NOT NULL,
    -- NULL when the store does not say.
    playtime_minutes INTEGER,
    PRIMARY KEY (store, store_id)
) STRICT;
