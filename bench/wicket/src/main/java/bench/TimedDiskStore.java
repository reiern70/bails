package bench;

import org.apache.wicket.page.IManageablePage;
import org.apache.wicket.pageStore.DelegatingPageStore;
import org.apache.wicket.pageStore.IPageContext;
import org.apache.wicket.pageStore.IPageStore;
import org.apache.wicket.pageStore.SerializedPage;

/**
 * Wicket's {@code DiskPageStore}, timed: the time it takes to write each serialized page to its file. Wicket writes
 * from a thread of its own ({@code AsynchronousPageStore}), after the request has answered.
 */
final class TimedDiskStore extends DelegatingPageStore
{
	TimedDiskStore(IPageStore delegate)
	{
		super(delegate);
	}

	/** A {@code DelegatingPageStore} says no by default, which would write the page within the request. */
	@Override
	public boolean canBeAsynchronous(IPageContext context)
	{
		return getDelegate().canBeAsynchronous(context);
	}

	@Override
	public void addPage(IPageContext context, IManageablePage page)
	{
		long start = System.nanoTime();
		super.addPage(context, page);
		Recorder.writeNanos.addAndGet(System.nanoTime() - start);
		Recorder.writes.incrementAndGet();
		if (page instanceof SerializedPage serialized)
		{
			Recorder.writtenBytes.addAndGet(serialized.getData().length);
		}
	}
}
