-- A smart script run's finish call is stored on its row, so a run that outlives an app update ends
-- with what the agent reported before the update.
ALTER TABLE script_runs ADD COLUMN finish_json TEXT NOT NULL DEFAULT '' CHECK (finish_json = '' OR json_valid(finish_json));
