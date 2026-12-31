-- What the store page of a game says. NULL when the store does not say.
ALTER TABLE games ADD COLUMN large_cover TEXT;
ALTER TABLE games ADD COLUMN developers TEXT;
-- Seconds since 1970 in UTC.
ALTER TABLE games ADD COLUMN released_at INTEGER;
-- How many of every 100 reviews are positive, and how many reviews there are.
ALTER TABLE games ADD COLUMN positive_reviews INTEGER CHECK (positive_reviews BETWEEN 0 AND 100);
ALTER TABLE games ADD COLUMN reviews INTEGER;

ALTER TABLE sync_queue ADD COLUMN large_cover TEXT;
ALTER TABLE sync_queue ADD COLUMN developers TEXT;
ALTER TABLE sync_queue ADD COLUMN released_at INTEGER;
ALTER TABLE sync_queue ADD COLUMN positive_reviews INTEGER CHECK (positive_reviews BETWEEN 0 AND 100);
ALTER TABLE sync_queue ADD COLUMN reviews INTEGER;

-- Where the icon is in the store. NULL when the store does not say.
ALTER TABLE achievements ADD COLUMN icon TEXT;
-- Whether its description is a secret. NULL until a sync says it.
ALTER TABLE achievements ADD COLUMN secret INTEGER CHECK (secret IN (0, 1));
-- How many players have it, in tenths of a percent. NULL when the store does not say.
ALTER TABLE achievements ADD COLUMN rarity INTEGER CHECK (rarity BETWEEN 0 AND 1000);
