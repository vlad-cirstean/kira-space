-- A message counts delivered once the agent reports the paste: when it was sent, and the ref the
-- receipt must name.
ALTER TABLE ade_task_events ADD COLUMN sent_at INTEGER NULL;
ALTER TABLE ade_task_events ADD COLUMN mail_ref TEXT NULL;
