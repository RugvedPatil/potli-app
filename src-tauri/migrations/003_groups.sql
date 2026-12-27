-- Groups inside a potli, and the date a price was recorded.

CREATE TABLE link_groups (
  id          INTEGER PRIMARY KEY,
  potli_id    INTEGER NOT NULL REFERENCES potlis(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  position    INTEGER NOT NULL DEFAULT 0,
  collapsed   INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL
);

CREATE INDEX idx_link_groups_potli ON link_groups(potli_id, position);

-- Deleting a group keeps its links; they become ungrouped.
ALTER TABLE links ADD COLUMN group_id INTEGER REFERENCES link_groups(id) ON DELETE SET NULL;
ALTER TABLE links ADD COLUMN price_at INTEGER;

CREATE INDEX idx_links_group ON links(group_id);

-- Best guess for prices saved before this column existed.
UPDATE links SET price_at = created_at WHERE price IS NOT NULL;
