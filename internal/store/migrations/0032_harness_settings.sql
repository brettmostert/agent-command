-- A harness's settings by key (internal/harness.Setting), as a JSON object of
-- lists: the flags its sessions start with. The daemon moves the ones its
-- args had into them.
ALTER TABLE harnesses ADD COLUMN settings TEXT NOT NULL DEFAULT '{}';
