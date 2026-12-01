-- kira:foreign-keys off
-- P766: task statuses get their own 9-colour palette (grey, red, orange, amber, green, cyan, blue, purple,
-- pink). The 16 old names map to the nearest OKLCH hue; brown is a desaturated orange. ade_task_status_defaults
-- and ade_tasks reference the table, so it rebuilds in place with foreign keys off.
CREATE TABLE ade_task_statuses_new (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
  color TEXT NOT NULL CHECK (color IN ('grey', 'red', 'orange', 'amber', 'green', 'cyan', 'blue', 'purple', 'pink')),
  position INTEGER NOT NULL CHECK (position >= 0)
) STRICT;

INSERT INTO ade_task_statuses_new (id, name, color, position)
SELECT id, name,
  CASE color
    WHEN 'brown' THEN 'orange'
    WHEN 'yellow' THEN 'amber'
    WHEN 'lime' THEN 'green'
    WHEN 'teal' THEN 'cyan'
    WHEN 'sky' THEN 'cyan'
    WHEN 'indigo' THEN 'blue'
    WHEN 'violet' THEN 'purple'
    ELSE color
  END,
  position
FROM ade_task_statuses;

DROP TABLE ade_task_statuses;
ALTER TABLE ade_task_statuses_new RENAME TO ade_task_statuses;
