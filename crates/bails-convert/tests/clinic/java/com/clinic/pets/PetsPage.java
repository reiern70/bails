package com.clinic.pets;

import com.clinic.BasePage;
import org.apache.wicket.ajax.AjaxRequestTarget;
import org.apache.wicket.ajax.markup.html.AjaxLink;
import org.apache.wicket.markup.html.WebMarkupContainer;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.list.ListItem;
import org.apache.wicket.markup.html.list.ListView;
import org.apache.wicket.model.LoadableDetachableModel;

public class PetsPage extends BasePage {
    private boolean all;

    public PetsPage() {
        WebMarkupContainer list = new WebMarkupContainer("list");
        list.setOutputMarkupId(true);
        list.add(new ListView<Pet>("pets", LoadableDetachableModel.of(() -> service().pets(all))) {
            @Override
            protected void populateItem(ListItem<Pet> item) {
                Pet pet = item.getModelObject();
                item.add(new BookmarkablePageLink<Void>("open", PetPage.class, new PageParameters().set("id", pet.getId()))
                    .add(new Label("name", pet.getName())));
                item.add(new AjaxLink<Void>("remove") {
                    @Override
                    public void onClick(AjaxRequestTarget target) {
                        service().remove(pet);
                        target.add(list);
                    }

                    @Override
                    public boolean isVisible() {
                        return !pet.isIll();
                    }
                });
            }
        });
        add(list);
        add(new AjaxCheckBox("all", new PropertyModel<>(this, "all")) {
            @Override
            protected void onUpdate(AjaxRequestTarget target) {
                target.add(list);
            }
        });
        // Not the name of a pet.
        add(new Label("name", "Pets"));
    }
}
