package com.clinic.staffCards;

public abstract class CardPanel extends Panel {
    protected CardPanel(String id) {
        super(id);
        add(new Label("title", "On duty"));
    }
}
