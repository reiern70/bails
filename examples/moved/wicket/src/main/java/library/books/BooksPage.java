package library.books;

import java.util.List;

import org.apache.wicket.extensions.ajax.markup.html.repeater.data.table.AjaxFallbackDefaultDataTable;
import org.apache.wicket.extensions.markup.html.repeater.data.grid.ICellPopulator;
import org.apache.wicket.extensions.markup.html.repeater.data.table.AbstractColumn;
import org.apache.wicket.extensions.markup.html.repeater.data.table.IColumn;
import org.apache.wicket.extensions.markup.html.repeater.data.table.LambdaColumn;
import org.apache.wicket.markup.repeater.Item;
import org.apache.wicket.model.IModel;
import org.apache.wicket.model.ResourceModel;

import library.BasePage;

/** The books in a table that sorts and turns its pages. */
public class BooksPage extends BasePage {
    private static final int ROWS = 10;

    public BooksPage() {
        List<IColumn<Book, String>> columns = List.of(
            new AbstractColumn<Book, String>(new ResourceModel("book.title"), "title") {
                @Override
                public void populateItem(Item<ICellPopulator<Book>> item, String id, IModel<Book> book) {
                    item.add(new BookLinkPanel(id, book));
                }
            },
            new LambdaColumn<>(new ResourceModel("book.author"), "author", Book::author),
            new LambdaColumn<>(new ResourceModel("book.year"), "year", Book::year));
        add(new AjaxFallbackDefaultDataTable<>("table", columns, new BookProvider(), ROWS));
    }
}
