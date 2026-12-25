package com.clinic.pets;

import org.apache.wicket.markup.html.form.TextField;
import org.apache.wicket.markup.html.panel.Panel;

public class AddressPanel extends Panel {
    public AddressPanel(String id) {
        super(id);
        setOutputMarkupId(true);
    }

    @Override
    protected void onInitialize() {
        super.onInitialize();
        add(new TextField<String>("street"), new TextField<String>("city").setRequired(true));
    }
}
