-- P782: the Cookies panes are gone; tabs left on them reopen on Params and Body.
UPDATE tabs SET state_json = json_set(state_json, '$.requestPane', 'params')
WHERE kind = 'http-request' AND json_extract(state_json, '$.requestPane') = 'cookies';
UPDATE tabs SET state_json = json_set(state_json, '$.responsePane', 'body')
WHERE kind = 'http-request' AND json_extract(state_json, '$.responsePane') = 'cookies';
