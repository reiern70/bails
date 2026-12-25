package library;

import org.apache.wicket.Page;
import org.apache.wicket.authroles.authentication.AbstractAuthenticatedWebSession;
import org.apache.wicket.authroles.authentication.AuthenticatedWebApplication;
import org.apache.wicket.markup.html.WebPage;

import library.books.BookPage;
import library.books.Books;
import library.books.BooksPage;
import library.guests.Guestbook;
import library.guests.GuestbookPage;
import library.members.JoinPage;
import library.members.Members;
import library.members.MembersPage;

/** The library of a small town. Everything it knows is in memory. */
public class LibraryApplication extends AuthenticatedWebApplication {
    private final Books books = new Books();
    private final Guestbook guestbook = new Guestbook();
    private final Members members = new Members();

    public static LibraryApplication get() {
        return (LibraryApplication) AuthenticatedWebApplication.get();
    }

    @Override
    public Class<? extends Page> getHomePage() {
        return HomePage.class;
    }

    @Override
    protected Class<? extends WebPage> getSignInPageClass() {
        return SignInPage.class;
    }

    @Override
    protected Class<? extends AbstractAuthenticatedWebSession> getWebSessionClass() {
        return LibrarySession.class;
    }

    @Override
    protected void init() {
        super.init();
        getMarkupSettings().setStripWicketTags(true);
        mountPage("/books", BooksPage.class);
        mountPage("/books/${id}", BookPage.class);
        mountPage("/guestbook", GuestbookPage.class);
        mountPage("/join", JoinPage.class);
        mountPage("/members", MembersPage.class);
        mountPage("/signin", SignInPage.class);
    }

    public Books books() {
        return books;
    }

    public Guestbook guestbook() {
        return guestbook;
    }

    public Members members() {
        return members;
    }
}
