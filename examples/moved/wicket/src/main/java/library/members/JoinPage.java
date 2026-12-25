package library.members;

import java.util.Arrays;

import org.apache.wicket.extensions.markup.html.form.datetime.LocalDateTextField;
import org.apache.wicket.markup.html.form.Button;
import org.apache.wicket.markup.html.form.CheckBox;
import org.apache.wicket.markup.html.form.DropDownChoice;
import org.apache.wicket.markup.html.form.EmailTextField;
import org.apache.wicket.markup.html.form.EnumChoiceRenderer;
import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.NumberTextField;
import org.apache.wicket.markup.html.form.RadioChoice;
import org.apache.wicket.markup.html.form.RequiredTextField;
import org.apache.wicket.markup.html.form.TextArea;
import org.apache.wicket.model.CompoundPropertyModel;
import org.apache.wicket.model.Model;
import org.apache.wicket.validation.validator.StringValidator;

import library.BasePage;
import library.HomePage;
import library.LibraryApplication;

/** The form to become a member, with a field of each kind. */
public class JoinPage extends BasePage {
    public JoinPage() {
        Form<Member> form = new Form<>("form", new CompoundPropertyModel<>(new Member()));
        form.add(new RequiredTextField<String>("name").add(StringValidator.maximumLength(60)));
        form.add(new EmailTextField("email").setRequired(true));
        form.add(new NumberTextField<Integer>("age").setMinimum(6).setMaximum(120).setRequired(true));
        form.add(new LocalDateTextField("start", "yyyy-MM-dd") {
            @Override
            protected String[] getInputTypes() {
                return new String[] {"date"};
            }
        }.setRequired(true));
        form.add(new DropDownChoice<>("branch", Arrays.asList(Branch.values()), new EnumChoiceRenderer<>(this))
            .setRequired(true));
        form.add(new RadioChoice<>("card", Arrays.asList(Card.values()), new EnumChoiceRenderer<>(this)));
        form.add(new CheckBox("newsletter"));
        form.add(new TextArea<String>("about").add(StringValidator.maximumLength(300)));
        form.add(new Button("join") {
            @Override
            public void onSubmit() {
                Member member = form.getModelObject();
                LibraryApplication.get().members().add(member);
                getSession().success(getString("joined", Model.of(member)));
                setResponsePage(HomePage.class);
            }
        });
        add(form);
    }
}
