package library.guests;

import java.time.LocalDate;

import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.form.AjaxButton;
import org.apache.wicket.markup.html.WebMarkupContainer;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.RequiredTextField;
import org.apache.wicket.markup.html.form.TextArea;
import org.apache.wicket.markup.html.list.ListItem;
import org.apache.wicket.markup.html.list.ListView;
import org.apache.wicket.model.CompoundPropertyModel;
import org.apache.wicket.model.LoadableDetachableModel;
import org.apache.wicket.model.Model;
import org.apache.wicket.model.StringResourceModel;
import org.apache.wicket.validation.validator.StringValidator;

import library.BasePage;
import library.LibraryApplication;

/** What visitors wrote, and a form to write too. */
public class GuestbookPage extends BasePage {
    public GuestbookPage() {
        WebMarkupContainer book = new WebMarkupContainer("book");
        book.setOutputMarkupId(true);
        add(book);
        book.add(new ListView<Entry>("entries", LoadableDetachableModel.of(() -> guestbook().entries())) {
            @Override
            protected void populateItem(ListItem<Entry> item) {
                item.add(new Label("name", item.getModel().map(Entry::getName)));
                item.add(new Label("day", item.getModel().map(Entry::getDay)));
                item.add(new Label("message", item.getModel().map(Entry::getMessage)));
            }
        });
        book.add(new Label("empty", new StringResourceModel("empty", this)) {
            @Override
            public boolean isVisible() {
                return guestbook().entries().isEmpty();
            }
        });

        Form<Entry> form = new Form<>("form", new CompoundPropertyModel<>(new Entry()));
        form.setOutputMarkupId(true);
        form.add(new RequiredTextField<String>("name").add(StringValidator.maximumLength(40)));
        form.add(new TextArea<String>("message").setRequired(true).add(StringValidator.maximumLength(500)));
        form.add(new AjaxButton("sign") {
            @Override
            protected void onSubmit(AjaxRequestTarget target) {
                Entry entry = form.getModelObject();
                entry.setDay(LocalDate.now());
                guestbook().add(entry);
                GuestbookPage.this.success(getString("thanks", Model.of(entry)));
                form.setModelObject(new Entry());
                target.add(feedback, form, book);
            }

            @Override
            protected void onError(AjaxRequestTarget target) {
                target.add(feedback);
            }
        });
        add(form);
    }

    private static Guestbook guestbook() {
        return LibraryApplication.get().guestbook();
    }
}
