package bench.showcase;

import java.util.List;

import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.list.ListItem;
import org.apache.wicket.markup.html.list.ListView;
import org.apache.wicket.model.IModel;
import org.apache.wicket.model.LoadableDetachableModel;

import bench.BenchApplication;

/**
 * A list of 50 customers. It has no links or forms, so it is stateless, and Wicket keeps nothing of it.
 */
public class FiftyPage extends WebPage
{
	private static final long serialVersionUID = 1L;

	public FiftyPage()
	{
		IModel<List<Customer>> customers = new LoadableDetachableModel<>()
		{
			private static final long serialVersionUID = 1L;

			@Override
			protected List<Customer> load()
			{
				return BenchApplication.customers().page("", null, true, 0, 50);
			}
		};
		add(new ListView<>("rows", customers)
		{
			private static final long serialVersionUID = 1L;

			@Override
			protected void populateItem(ListItem<Customer> item)
			{
				IModel<Customer> customer = item.getModel();
				item.add(new Label("id", customer.map(Customer::getId)));
				item.add(new Label("name", customer.map(Customer::getName)));
				item.add(new Label("email", customer.map(Customer::getEmail)));
				item.add(new Label("city", customer.map(Customer::getCity)));
				item.add(new Label("credit", customer.map(Customer::getCredit)));
			}
		});
	}
}
