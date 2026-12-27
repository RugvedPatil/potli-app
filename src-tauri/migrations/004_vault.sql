-- Photo vault: only facts about each photo live here. The photos themselves
-- are encrypted files in the app's no-backup folder, keyed by `id`.
CREATE TABLE vault_items (
    id         TEXT PRIMARY KEY,
    mime       TEXT NOT NULL,
    bytes      INTEGER NOT NULL,
    width      INTEGER NOT NULL,
    height     INTEGER NOT NULL,
    added_at   INTEGER NOT NULL
);

CREATE INDEX vault_items_added ON vault_items(added_at);
