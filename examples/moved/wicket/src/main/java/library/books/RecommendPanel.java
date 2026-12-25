package library.books;

import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.AjaxLink;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.panel.Panel;

import library.LibraryApplication;

/** A book, how many readers recommend it, and a link to do so too. */
public class RecommendPanel extends Panel {
    public RecommendPanel(String id, long book) {
        super(id);
        Book shown = books().find(book);
        add(new Label("title", shown.title()));
        add(new Label("author", shown.author()));
        add(new Label("year", shown.year()));
        Label count = new Label("count", () -> books().recommendations(book));
        add(count.setOutputMarkupId(true));
        add(new AjaxLink<Void>("recommend") {
            @Override
            public void onClick(AjaxRequestTarget target) {
                books().recommend(book);
                target.add(count);
            }
        });
    }

    /** Looked up each time: a page that held them would have to be serialized with them. */
    private static Books books() {
        return LibraryApplication.get().books();
    }
}
