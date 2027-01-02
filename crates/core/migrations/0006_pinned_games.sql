-- The games whose missing achievements the person wants to see together.
CREATE TABLE pinned_games (
    -- From the first one that was pinned to the last one.
    place INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL UNIQUE REFERENCES games (id)
) STRICT;
