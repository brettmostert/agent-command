-- A harness's settings for a fan-out's sessions, by key, as JSON: what the
-- New Fan-out form fills in for it, saved there as its default.
ALTER TABLE harnesses ADD COLUMN fanout_settings TEXT NOT NULL DEFAULT '{}';
