CREATE TABLE potlis (
  id          INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  emoji       TEXT,
  color       TEXT,
  position    INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL
);

CREATE TABLE links (
  id          INTEGER PRIMARY KEY,
  potli_id    INTEGER NOT NULL REFERENCES potlis(id) ON DELETE CASCADE,
  url         TEXT NOT NULL,
  title       TEXT,
  note        TEXT,
  price       TEXT,
  done        INTEGER NOT NULL DEFAULT 0,
  position    INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL
);

CREATE INDEX idx_links_potli ON links(potli_id, position);
CREATE INDEX idx_links_url ON links(url);

-- Inbox has a fixed id so code can find it without a flag column.
INSERT INTO potlis (id, name, emoji, position, created_at)
VALUES (1, 'Inbox', '📥', 0, CAST(strftime('%s', 'now') AS INTEGER));
