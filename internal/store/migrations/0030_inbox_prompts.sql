-- Your side of a session's history: prompts are Inbox items of kind 'prompt',
-- kept handled, and answer is the option you picked in the Inbox.
ALTER TABLE inbox_items ADD COLUMN answer TEXT NOT NULL DEFAULT '';
