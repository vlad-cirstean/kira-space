-- Tracked items keep only change request snapshots, for the timeline's pr.open, pr.merge and
-- ci.change: drop branch items, the seen state and the Updates settings.
DELETE FROM settings WHERE key IN ('tracking.changeRequest', 'tracking.branch');
DELETE FROM ade_tracked_items WHERE kind <> 'changeRequest';
ALTER TABLE ade_tracked_items DROP COLUMN seen_json;
ALTER TABLE ade_tracked_items DROP COLUMN seen_at;
ALTER TABLE ade_tracked_items DROP COLUMN changed_at;
ALTER TABLE ade_tracked_items DROP COLUMN observed_at;
ALTER TABLE ade_tracked_items DROP COLUMN kind;
