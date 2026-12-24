package bench.showcase;

import java.util.Comparator;
import java.util.List;
import java.util.concurrent.locks.ReadWriteLock;
import java.util.concurrent.locks.ReentrantReadWriteLock;
import java.util.stream.IntStream;

/**
 * The customers in memory, customer {@code id} at {@code id - 1}, and the orders the table sorts them in, kept as they
 * change.
 */
public class MemoryCustomers implements Customers
{
	private static final int COUNT = 10_000;

	private final ReadWriteLock lock = new ReentrantReadWriteLock();
	private final Customer[] rows = IntStream.rangeClosed(1, COUNT).mapToObj(MemoryCustomers::customer)
		.toArray(Customer[]::new);
	private int[] byName;
	private int[] byCity;

	public MemoryCustomers()
	{
		sort();
	}

	private static Customer customer(int id)
	{
		return new Customer(id, String.format("Customer %05d", id * 7919 % 10_007), "customer" + id + "@example.com",
			CITIES.get(id * 7 % CITIES.size()), id * 13 % 5000);
	}

	private void sort()
	{
		byName = sorted(Comparator.comparing(at -> rows[at].getName()));
		byCity = sorted(Comparator.comparing(at -> rows[at].getCity()));
	}

	private static int[] sorted(Comparator<Integer> by)
	{
		return IntStream.range(0, COUNT).boxed().sorted(by.thenComparing(Comparator.naturalOrder()))
			.mapToInt(Integer::intValue).toArray();
	}

	private <T> T reading(java.util.function.Supplier<T> read)
	{
		lock.readLock().lock();
		try
		{
			return read.get();
		}
		finally
		{
			lock.readLock().unlock();
		}
	}

	@Override
	public long count(String filter)
	{
		return reading(() -> {
			if (filter.isEmpty())
			{
				return (long)COUNT;
			}
			long count = 0;
			for (Customer row : rows)
			{
				if (row.getName().contains(filter))
				{
					count++;
				}
			}
			return count;
		});
	}

	@Override
	public List<Customer> page(String filter, String sort, boolean ascending, long first, long count)
	{
		return reading(() -> {
			int[] order = "name".equals(sort) ? byName : "city".equals(sort) ? byCity : null;
			boolean reversed = order != null && !ascending;
			List<Customer> page = new java.util.ArrayList<>((int)count);
			long skip = first;
			for (int i = 0; i < COUNT && page.size() < count; i++)
			{
				int place = reversed ? COUNT - 1 - i : i;
				Customer row = rows[order == null ? place : order[place]];
				if (row.getName().contains(filter) && skip-- <= 0)
				{
					page.add(new Customer(row));
				}
			}
			return page;
		});
	}

	@Override
	public Customer find(int id)
	{
		return reading(() -> id < 1 || id > COUNT ? null : new Customer(rows[id - 1]));
	}

	@Override
	public void save(Customer customer)
	{
		lock.writeLock().lock();
		try
		{
			Customer old = rows[customer.getId() - 1];
			rows[customer.getId() - 1] = new Customer(customer);
			if (!old.getName().equals(customer.getName()) || !old.getCity().equals(customer.getCity()))
			{
				sort();
			}
		}
		finally
		{
			lock.writeLock().unlock();
		}
	}
}
