-- A fan-out is a group that runs one prompt in several harnesses: this is
-- its prompt, folder, worktree choice and each session's harness and
-- settings, as JSON ("" for any other group).
ALTER TABLE groups ADD COLUMN fanout TEXT NOT NULL DEFAULT '';
