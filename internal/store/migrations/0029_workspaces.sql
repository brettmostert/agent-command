-- Workspaces: the top level, above groups and folders. Every host has a
-- default workspace, "local", which can't be archived. The daemon names it
-- after the host when its name is empty. Everything that exists moves into it.
CREATE TABLE workspaces (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    path        TEXT NOT NULL DEFAULT '',
    links       TEXT NOT NULL DEFAULT '[]', -- JSON array of {name, url}
    sort_key    INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    archived_at INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX workspaces_live_name ON workspaces (lower(name)) WHERE archived_at = 0 AND name != '';

INSERT INTO workspaces (id, name, sort_key, created_at)
VALUES ('local', '', 10, CAST(strftime('%s', 'now') AS INTEGER) * 1000);

-- A group inside another is in its parent's workspace; a session in a group
-- is in its group's. Both start in the default workspace.
ALTER TABLE groups ADD COLUMN workspace_id TEXT NOT NULL DEFAULT 'local';
ALTER TABLE sessions ADD COLUMN workspace_id TEXT NOT NULL DEFAULT 'local';
CREATE INDEX groups_workspace ON groups (workspace_id);
CREATE INDEX sessions_workspace ON sessions (workspace_id);

-- Group names are unique among a workspace's live groups, not the host's.
DROP INDEX groups_live_name;
CREATE UNIQUE INDEX groups_live_name ON groups (workspace_id, lower(name)) WHERE archived_at = 0 AND job_id = '';
