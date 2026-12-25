package library.members;

import org.apache.wicket.authroles.authorization.strategies.role.annotations.AuthorizeInstantiation;
import org.apache.wicket.markup.html.basic.Label;
import org.apache.wicket.markup.html.list.ListItem;
import org.apache.wicket.markup.html.list.ListView;
import org.apache.wicket.model.LoadableDetachableModel;

import library.BasePage;
import library.LibraryApplication;
import library.LibrarySession;

/** Who joined, for the librarian alone. */
@AuthorizeInstantiation(LibrarySession.LIBRARIAN)
public class MembersPage extends BasePage {
    public MembersPage() {
        add(new ListView<Member>("rows", LoadableDetachableModel.of(() -> LibraryApplication.get().members().all())) {
            @Override
            protected void populateItem(ListItem<Member> item) {
                Member member = item.getModelObject();
                item.add(new Label("name", member.getName()));
                item.add(new Label("email", member.getEmail()));
                item.add(new Label("branch", getString("Branch." + member.getBranch().name())));
            }
        });
    }
}
