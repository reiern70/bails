package bench;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * What the benchmark counts in the server: the time of each request by its kind, and what the page store did. The
 * driver resets it before each measured run and reads it after, at {@code /bench/stats}.
 */
public final class Recorder
{
	private static final Map<String, List<Long>> requests = new TreeMap<>();

	static final AtomicLong saves = new AtomicLong();
	static final AtomicLong saveNanos = new AtomicLong();
	static final AtomicLong stateBytes = new AtomicLong();
	static final AtomicLong lastStateBytes = new AtomicLong();
	static final AtomicLong maxStateBytes = new AtomicLong();
	static final AtomicLong loads = new AtomicLong();
	static final AtomicLong loadNanos = new AtomicLong();
	static final AtomicLong writes = new AtomicLong();
	static final AtomicLong writeNanos = new AtomicLong();
	static final AtomicLong writtenBytes = new AtomicLong();

	/** The JVM's threads' allocated bytes at the last reset, with HotSpot's own counter. */
	private static long allocatedAtReset = allocated();

	private Recorder()
	{
	}

	static synchronized void request(String kind, long nanos)
	{
		requests.computeIfAbsent(kind, k -> new ArrayList<>()).add(nanos);
	}

	static synchronized void reset()
	{
		requests.clear();
		for (AtomicLong counter : List.of(saves, saveNanos, stateBytes, lastStateBytes, maxStateBytes, loads, loadNanos,
				writes, writeNanos, writtenBytes))
		{
			counter.set(0);
		}
		allocatedAtReset = allocated();
	}

	static synchronized String json()
	{
		StringBuilder json = new StringBuilder("{\"requests\":{");
		String separator = "";
		for (Map.Entry<String, List<Long>> entry : requests.entrySet())
		{
			long[] times = entry.getValue().stream().mapToLong(Long::longValue).toArray();
			Arrays.sort(times);
			long sum = Arrays.stream(times).sum();
			json.append(separator)
				.append('"')
				.append(entry.getKey())
				.append("\":{\"count\":")
				.append(times.length)
				.append(",\"mean_us\":")
				.append(times.length == 0 ? 0 : sum / times.length / 1000.0)
				.append(",\"p50_us\":")
				.append(percentile(times, 50))
				.append(",\"p95_us\":")
				.append(percentile(times, 95))
				.append(",\"p99_us\":")
				.append(percentile(times, 99))
				.append('}');
			separator = ",";
		}
		json.append("},\"store\":{")
			.append("\"saves\":").append(saves.get())
			.append(",\"save_nanos\":").append(saveNanos.get())
			.append(",\"state_bytes\":").append(stateBytes.get())
			.append(",\"last_state_bytes\":").append(lastStateBytes.get())
			.append(",\"max_state_bytes\":").append(maxStateBytes.get())
			.append(",\"loads\":").append(loads.get())
			.append(",\"load_nanos\":").append(loadNanos.get())
			.append(",\"writes\":").append(writes.get())
			.append(",\"write_nanos\":").append(writeNanos.get())
			.append(",\"written_bytes\":").append(writtenBytes.get())
			.append("},\"alloc\":{\"bytes\":").append(allocated() - allocatedAtReset)
			.append("}}");
		return json.toString();
	}

	/** The bytes all the JVM's threads allocated since it started (HotSpot's counter, which collectors do not reset). */
	private static long allocated()
	{
		return ((com.sun.management.ThreadMXBean)java.lang.management.ManagementFactory.getThreadMXBean())
			.getTotalThreadAllocatedBytes();
	}

	private static double percentile(long[] sorted, int percent)
	{
		if (sorted.length == 0)
		{
			return 0;
		}
		int index = (int)Math.ceil(percent / 100.0 * sorted.length) - 1;
		return sorted[Math.max(0, index)] / 1000.0;
	}
}
