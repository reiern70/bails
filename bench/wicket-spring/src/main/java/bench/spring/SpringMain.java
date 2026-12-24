package bench.spring;

import java.util.EnumSet;

import org.apache.wicket.protocol.http.WicketFilter;
import org.apache.wicket.spring.injection.annot.SpringComponentInjector;
import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;
import org.springframework.boot.web.servlet.FilterRegistrationBean;
import org.springframework.context.annotation.Bean;
import org.springframework.core.Ordered;

import bench.BenchApplication;
import bench.Timing;
import bench.showcase.Customers;
import jakarta.servlet.DispatcherType;

/**
 * The Wicket application on Spring Boot, with Spring Boot's defaults: its Tomcat, its filters and its HikariCP pool, of
 * 10 connections too. {@code application.properties} says the rest.
 */
@SpringBootApplication
public class SpringMain
{
	public static void main(String[] args)
	{
		SpringApplication.run(SpringMain.class, args);
	}

	/** The application, whose components Spring injects, as applications on Spring have it. */
	static class SpringBenchApplication extends BenchApplication
	{
		SpringBenchApplication(Customers customers)
		{
			super(customers);
		}

		@Override
		protected void init()
		{
			super.init();
			getComponentInstantiationListeners().add(new SpringComponentInjector(this));
		}
	}

	@Bean
	FilterRegistrationBean<Timing> timing()
	{
		FilterRegistrationBean<Timing> timing = new FilterRegistrationBean<>(new Timing());
		timing.setOrder(Ordered.HIGHEST_PRECEDENCE);
		return timing;
	}

	@Bean
	FilterRegistrationBean<WicketFilter> wicket(Customers customers)
	{
		FilterRegistrationBean<WicketFilter> wicket = new FilterRegistrationBean<>(
			new WicketFilter(new SpringBenchApplication(customers)));
		wicket.addInitParameter(WicketFilter.FILTER_MAPPING_PARAM, "/*");
		wicket.setDispatcherTypes(EnumSet.of(DispatcherType.REQUEST));
		return wicket;
	}
}
