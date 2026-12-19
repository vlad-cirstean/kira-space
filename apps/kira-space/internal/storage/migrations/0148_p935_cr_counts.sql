-- Comment and review totals of host change requests, read from the host sync; NULL when the host
-- does not say.
ALTER TABLE git_host_change_requests ADD COLUMN comment_count INTEGER;
ALTER TABLE git_host_change_requests ADD COLUMN review_count INTEGER;
