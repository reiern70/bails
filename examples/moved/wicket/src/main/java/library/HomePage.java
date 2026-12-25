package library;

import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.model.StringResourceModel;

import library.books.RecommendPanel;

/** Greets the visitor, and shows the book of the month. */
public class HomePage extends BasePage {
    private static final long BOOK_OF_THE_MONTH = 7;

    public HomePage() {
        add(new Label("greeting", new StringResourceModel("greeting", this).setParameters(LibraryApplication.get().books().count())));
        add(new RecommendPanel("month", BOOK_OF_THE_MONTH));
    }
}
