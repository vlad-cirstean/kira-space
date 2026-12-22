-- revenue per customer, paid orders only
select c.name as customer, count(*) as orders, sum(o.total) as revenue
from orders o
join customers c on c.id = o.customer_id
where o.status in ('paid', 'shipped', 'delivered')
and o.total >= 100.50
and o.created_at > now() - interval '30 days'
group by c.name
having coalesce(max(o.discount), 0) < 15
order by revenue desc
limit 25;

update orders set status = 'void' where id = 4217;
