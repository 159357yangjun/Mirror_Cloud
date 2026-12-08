-- P3: plugin-owned small state, keyed per plugin.
-- This replaces the pattern of giving every plugin its own table: a plugin stores its small
-- bookkeeping under (plugin_id, key) with an opaque JSON value. No kernel query reads value_json;
-- it is opaque to the host so a plugin's state shape can change without a migration.
CREATE TABLE IF NOT EXISTS plugin_state (
    plugin_id  TEXT NOT NULL,
    key        TEXT NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (plugin_id, key)
);
