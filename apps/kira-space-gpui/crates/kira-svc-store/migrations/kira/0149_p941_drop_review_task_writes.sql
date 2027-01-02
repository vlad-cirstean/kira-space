-- A review task is a label now: an agent write no longer converts it, so the rule is gone.
DELETE FROM settings WHERE key = 'agent.reviewTaskWrites';
