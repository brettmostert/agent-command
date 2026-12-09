-- The session that started a session ("" for none): acmd new inside a
-- session, or a hand-off. It's the parent's id on the same machine.
ALTER TABLE sessions ADD COLUMN parent_session TEXT NOT NULL DEFAULT '';
