-- A child row without a parent, which only a run with foreign keys off could have left.
INSERT INTO environment_variables (id, environment_id, name, sort_order, created_at, updated_at)
  VALUES ('orphan', 'nowhere', 'n', 1, 1, 1);
