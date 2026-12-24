package bench;

import org.apache.wicket.DefaultPageManagerProvider;
import org.apache.wicket.Page;
import org.apache.wicket.RuntimeConfigurationType;
import org.apache.wicket.page.PageManager;
import org.apache.wicket.pageStore.IPageStore;
import org.apache.wicket.pageStore.InSessionPageStore;
import org.apache.wicket.pageStore.RequestPageStore;
import org.apache.wicket.protocol.http.WebApplication;
import org.apache.wicket.serialize.java.JavaSerializer;

import bench.showcase.ButtonPage;
import bench.showcase.CustomerPage;
import bench.showcase.Customers;
import bench.showcase.CustomersPage;
import bench.showcase.FiftyPage;
import bench.showcase.JdbcCustomers;
import bench.showcase.MemoryCustomers;

/**
 * The application: the big page at {@code /big}, in deployment mode, with Wicket's default page manager, whose
 * serializer and disk store are only timed.
 * <p>
 * Beside it are the showcase's pages, {@code /customers}, {@code /customer/<id>}, {@code /button} and {@code /fifty},
 * whose customers are in the PostgreSQL at {@code -Ddatabase}, a JDBC URL, or in memory without it.
 * <p>
 * With {@code -Dpages=session} the session keeps the last page, and serializes it when the container replicates the
 * session. The default page manager leaves the page out then: it stays in the files of the server that made it, so
 * another server has the session without its page.
 */
public class BenchApplication extends WebApplication
{
	private final Customers customers;

	public BenchApplication()
	{
		this(System.getProperty("database") == null ? new MemoryCustomers()
			: new JdbcCustomers(System.getProperty("database")));
	}

	protected BenchApplication(Customers customers)
	{
		this.customers = customers;
	}

	/** The customers of the showcase's pages, which look them up here and never keep them. */
	public static Customers customers()
	{
		return ((BenchApplication)get()).customers;
	}

	@Override
	public Class<? extends Page> getHomePage()
	{
		return BigPage.class;
	}

	@Override
	public RuntimeConfigurationType getConfigurationType()
	{
		return RuntimeConfigurationType.DEPLOYMENT;
	}

	@Override
	protected void init()
	{
		super.init();
		Customer.create(Integer.getInteger("rows", 2000));
		mountPage("/customers", CustomersPage.class);
		mountPage("/customer/${id}", CustomerPage.class);
		mountPage("/button", ButtonPage.class);
		mountPage("/fifty", FiftyPage.class);
		getFrameworkSettings().setSerializer(new TimingSerializer(new JavaSerializer(getApplicationKey())));
		if ("session".equals(System.getProperty("pages")))
		{
			setPageManagerProvider(() -> new PageManager(
				new RequestPageStore(new InSessionPageStore(1, getFrameworkSettings().getSerializer()))));
			mountPage("/big", BigPage.class);
			return;
		}
		setPageManagerProvider(new DefaultPageManagerProvider(this)
		{
			@Override
			protected IPageStore newPersistentStore()
			{
				return new TimedDiskStore(super.newPersistentStore());
			}
		});
		mountPage("/big", BigPage.class);
	}
}
