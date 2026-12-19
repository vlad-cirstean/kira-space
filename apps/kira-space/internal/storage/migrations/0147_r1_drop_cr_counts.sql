-- Comment and assignee counts of host change requests have no reader since the Updates feature
-- went; drop the columns.
ALTER TABLE git_host_change_requests DROP COLUMN comment_count;
ALTER TABLE git_host_change_requests DROP COLUMN assignees;
