-- Preview pictures, kept apart from links so list queries stay small and
-- "Clear saved pictures" is one DELETE. Removed with their link.
CREATE TABLE link_images (
  link_id     INTEGER PRIMARY KEY REFERENCES links(id) ON DELETE CASCADE,
  mime        TEXT NOT NULL,
  bytes       BLOB NOT NULL,
  fetched_at  INTEGER NOT NULL
);
