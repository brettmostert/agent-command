-- A session's sub-agents (Claude's Agent tool), as JSON: core.Subagent.
ALTER TABLE sessions ADD COLUMN subagents TEXT NOT NULL DEFAULT '';
