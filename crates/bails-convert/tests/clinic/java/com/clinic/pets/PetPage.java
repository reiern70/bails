package com.clinic.pets;

import com.clinic.BasePage;
import org.apache.wicket.markup.html.form.*;
import org.apache.wicket.markup.html.panel.FeedbackPanel;
import org.apache.wicket.model.CompoundPropertyModel;
import org.apache.wicket.request.mapper.parameter.PageParameters;

public class PetPage extends BasePage {
    private final PetForm form;

    public PetPage(PageParameters parameters) {
        Pet pet = service().find(parameters.get("id").toLong());
        add(new FeedbackPanel("messages"));
        add(form = new PetForm("form", pet));
    }

    private static class PetForm extends Form<Pet> {
        PetForm(String id, Pet pet) {
            super(id, new CompoundPropertyModel<>(pet));
            add(new RequiredTextField<String>("name").add(StringValidator.maximumLength(40)));
            add(new NumberTextField<Integer>("legs"));
            TextField<Double> weight = new TextField<>("weight");
            weight.setRequired(true);
            weight.setLabel(Model.of("The weight"));
            add(weight);
            add(new TextArea<String>("type"));
            add(new DropDownChoice<Kind>("kind", kinds()));
            add(new TextField<>("chip"));
            add(new AddressPanel("home"), new AddressPanel("holidays"));
            add(new SubmitLink("again").setEnabled(false));
            add(createSave());
            add(new Button("cancel") {
                @Override
                public void onSubmit() {
                    setResponsePage(PetsPage.class);
                }
            }.setDefaultFormProcessing(false));
        }

        private Button createSave() {
            return new Button("save") {
                @Override
                public void onError() {
                    warn("Not yet");
                }
            };
        }

        @Override
        protected void onSubmit() {
            service().save(getModelObject());
        }
    }
}
