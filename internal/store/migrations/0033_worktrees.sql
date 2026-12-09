-- A session's worktree: the folder acmd made for it ("" for none), removed
-- when the session is deleted. A workspace's and a folder's worktree setup
-- command, run in each new worktree made from inside them ("" for none).
ALTER TABLE sessions ADD COLUMN worktree TEXT NOT NULL DEFAULT '';
ALTER TABLE groups ADD COLUMN worktree_setup TEXT NOT NULL DEFAULT '';
ALTER TABLE workspaces ADD COLUMN worktree_setup TEXT NOT NULL DEFAULT '';
