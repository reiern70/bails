package bench;

import org.apache.wicket.serialize.ISerializer;

/**
 * Wicket's default serializer, {@code JavaSerializer}, timed: the page store serializes each page it keeps with it,
 * and deserializes with it the pages it reads back from disk.
 */
final class TimingSerializer implements ISerializer
{
	private final ISerializer delegate;

	TimingSerializer(ISerializer delegate)
	{
		this.delegate = delegate;
	}

	@Override
	public byte[] serialize(Object object)
	{
		long start = System.nanoTime();
		byte[] bytes = delegate.serialize(object);
		Recorder.saveNanos.addAndGet(System.nanoTime() - start);
		Recorder.saves.incrementAndGet();
		if (bytes != null)
		{
			Recorder.stateBytes.addAndGet(bytes.length);
			Recorder.lastStateBytes.set(bytes.length);
			Recorder.maxStateBytes.accumulateAndGet(bytes.length, Math::max);
		}
		return bytes;
	}

	@Override
	public Object deserialize(byte[] data)
	{
		long start = System.nanoTime();
		Object object = delegate.deserialize(data);
		Recorder.loadNanos.addAndGet(System.nanoTime() - start);
		Recorder.loads.incrementAndGet();
		return object;
	}
}
