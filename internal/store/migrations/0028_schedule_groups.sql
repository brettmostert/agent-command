-- A group with a job_id is a schedule group: it holds only that scheduled
-- job's runs. Its name follows the job's, which needn't be unique, so it's
-- left out of the rule that live group names are.
ALTER TABLE groups ADD COLUMN job_id TEXT NOT NULL DEFAULT '';
DROP INDEX groups_live_name;
CREATE UNIQUE INDEX groups_live_name ON groups (lower(name)) WHERE archived_at = 0 AND job_id = '';
CREATE INDEX groups_job ON groups (job_id) WHERE job_id != '';

-- Every run is a new session now. A job that continued a session, or reused
-- one, runs in a new session in that folder each time.
UPDATE jobs SET spec = json_set(spec, '$.where', 'folder')
  WHERE json_extract(spec, '$.where') = 'session';

-- Each job gets its schedule group, in the job's group: the group itself
-- when it's at the top, else the group it's inside (groups nest two levels).
INSERT INTO groups (id, name, color, sort_key, created_at, archived_at, path, parent_id, job_id)
SELECT 'S' || j.id, json_extract(j.spec, '$.name'),
    coalesce((SELECT p.color FROM groups p WHERE p.id = g.parent), 'blue'),
    100000 + 10 * j.rowid, j.created_at, 0, '', coalesce(g.parent, ''), j.id
FROM jobs j
LEFT JOIN (SELECT id, CASE WHEN parent_id = '' THEN id ELSE parent_id END AS parent
           FROM groups WHERE archived_at = 0) g
  ON g.id = json_extract(j.spec, '$.group_id');

-- A job's live runs move into its schedule group, out of any set: a set's
-- sessions are all in one group. A set left with one session ends.
UPDATE sessions SET group_id = 'S' || job_id, set_id = '', set_order = 0
  WHERE job_id IN (SELECT id FROM jobs) AND host = '' AND status != 'archived';
UPDATE sessions SET set_id = '', set_order = 0
  WHERE set_id != '' AND set_id IN (SELECT set_id FROM sessions WHERE set_id != '' GROUP BY set_id HAVING count(*) < 2);
DELETE FROM sets WHERE id NOT IN (SELECT set_id FROM sessions WHERE set_id != '');

-- A job's group is its schedule group's parent, not part of its spec.
UPDATE jobs SET spec = json_remove(spec, '$.reuse', '$.session_id', '$.group_id');
