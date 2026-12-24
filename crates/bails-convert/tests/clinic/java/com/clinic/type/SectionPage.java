package com.clinic.type;

import com.clinic.BasePage;

public class SectionPage extends BasePage {
    public SectionPage() {
        WebMarkupContainer trail = new WebMarkupContainer("trail");
        add(trail);
        trail.add(new ListView<String>("steps") {
            @Override
            protected void populateItem(ListItem<String> item) {
                item.add(new Label("step", item.getModel()));
            }
        });
    }
}
