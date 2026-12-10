-- A known host reached through acmd's Tailscale node: its address is its
-- node's name on the tailnet, and the port.
ALTER TABLE remote_hosts ADD COLUMN tailnet INTEGER NOT NULL DEFAULT 0;
