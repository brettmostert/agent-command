-- A job's agent settings are only the model, the effort and the permission
-- mode now. Drop the values of the settings that went.
UPDATE jobs SET spec = json_remove(spec,
    '$.settings."allowed-tools"', '$.settings."disallowed-tools"', '$.settings."add-dir"',
    '$.settings."append-system-prompt"', '$.settings.agent', '$.settings."mcp-config"', '$.settings.settings')
  WHERE json_type(spec, '$.settings') = 'object';
