package library;

import java.util.Locale;

import org.apache.wicket.markup.head.CssHeaderItem;
import org.apache.wicket.markup.head.IHeaderResponse;
import org.apache.wicket.markup.html.WebPage;
import org.apache.wicket.markup.html.link.BookmarkablePageLink;
import org.apache.wicket.markup.html.link.Link;
import org.apache.wicket.markup.html.panel.FeedbackPanel;
import org.apache.wicket.request.mapper.parameter.PageParameters;
import org.apache.wicket.request.resource.CssResourceReference;

import library.books.BooksPage;
import library.guests.GuestbookPage;
import library.members.JoinPage;
import library.members.MembersPage;

/** What every page has: the menu, the languages and the messages. */
public abstract class BasePage extends WebPage {
    protected final FeedbackPanel feedback = new FeedbackPanel("feedback");

    protected BasePage() {
        this(null);
    }

    protected BasePage(PageParameters parameters) {
        super(parameters);
        add(new BookmarkablePageLink<>("home", HomePage.class));
        add(new BookmarkablePageLink<>("books", BooksPage.class));
        add(new BookmarkablePageLink<>("guestbook", GuestbookPage.class));
        add(new BookmarkablePageLink<>("join", JoinPage.class));
        add(new BookmarkablePageLink<>("members", MembersPage.class) {
            @Override
            protected void onConfigure() {
                super.onConfigure();
                setVisible(session().getRoles().hasRole(LibrarySession.LIBRARIAN));
            }
        });
        add(new BookmarkablePageLink<>("signIn", SignInPage.class) {
            @Override
            public boolean isVisible() {
                return !session().isSignedIn();
            }
        });
        add(new Link<Void>("signOut") {
            @Override
            public void onClick() {
                session().invalidate();
                setResponsePage(HomePage.class);
            }

            @Override
            public boolean isVisible() {
                return session().isSignedIn();
            }
        });
        add(new Link<Void>("english") {
            @Override
            public void onClick() {
                getSession().setLocale(Locale.ENGLISH);
            }
        });
        add(new Link<Void>("spanish") {
            @Override
            public void onClick() {
                getSession().setLocale(Locale.forLanguageTag("es"));
            }
        });
        add(feedback.setOutputMarkupId(true));
    }

    protected LibrarySession session() {
        return (LibrarySession) getSession();
    }

    @Override
    public void renderHead(IHeaderResponse response) {
        super.renderHead(response);
        response.render(CssHeaderItem.forReference(new CssResourceReference(BasePage.class, "library.css")));
    }
}
