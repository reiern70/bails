package bench.showcase;

import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.form.Button;
import org.apache.wicket.markup.html.form.DropDownChoice;
import org.apache.wicket.markup.html.form.EmailTextField;
import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.NumberTextField;
import org.apache.wicket.markup.html.form.TextField;
import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.panel.FeedbackPanel;
import org.apache.wicket.model.CompoundPropertyModel;
import org.apache.wicket.model.Model;
import org.apache.wicket.request.mapper.parameter.PageParameters;
import org.apache.wicket.validation.validator.StringValidator;

import bench.BenchApplication;

/**
 * The form that edits a customer, with validation and feedback. The customer is read for each request and never kept.
 */
public class CustomerPage extends WebPage
{
	private static final long serialVersionUID = 1L;

	public CustomerPage(PageParameters parameters)
	{
		super(parameters);
		add(new FeedbackPanel("messages"));
		Form<Customer> form = new Form<>("form",
			new CompoundPropertyModel<>(new CustomersPage.CustomerModel(parameters.get("id").toInt())));
		form.add(new TextField<String>("name").add(StringValidator.maximumLength(80)).setRequired(true)
			.setLabel(Model.of("Name")));
		form.add(new EmailTextField("email").setRequired(true).setLabel(Model.of("Email")));
		form.add(new DropDownChoice<>("city", Customers.CITIES).setRequired(true).setLabel(Model.of("City")));
		form.add(new NumberTextField<Integer>("credit").setMinimum(0).setMaximum(10_000).setRequired(true)
			.setLabel(Model.of("Credit")));
		form.add(new Button("save")
		{
			private static final long serialVersionUID = 1L;

			@Override
			public void onSubmit()
			{
				Customer customer = form.getModelObject();
				BenchApplication.customers().save(customer);
				success(customer.getName() + " was saved.");
			}
		});
		form.add(new BookmarkablePageLink<>("back", CustomersPage.class));
		add(form);
	}
}
