package library.books;

import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.panel.Panel;
import org.apache.wicket.model.IModel;
import org.apache.wicket.request.mapper.parameter.PageParameters;

/** The title of a book in the table, a link to its page. */
public class BookLinkPanel extends Panel {
    public BookLinkPanel(String id, IModel<Book> book) {
        super(id, book);
        PageParameters parameters = new PageParameters().set("id", book.getObject().id());
        BookmarkablePageLink<Void> link = new BookmarkablePageLink<>("link", BookPage.class, parameters);
        link.add(new Label("title", book.map(Book::title)));
        add(link);
    }
}
