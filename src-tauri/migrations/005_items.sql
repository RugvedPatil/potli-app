-- A potli now holds three kinds of item. The table keeps its name and every
-- row keeps its id, group, position, price and bought state: existing rows
-- are all links. A rebuild would cascade-delete pictures, so ALTER instead.
--   link:  url, title, note, price
--   photo: url '', title = caption, price; the picture is in link_images
--   note:  url '', title, note = the text; no price
ALTER TABLE links ADD COLUMN kind TEXT NOT NULL DEFAULT 'link'
    CHECK (kind IN ('link', 'photo', 'note'));
