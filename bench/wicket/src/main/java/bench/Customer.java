package bench;

import java.io.Serializable;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * A customer, as the table shows it: the same rows as the Bails application's.
 */
public record Customer(int id, String name, String city) implements Serializable
{
	private static final String[] CITIES = { "Panama", "Colon", "David", "Santiago", "Chitre", "Las Tablas", "Penonome",
			"Aguadulce", "Boquete", "Bocas" };

	/** The customers, in memory, read by the pages through a {@code LoadableDetachableModel}. */
	private static volatile List<Customer> all = List.of();

	static void create(int rows)
	{
		List<Customer> customers = new ArrayList<>(rows);
		for (int id = 1; id <= rows; id++)
		{
			customers.add(new Customer(id, String.format("Customer %05d", id), CITIES[(id * 7) % CITIES.length]));
		}
		all = Collections.unmodifiableList(customers);
	}

	/** All the customers, as a repository would give them. */
	public static List<Customer> all()
	{
		return all;
	}
}
