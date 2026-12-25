package library.books;

import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.request.http.flow.AbortWithHttpErrorCodeException;
import org.apache.wicket.request.mapper.parameter.PageParameters;

import library.BasePage;
import library.LibraryApplication;

/** One book, at its own address. */
public class BookPage extends BasePage {
    public BookPage(PageParameters parameters) {
        super(parameters);
        long id = parameters.get("id").toLong();
        if (LibraryApplication.get().books().find(id) == null) {
            throw new AbortWithHttpErrorCodeException(404);
        }
        add(new RecommendPanel("book", id));
        add(new BookmarkablePageLink<>("all", BooksPage.class));
    }
}
