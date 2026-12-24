package bench.spring;

import java.util.List;

import org.springframework.jdbc.core.RowMapper;
import org.springframework.jdbc.core.simple.JdbcClient;
import org.springframework.stereotype.Repository;
import org.springframework.transaction.annotation.Transactional;

import bench.showcase.Customer;
import bench.showcase.Customers;

/**
 * The customers in PostgreSQL, with Spring's {@code JdbcClient}, and a transaction around the write.
 */
@Repository
public class SpringCustomers implements Customers
{
	private static final String COLUMNS = "SELECT id, name, email, city, credit FROM customer";

	private static final RowMapper<Customer> CUSTOMER = (row, number) -> new Customer(row.getInt(1), row.getString(2),
		row.getString(3), row.getString(4), row.getInt(5));

	private final JdbcClient jdbc;

	public SpringCustomers(JdbcClient jdbc)
	{
		this.jdbc = jdbc;
	}

	@Override
	public long count(String filter)
	{
		return filter.isEmpty() ? jdbc.sql("SELECT COUNT(*) FROM customer").query(Long.class).single()
			: jdbc.sql("SELECT COUNT(*) FROM customer WHERE name LIKE ?").param(Customers.pattern(filter))
				.query(Long.class).single();
	}

	@Override
	public List<Customer> page(String filter, String sort, boolean ascending, long first, long count)
	{
		String page = " ORDER BY " + Customers.order(sort, ascending) + " LIMIT ? OFFSET ?";
		return filter.isEmpty() ? jdbc.sql(COLUMNS + page).params(count, first).query(CUSTOMER).list()
			: jdbc.sql(COLUMNS + " WHERE name LIKE ?" + page).params(Customers.pattern(filter), count, first)
				.query(CUSTOMER).list();
	}

	@Override
	public Customer find(int id)
	{
		return jdbc.sql(COLUMNS + " WHERE id = ?").param(id).query(CUSTOMER).optional().orElse(null);
	}

	@Override
	@Transactional
	public void save(Customer customer)
	{
		jdbc.sql("UPDATE customer SET name = ?, email = ?, city = ?, credit = ? WHERE id = ?")
			.params(customer.getName(), customer.getEmail(), customer.getCity(), customer.getCredit(), customer.getId())
			.update();
	}
}
