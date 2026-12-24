package bench.showcase;

import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.panel.Panel;
import org.apache.wicket.request.mapper.parameter.PageParameters;

/**
 * The link of a row to the page that edits its customer.
 */
class EditLink extends Panel
{
	private static final long serialVersionUID = 1L;

	EditLink(String id, int customer)
	{
		super(id);
		add(new BookmarkablePageLink<>("edit", CustomerPage.class, new PageParameters().set("id", customer)));
	}
}
