package bench;

import java.io.IOException;

import jakarta.servlet.Filter;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.ServletRequest;
import jakarta.servlet.ServletResponse;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;

/**
 * Times each request by its kind, and answers the benchmark's routes, {@code /bench/stats} and {@code /bench/reset}:
 * the filter in front of Wicket.
 */
public final class Timing implements Filter
{
	@Override
	public void doFilter(ServletRequest req, ServletResponse res, FilterChain chain) throws IOException, ServletException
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
			: request.getMethod().equals("POST") ? "post" : request.getQueryString() == null ? "new" : "get";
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
