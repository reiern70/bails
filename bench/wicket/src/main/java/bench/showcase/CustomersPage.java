package bench.showcase;

import java.util.Iterator;
import java.util.List;

import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.form.AjaxButton;
import org.apache.wicket.extensions.ajax.markup.html.repeater.data.table.AjaxFallbackHeadersToolbar;
import org.apache.wicket.extensions.ajax.markup.html.repeater.data.table.AjaxNavigationToolbar;
import org.apache.wicket.extensions.markup.html.repeater.data.grid.ICellPopulator;
import org.apache.wicket.extensions.markup.html.repeater.data.table.AbstractColumn;
import org.apache.wicket.extensions.markup.html.repeater.data.table.DataTable;
import org.apache.wicket.extensions.markup.html.repeater.data.table.IColumn;
import org.apache.wicket.extensions.markup.html.repeater.data.table.LambdaColumn;
import org.apache.wicket.extensions.markup.html.repeater.data.table.NoRecordsToolbar;
import org.apache.wicket.extensions.markup.html.repeater.util.SortableDataProvider;
import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.TextField;
import org.apache.wicket.markup.repeater.Item;
import org.apache.wicket.model.IModel;
import org.apache.wicket.model.LambdaModel;
import org.apache.wicket.model.LoadableDetachableModel;
import org.apache.wicket.model.Model;

import bench.BenchApplication;

/**
 * The data table of the customers, 20 a page, whose paging, sorting and search update it by Ajax. The rows are read for
 * each request, and only their numbers stay in the page.
 */
public class CustomersPage extends WebPage
{
	private static final long serialVersionUID = 1L;

	private static final int PER_PAGE = 20;

	private String search = "";

	public CustomersPage()
	{
		Provider provider = new Provider();
		DataTable<Customer, String> table = new DataTable<>("customers",
			List.of(new LambdaColumn<>(Model.of("Number"), Customer::getId),
				new LambdaColumn<>(Model.of("Name"), "name", Customer::getName),
				new LambdaColumn<>(Model.of("Email"), Customer::getEmail),
				new LambdaColumn<>(Model.of("City"), "city", Customer::getCity),
				new LambdaColumn<>(Model.of("Credit"), Customer::getCredit), editColumn()),
			provider, PER_PAGE);
		table.addTopToolbar(new AjaxNavigationToolbar(table));
		table.addTopToolbar(new AjaxFallbackHeadersToolbar<>(table, provider));
		table.addBottomToolbar(new NoRecordsToolbar(table));
		table.setOutputMarkupId(true);

		Form<Void> form = new Form<>("search");
		form.add(new TextField<>("text", LambdaModel.of(() -> search, text -> search = text == null ? "" : text)));
		form.add(new AjaxButton("find")
		{
			private static final long serialVersionUID = 1L;

			@Override
			protected void onSubmit(AjaxRequestTarget target)
			{
				provider.filter = search;
				table.setCurrentPage(0);
				target.add(table);
			}
		});
		add(form, table);
	}

	private static IColumn<Customer, String> editColumn()
	{
		return new AbstractColumn<>(Model.of("Edit"))
		{
			private static final long serialVersionUID = 1L;

			@Override
			public void populateItem(Item<ICellPopulator<Customer>> cell, String id, IModel<Customer> customer)
			{
				cell.add(new EditLink(id, customer.getObject().getId()));
			}
		};
	}

	private static class Provider extends SortableDataProvider<Customer, String>
	{
		private static final long serialVersionUID = 1L;

		private String filter = "";

		@Override
		public Iterator<Customer> iterator(long first, long count)
		{
			String sort = getSort() == null ? null : getSort().getProperty();
			boolean ascending = getSort() == null || getSort().isAscending();
			return BenchApplication.customers().page(filter, sort, ascending, first, count).iterator();
		}

		@Override
		public long size()
		{
			return BenchApplication.customers().count(filter);
		}

		@Override
		public IModel<Customer> model(Customer customer)
		{
			return new CustomerModel(customer);
		}
	}

	/** A customer by its number, read again when a later request needs it. */
	static class CustomerModel extends LoadableDetachableModel<Customer>
	{
		private static final long serialVersionUID = 1L;

		private final int id;

		CustomerModel(int id)
		{
			this.id = id;
		}

		CustomerModel(Customer customer)
		{
			super(customer);
			id = customer.getId();
		}

		@Override
		protected Customer load()
		{
			return BenchApplication.customers().find(id);
		}
	}
}
