-- Where the cover is in the store. NULL when the store does not say.
ALTER TABLE games ADD COLUMN cover TEXT;
ALTER TABLE sync_queue ADD COLUMN cover TEXT;

-- How many games the store listed in the last sync.
ALTER TABLE accounts ADD COLUMN listed INTEGER NOT NULL DEFAULT 0;
UPDATE accounts SET listed =
    (SELECT count(*) FROM games WHERE games.store = accounts.store AND games.in_library)
    + (SELECT count(*) FROM sync_queue WHERE sync_queue.store = accounts.store AND NOT EXISTS (
        SELECT 1 FROM games
        WHERE games.store = sync_queue.store AND games.store_id = sync_queue.store_id
    ));

-- What the person chose. One that is not here has its initial value.
CREATE TABLE settings (
    name TEXT NOT NULL PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
