package bench.showcase;

import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.AjaxLink;
import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.basic.Label;

/**
 * A link that updates one component by Ajax: how many times it was clicked.
 */
public class ButtonPage extends WebPage
{
	private static final long serialVersionUID = 1L;

	private int count;

	public ButtonPage()
	{
		Label label = new Label("count", () -> count);
		label.setOutputMarkupId(true);
		add(label);
		add(new AjaxLink<Void>("click")
		{
			private static final long serialVersionUID = 1L;

			@Override
			public void onClick(AjaxRequestTarget target)
			{
				count++;
				target.add(label);
			}
		});
	}
}
