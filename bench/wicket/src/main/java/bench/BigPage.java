package bench;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.AjaxLink;
import org.apache.wicket.markup.html.WebMarkupContainer;
import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.list.ListItem;
import org.apache.wicket.markup.html.list.ListView;
import org.apache.wicket.model.IModel;
import org.apache.wicket.model.LoadableDetachableModel;

/**
 * The big page of the benchmarks (#38), in Wicket: 2,000 customers in a table, each row with its name, its city, the
 * times it was clicked on this page and an Ajax link that adds one to them, which updates that row's count alone. The
 * rows are the row itself and four components, so the page renders 10,000 components. A link above the table reverses
 * the rows' order by Ajax, which updates the whole table.
 * <p>
 * Written as a careful Wicket developer would: the customers come through a {@link LoadableDetachableModel}, so they
 * are read for each request and never serialized with the page; the rows' models are the list item's model mapped to
 * a property, so the labels keep no copies of the data; the page keeps the order and the clicks alone.
 */
public class BigPage extends WebPage
{
	private static final long serialVersionUID = 1L;

	/** Whether the rows go from the last customer to the first. */
	private boolean descending;

	/** How many times each customer was clicked, by its id; only those clicked. */
	private final Map<Integer, Integer> clicks = new HashMap<>();

	public BigPage()
	{
		IModel<List<Customer>> customers = new LoadableDetachableModel<>()
		{
			private static final long serialVersionUID = 1L;

			@Override
			protected List<Customer> load()
			{
				List<Customer> all = Customer.all();
				if (descending)
				{
					List<Customer> reversed = new ArrayList<>(all);
					java.util.Collections.reverse(reversed);
					return reversed;
				}
				return all;
			}
		};

		WebMarkupContainer table = new WebMarkupContainer("table");
		table.setOutputMarkupId(true);
		add(table);

		add(new AjaxLink<Void>("reverse")
		{
			private static final long serialVersionUID = 1L;

			@Override
			public void onClick(AjaxRequestTarget target)
			{
				descending = !descending;
				target.add(table);
			}
		});

		table.add(new ListView<>("rows", customers)
		{
			private static final long serialVersionUID = 1L;

			@Override
			protected void populateItem(ListItem<Customer> item)
			{
				IModel<Customer> customer = item.getModel();
				item.add(new Label("name", customer.map(Customer::name)));
				item.add(new Label("city", customer.map(Customer::city)));
				Label count = new Label("clicks", customer.map(c -> clicks.getOrDefault(c.id(), 0)));
				count.setOutputMarkupId(true);
				item.add(count);
				item.add(new AjaxLink<Void>("click")
				{
					private static final long serialVersionUID = 1L;

					@Override
					public void onClick(AjaxRequestTarget target)
					{
						clicks.merge(customer.getObject().id(), 1, Integer::sum);
						target.add(count);
					}
				});
			}
		});
	}
}
