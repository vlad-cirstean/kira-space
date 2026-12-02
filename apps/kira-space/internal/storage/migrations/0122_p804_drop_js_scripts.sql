-- P804: run_query scripts are gone; drop the switch that enabled them.
DELETE FROM settings WHERE key = 'dbMcp.scripts';
