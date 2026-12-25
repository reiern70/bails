package com.clinic;

import com.clinic.pets.PetsPage;
import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.WebMarkupContainer;

public abstract class BasePage extends WebPage {
    protected BasePage() {
        WebMarkupContainer menu = new WebMarkupContainer("menu");
        menu.add(new BookmarkablePageLink<Void>("pets", PetsPage.class));
        add(menu.setOutputMarkupPlaceholderTag(true));
        add(new SearchPanel("search"));
        add(new Label("clinic", "The \u00e1nimo clinic"));
    }
}
