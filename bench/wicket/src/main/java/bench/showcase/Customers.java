package bench.showcase;

import java.util.List;

/**
 * The customers, the same 10,000 as the Bails application's.
 */
public interface Customers
{
	List<String> CITIES = List.of("Panama", "Colon", "David", "Santiago", "Chitre", "Las Tablas", "Penonome", "Aguadulce",
		"Boquete", "Bocas");

	/** How many have {@code filter} in their name; all of them when it is empty. */
	long count(String filter);

	/** Those with {@code filter} in their name, by {@code sort}, {@code name}, {@code city} or else their number. */
	List<Customer> page(String filter, String sort, boolean ascending, long first, long count);

	/** Customer {@code id}, or {@code null}. */
	Customer find(int id);

	void save(Customer customer);

	/** The {@code ORDER BY} of a sort: one of these, never a text from a request. */
	static String order(String sort, boolean ascending)
	{
		if ("name".equals(sort))
		{
			return ascending ? "name, id" : "name DESC, id DESC";
		}
		if ("city".equals(sort))
		{
			return ascending ? "city, id" : "city DESC, id DESC";
		}
		return "id";
	}

	/** {@code text} anywhere, as a pattern of {@code LIKE}. */
	static String pattern(String text)
	{
		return "%" + text.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_") + "%";
	}
}
