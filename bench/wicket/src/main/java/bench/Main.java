package bench;

import java.io.IOException;
import java.util.EnumSet;

import org.apache.wicket.protocol.http.WicketFilter;
import org.eclipse.jetty.ee11.servlet.FilterHolder;
import org.eclipse.jetty.ee11.servlet.ServletContextHandler;
import org.eclipse.jetty.server.Server;
import org.eclipse.jetty.server.ServerConnector;

import jakarta.servlet.DispatcherType;
import jakarta.servlet.Filter;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.ServletRequest;
import jakarta.servlet.ServletResponse;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;

/**
 * Starts the application on an embedded Jetty, at the port of {@code -Dport} (8082), with sessions in memory, as
 * Jetty keeps them by default. A filter in front of Wicket times each request and answers the benchmark's own routes,
 * {@code /bench/stats} and {@code /bench/reset}.
 */
public final class Main
{
	public static void main(String[] args) throws Exception
	{
		Server server = new Server();
		ServerConnector connector = new ServerConnector(server);
		connector.setHost("127.0.0.1");
		connector.setPort(Integer.getInteger("port", 8082));
		server.addConnector(connector);

		ServletContextHandler context = new ServletContextHandler(ServletContextHandler.SESSIONS);
		context.setContextPath("/");
		context.addFilter(new FilterHolder(new Timing()), "/*", EnumSet.of(DispatcherType.REQUEST));
		FilterHolder wicket = new FilterHolder(WicketFilter.class);
		wicket.setInitParameter("applicationClassName", BenchApplication.class.getName());
		wicket.setInitParameter(WicketFilter.FILTER_MAPPING_PARAM, "/*");
		context.addFilter(wicket, "/*", EnumSet.of(DispatcherType.REQUEST));
		server.setHandler(context);
		server.start();
		System.out.println("Wicket on http://127.0.0.1:" + connector.getLocalPort() + "/big, "
			+ Runtime.getRuntime().maxMemory() / (1024 * 1024) + " MB of heap, "
			+ Runtime.getRuntime().availableProcessors() + " processors");
		server.join();
	}

	/** Times each request by its kind, and answers the benchmark's routes. */
	static final class Timing implements Filter
	{
		@Override
		public void doFilter(ServletRequest req, ServletResponse res, FilterChain chain)
			throws IOException, ServletException
		{
			HttpServletRequest request = (HttpServletRequest)req;
			String path = request.getRequestURI();
			if (path.startsWith("/bench/"))
			{
				HttpServletResponse response = (HttpServletResponse)res;
				if (path.equals("/bench/reset"))
				{
					Recorder.reset();
				}
				response.setContentType("application/json");
				response.getWriter().write(Recorder.json());
				return;
			}
			String kind = request.getHeader("Wicket-Ajax") != null ? "ajax"
				: request.getQueryString() == null ? "new" : "get";
			long start = System.nanoTime();
			try
			{
				chain.doFilter(req, res);
			}
			finally
			{
				Recorder.request(kind, System.nanoTime() - start);
			}
		}
	}
}
