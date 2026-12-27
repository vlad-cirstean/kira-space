-- Orders report: join, CASE, parameters, literals.
-- Reviewed against the billing export.
CREATE TABLE orders (
  id          bigserial PRIMARY KEY,
  customer_id bigint NOT NULL,
  total       numeric(12, 2) NOT NULL DEFAULT 0.00,
  status      text NOT NULL,
  created_at  timestamptz NOT NULL DEFAULT now()
);

INSERT INTO orders (customer_id, total, status)
VALUES (1, 19.99, 'paid'), (2, 5.5, 'open'), (3, 120, 'refunded');

SELECT o.id,
       c.name AS client,
       o.total * 1.2 AS gross,
       CASE WHEN o.status = 'paid' THEN 'ok'
            WHEN o.status = 'open' THEN 'wait'
            ELSE 'check' END AS state
FROM orders o
JOIN customers c ON c.id = o.customer_id
WHERE o.created_at > $1
  AND c.region = :region
  AND o.total >= 10.5
ORDER BY o.created_at DESC
LIMIT 50;

/* Totals per customer.
   Block comment over two lines. */
SELECT customer_id, count(*) AS n, sum(total) AS spent
FROM orders
GROUP BY customer_id
HAVING sum(total) > 100;

-- broken: the next statement has no column list and a dangling WHERE
SELECT FROM orders WHERE ;

UPDATE orders SET status = 'paid' WHERE id = 2;
COMMIT;
-- end of report
