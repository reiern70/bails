package library;

import org.apache.wicket.markup.html.form.Form;
import org.apache.wicket.markup.html.form.PasswordTextField;
import org.apache.wicket.markup.html.form.RequiredTextField;
import org.apache.wicket.model.CompoundPropertyModel;

/** Where the librarian signs in. */
public class SignInPage extends BasePage {
    private String username;
    private String password;

    public SignInPage() {
        Form<SignInPage> form = new Form<>("form", new CompoundPropertyModel<>(this)) {
            @Override
            protected void onSubmit() {
                if (session().signIn(username, password)) {
                    continueToOriginalDestination();
                    setResponsePage(getApplication().getHomePage());
                } else {
                    error(getString("refused"));
                }
            }
        };
        form.add(new RequiredTextField<String>("username"));
        form.add(new PasswordTextField("password"));
        add(form);
    }
}
