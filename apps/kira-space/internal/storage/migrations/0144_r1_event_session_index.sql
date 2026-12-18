-- Session status lookups (LatestSessionStatuses) filter ade_task_events by actor_session.
CREATE INDEX ade_task_events_session ON ade_task_events (actor_session, kind);
