-- P3: per-item capability grants.
-- A plugin declares capabilities in its manifest; this table records which of them the host has
-- actually granted. granted defaults to 0 so a newly discovered capability is never silently
-- trusted: an upgrade must not expand a plugin's authority without an explicit grant.
CREATE TABLE IF NOT EXISTS plugin_capabilities (
    plugin_id  TEXT NOT NULL,
    capability TEXT NOT NULL,
    name       TEXT NOT NULL,
    granted    INTEGER NOT NULL DEFAULT 0,
    granted_at TEXT,
    PRIMARY KEY (plugin_id, capability, name)
);
