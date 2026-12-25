package com.clinic;

import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.TextField;
import org.apache.wicket.markup.html.panel.Panel;
import org.apache.wicket.model.PropertyModel;

public class SearchPanel extends Panel {
    private String words;

    public SearchPanel(String id) {
        super(id);
        Form<Void> form = new Form<Void>("form") {
            @Override
            protected void onSubmit() {
                setResponsePage(new ResultsPage(words));
            }
        };
        form.add(new TextField<String>("words", new PropertyModel<>(this, "words")));
        add(form);
    }
}
