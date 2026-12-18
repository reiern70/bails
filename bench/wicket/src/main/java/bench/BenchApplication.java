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

/**
 * The application: the big page at {@code /big}, in deployment mode, with Wicket's default page manager, whose
 * serializer and disk store are only timed.
 * <p>
 * With {@code -Dpages=session} the session keeps the last page, and serializes it when the container replicates the
 * session. The default page manager leaves the page out then: it stays in the files of the server that made it, so
 * another server has the session without its page.
 */
public class BenchApplication extends WebApplication
{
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
