package library.books;

import java.util.Comparator;
import java.util.Iterator;

import org.apache.wicket.extensions.markup.html.repeater.data.sort.SortOrder;
import org.apache.wicket.extensions.markup.html.repeater.util.SortableDataProvider;
import org.apache.wicket.model.IModel;
import org.apache.wicket.model.Model;

import library.LibraryApplication;

/** The books, a page of them at a time, sorted by the title, the author or the year. */
public class BookProvider extends SortableDataProvider<Book, String> {
    public BookProvider() {
        setSort("title", SortOrder.ASCENDING);
    }

    @Override
    public Iterator<? extends Book> iterator(long first, long count) {
        Comparator<Book> order = switch (getSort().getProperty()) {
            case "author" -> Comparator.comparing(Book::author);
            case "year" -> Comparator.comparing(Book::year);
            default -> Comparator.comparing(Book::title);
        };
        if (!getSort().isAscending()) {
            order = order.reversed();
        }
        return LibraryApplication.get().books().all().stream().sorted(order).skip(first).limit(count).iterator();
    }

    @Override
    public long size() {
        return LibraryApplication.get().books().count();
    }

    @Override
    public IModel<Book> model(Book book) {
        return Model.of(book);
    }
}
