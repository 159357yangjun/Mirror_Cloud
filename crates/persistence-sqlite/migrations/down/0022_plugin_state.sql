-- DATA-LOSS-WARNING: drops plugin-owned small state recorded by 0022.
-- Existing local assets, variants, deployments and remote objects are untouched:
-- plugin_state holds only plugin bookkeeping, never business data.
DROP TABLE IF EXISTS plugin_state;
