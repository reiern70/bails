package bench.showcase;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.List;

import com.zaxxer.hikari.HikariConfig;
import com.zaxxer.hikari.HikariDataSource;

/**
 * The customers in PostgreSQL, with plain JDBC and a HikariCP pool of 10 connections, as many as Bails'.
 */
public class JdbcCustomers implements Customers
{
	private static final String COLUMNS = "SELECT id, name, email, city, credit FROM customer";

	private final HikariDataSource pool;

	public JdbcCustomers(String url)
	{
		HikariConfig config = new HikariConfig();
		config.setJdbcUrl(url);
		config.setMaximumPoolSize(10);
		pool = new HikariDataSource(config);
	}

	private interface Read<T>
	{
		T read(ResultSet result) throws SQLException;
	}

	private <T> T query(String sql, Read<T> read, Object... values)
	{
		try (Connection connection = pool.getConnection();
			PreparedStatement statement = connection.prepareStatement(sql))
		{
			for (int i = 0; i < values.length; i++)
			{
				statement.setObject(i + 1, values[i]);
			}
			try (ResultSet result = statement.executeQuery())
			{
				return read.read(result);
			}
		}
		catch (SQLException e)
		{
			throw new IllegalStateException("the database failed", e);
		}
	}

	private static Customer customer(ResultSet row) throws SQLException
	{
		return new Customer(row.getInt(1), row.getString(2), row.getString(3), row.getString(4), row.getInt(5));
	}

	private static List<Customer> customers(ResultSet result) throws SQLException
	{
		List<Customer> customers = new ArrayList<>();
		while (result.next())
		{
			customers.add(customer(result));
		}
		return customers;
	}

	private static long count(ResultSet result) throws SQLException
	{
		result.next();
		return result.getLong(1);
	}

	@Override
	public long count(String filter)
	{
		return filter.isEmpty() ? query("SELECT COUNT(*) FROM customer", JdbcCustomers::count)
			: query("SELECT COUNT(*) FROM customer WHERE name LIKE ?", JdbcCustomers::count, Customers.pattern(filter));
	}

	@Override
	public List<Customer> page(String filter, String sort, boolean ascending, long first, long count)
	{
		String page = " ORDER BY " + Customers.order(sort, ascending) + " LIMIT ? OFFSET ?";
		return filter.isEmpty() ? query(COLUMNS + page, JdbcCustomers::customers, count, first)
			: query(COLUMNS + " WHERE name LIKE ?" + page, JdbcCustomers::customers, Customers.pattern(filter), count,
				first);
	}

	@Override
	public Customer find(int id)
	{
		return query(COLUMNS + " WHERE id = ?", result -> result.next() ? customer(result) : null, id);
	}

	@Override
	public void save(Customer customer)
	{
		try (Connection connection = pool.getConnection();
			PreparedStatement statement = connection
				.prepareStatement("UPDATE customer SET name = ?, email = ?, city = ?, credit = ? WHERE id = ?"))
		{
			statement.setString(1, customer.getName());
			statement.setString(2, customer.getEmail());
			statement.setString(3, customer.getCity());
			statement.setInt(4, customer.getCredit());
			statement.setInt(5, customer.getId());
			statement.executeUpdate();
		}
		catch (SQLException e)
		{
			throw new IllegalStateException("the database failed", e);
		}
	}
}
