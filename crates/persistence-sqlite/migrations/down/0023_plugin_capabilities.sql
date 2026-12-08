-- DATA-LOSS-WARNING: drops per-item capability grants recorded by 0023.
-- Losing these rows only means every capability falls back to not-granted, which is the safe
-- direction: no authority is silently retained. Business data is untouched.
DROP TABLE IF EXISTS plugin_capabilities;
