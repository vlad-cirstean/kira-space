-- P781: the Timeline response pane is gone; tabs left on it reopen on Body.
UPDATE tabs SET state_json = json_set(state_json, '$.responsePane', 'body')
WHERE kind = 'http-request' AND json_extract(state_json, '$.responsePane') = 'timeline';
