package bench;

import org.apache.wicket.DefaultPageManagerProvider;
import org.apache.wicket.Page;
import org.apache.wicket.RuntimeConfigurationType;
import org.apache.wicket.pageStore.IPageStore;
import org.apache.wicket.protocol.http.WebApplication;
import org.apache.wicket.serialize.java.JavaSerializer;

/**
 * The application: the big page at {@code /big}, in deployment mode, with Wicket's default page manager, whose
 * serializer and disk store are only timed.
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
