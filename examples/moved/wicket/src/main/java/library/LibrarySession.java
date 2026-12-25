package library;

import org.apache.wicket.authroles.authentication.AuthenticatedWebSession;
import org.apache.wicket.authroles.authorization.strategies.role.Roles;
import org.apache.wicket.request.Request;

/** Knows whether the librarian signed in. */
public class LibrarySession extends AuthenticatedWebSession {
    public static final String LIBRARIAN = "LIBRARIAN";

    public LibrarySession(Request request) {
        super(request);
    }

    /** A real library would ask its database; this one has one user, whose password the README tells. */
    @Override
    protected boolean authenticate(String username, String password) {
        return "librarian".equals(username) && "quiet please".equals(password);
    }

    @Override
    public Roles getRoles() {
        return isSignedIn() ? new Roles(LIBRARIAN) : new Roles();
    }
}
