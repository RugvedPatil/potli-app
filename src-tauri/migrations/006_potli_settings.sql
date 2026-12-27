-- Per-potli "Show totals" (Potli settings). On for every existing potli.
ALTER TABLE potlis ADD COLUMN show_totals INTEGER NOT NULL DEFAULT 1
    CHECK (show_totals IN (0, 1));
