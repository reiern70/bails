package com.clinic.type;

class KindPanel extends Panel {
    KindPanel(String id) {
        super(id);
        add(new Link<Void>("first-name") {
            public void onClick() {
            }
        }.add(new Label("firstName", "Dogs")));
        add(new ListView<Kind>("kinds") {
            protected void populateItem(ListItem<Kind> item) {
                item.add(new KindPanel("kind"));
                item.add(new CheckBox("chosen"));
            }
        });
    }
}
