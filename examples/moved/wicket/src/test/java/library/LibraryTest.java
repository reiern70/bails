package library;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.time.LocalDate;
import java.util.List;
import java.util.Locale;

import org.apache.wicket.Component;
import org.apache.wicket.MarkupContainer;
import org.apache.wicket.Page;
import org.apache.wicket.request.mapper.parameter.PageParameters;
import org.apache.wicket.serialize.java.JavaSerializer;
import org.apache.wicket.util.tester.FormTester;
import org.apache.wicket.util.tester.WicketTester;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

import library.books.BookPage;
import library.books.BooksPage;
import library.guests.Entry;
import library.guests.GuestbookPage;
import library.members.Branch;
import library.members.Card;
import library.members.JoinPage;
import library.members.Member;
import library.members.MembersPage;

/** What the library does. The tests of the Bails application, in `examples/moved/tests`, say the same, by the same names. */
class LibraryTest {
    private static final String FIRST_TITLE = "table:body:rows:1:cells:1:cell:link:title";

    private LibraryApplication library;
    private WicketTester tester;

    @BeforeEach
    void open() {
        library = new LibraryApplication();
        tester = new WicketTester(library);
        tester.getSession().setLocale(Locale.ENGLISH);
    }

    @AfterEach
    void close() {
        tester.destroy();
    }

    /** Wicket keeps a page serialized, so none may hold a service. */
    @Test
    void thePagesAreKept() {
        for (Class<? extends Page> page : List.of(HomePage.class, BooksPage.class, GuestbookPage.class,
            JoinPage.class, SignInPage.class)) {
            byte[] kept = new JavaSerializer("library").serialize(tester.startPage(page));
            assertNotNull(kept, page.getName());
        }
    }

    @Test
    void theHomePageGreets() {
        tester.startPage(HomePage.class);
        tester.assertRenderedPage(HomePage.class);
        tester.assertLabel("greeting", "Welcome! We have 14 books to lend.");
        tester.assertLabel("month:title", "Jane Eyre");
        tester.assertContains("<h1>Welcome to the library</h1>");
        tester.assertContains("Open from Monday to Friday, 9 to 17.");
    }

    @Test
    void thePagesAreInTheLanguageChosen() {
        tester.startPage(HomePage.class);
        tester.clickLink("spanish");
        tester.assertLabel("greeting", "¡Bienvenidos! Tenemos 14 libros para prestar.");
        tester.startPage(BooksPage.class);
        tester.assertContains("Los libros");
        tester.clickLink("english");
        tester.assertContains("The books");
    }

    @Test
    void theMenuLeadsToThePages() {
        tester.startPage(HomePage.class);
        tester.clickLink("books");
        tester.assertRenderedPage(BooksPage.class);
        tester.clickLink("guestbook");
        tester.assertRenderedPage(GuestbookPage.class);
        tester.clickLink("join");
        tester.assertRenderedPage(JoinPage.class);
        tester.clickLink("home");
        tester.assertRenderedPage(HomePage.class);
    }

    @Test
    void aBookIsRecommendedOnBothPages() {
        tester.startPage(HomePage.class);
        tester.assertLabel("month:count", "0");
        tester.clickLink("month:recommend");
        tester.assertComponentOnAjaxResponse("month:count");
        tester.assertLabel("month:count", "1");

        tester.startPage(BookPage.class, new PageParameters().set("id", 7));
        tester.assertLabel("book:title", "Jane Eyre");
        tester.assertLabel("book:author", "Charlotte Brontë");
        tester.assertLabel("book:year", "1847");
        tester.assertLabel("book:count", "1");
        tester.clickLink("book:recommend");
        tester.assertLabel("book:count", "2");
    }

    @Test
    void aBookHasItsAddress() {
        tester.executeUrl("./books/4");
        tester.assertRenderedPage(BookPage.class);
        tester.assertLabel("book:title", "Pride and Prejudice");
        tester.executeUrl("./books/99");
        assertEquals(404, tester.getLastResponse().getStatus());
    }

    @Test
    void theBooksAreSortedAndTurned() {
        tester.startPage(BooksPage.class);
        tester.assertLabel(FIRST_TITLE, "Don Quixote");
        tester.assertContains("Showing 1 to 10 of 14");
        tester.clickLink("table:topToolbars:toolbars:1:span:navigator:next");
        tester.assertComponentOnAjaxResponse("table");
        tester.assertContains("Showing 11 to 14 of 14");
        tester.assertContains("The Three Musketeers");
        tester.assertContainsNot("Don Quixote");

        sortByYear();
        tester.assertComponentOnAjaxResponse("table");
        tester.assertContains("Showing 1 to 10 of 14");
        sortByYear();
        tester.assertContains("Dracula");
        tester.assertContainsNot("Don Quixote");
    }

    /** Clicks the header of the last column. Each render gives the headers new ids. */
    private void sortByYear() {
        MarkupContainer headers =
            (MarkupContainer) tester.getComponentFromLastRenderedPage("table:topToolbars:toolbars:2:headers");
        List<Component> cells = headers.stream().toList();
        tester.clickLink(cells.get(cells.size() - 1).getPageRelativePath() + ":header:orderByLink");
    }

    @Test
    void aRowOfTheTableLeadsToItsBook() {
        tester.startPage(BooksPage.class);
        tester.clickLink("table:body:rows:1:cells:1:cell:link");
        tester.assertRenderedPage(BookPage.class);
        tester.assertLabel("book:title", "Don Quixote");
        tester.clickLink("all");
        tester.assertRenderedPage(BooksPage.class);
    }

    @Test
    void theGuestbookIsSigned() {
        tester.startPage(GuestbookPage.class);
        tester.assertLabel("book:empty", "Nobody wrote yet.");
        FormTester form = tester.newFormTester("form");
        form.setValue("name", "Ana");
        form.setValue("message", "I found <b>it</b>.");
        tester.executeAjaxEvent("form:sign", "click");

        tester.assertComponentOnAjaxResponse("book");
        tester.assertComponentOnAjaxResponse("feedback");
        tester.assertFeedback("feedback", "Thank you for writing, Ana!");
        tester.assertInvisible("book:empty");
        tester.assertLabel("book:entries:0:name", "Ana");
        tester.assertContains("I found &lt;b&gt;it&lt;/b&gt;.");
        assertEquals(LocalDate.now(), library.guestbook().entries().get(0).getDay());
        tester.assertModelValue("form:name", null);
    }

    @Test
    void theNewestEntryIsFirst() {
        for (String name : List.of("Ana", "Luis")) {
            Entry entry = new Entry();
            entry.setName(name);
            entry.setMessage("Hello");
            entry.setDay(LocalDate.of(2026, 12, 24));
            library.guestbook().add(entry);
        }
        tester.startPage(GuestbookPage.class);
        tester.assertLabel("book:entries:0:name", "Luis");
        tester.assertLabel("book:entries:0:day", "12/24/26");
        tester.assertLabel("book:entries:1:name", "Ana");
    }

    @Test
    void theGuestbookRefusesWhatIsMissingOrTooLong() {
        tester.startPage(GuestbookPage.class);
        FormTester form = tester.newFormTester("form");
        form.setValue("name", "A".repeat(41));
        tester.executeAjaxEvent("form:sign", "click");
        tester.assertComponentOnAjaxResponse("feedback");
        tester.assertErrorMessages("Your name takes at most 40 characters.", "Please write a message.");
        assertTrue(library.guestbook().entries().isEmpty());
    }

    @Test
    void aMemberJoins() {
        tester.startPage(JoinPage.class);
        FormTester form = tester.newFormTester("form");
        form.setValue("name", "Ana");
        form.setValue("email", "ana@example.com");
        form.setValue("age", "34");
        form.setValue("start", "2027-01-02");
        form.select("branch", 1);
        form.select("card", 1);
        form.setValue("newsletter", true);
        form.setValue("about", "Poems");
        form.submit("join");

        tester.assertRenderedPage(HomePage.class);
        tester.assertFeedback("feedback", "Welcome, Ana! Fetch your card at the desk.");
        Member member = library.members().all().get(0);
        assertEquals("ana@example.com", member.getEmail());
        assertEquals(34, member.getAge());
        assertEquals(LocalDate.of(2027, 1, 2), member.getStart());
        assertEquals(Branch.HARBOUR, member.getBranch());
        assertEquals(Card.LARGE, member.getCard());
        assertTrue(member.isNewsletter());
        assertEquals("Poems", member.getAbout());
    }

    @Test
    void theFormSaysWhatIsMissing() {
        tester.startPage(JoinPage.class);
        tester.assertContains("Three books at a time");
        tester.assertContains("The harbour");
        tester.newFormTester("form").submit("join");
        tester.assertRenderedPage(JoinPage.class);
        tester.assertErrorMessages("Please fill in Your name.", "Please fill in Your e-mail address.",
            "Please fill in Your age.", "Please fill in Member from.", "Please fill in Your branch.");
        assertTrue(library.members().all().isEmpty());
    }

    @Test
    void theFormSaysWhatIsWrong() {
        tester.startPage(JoinPage.class);
        FormTester form = tester.newFormTester("form");
        form.setValue("name", "Ana");
        form.setValue("email", "ana");
        form.setValue("age", "5");
        form.setValue("start", "tomorrow");
        form.select("branch", 0);
        form.submit("join");
        tester.assertErrorMessages("ana is not an e-mail address.", "Your age must be between 6 and 120.",
            "Member from must be a date.");
        assertTrue(library.members().all().isEmpty());
    }

    @Test
    void theMembersAreForTheLibrarianAlone() {
        tester.startPage(HomePage.class);
        tester.assertInvisible("members");
        tester.assertInvisible("signOut");
        tester.startPage(MembersPage.class);
        tester.assertRenderedPage(SignInPage.class);

        FormTester form = tester.newFormTester("form");
        form.setValue("username", "librarian");
        form.setValue("password", "guess");
        form.submit();
        tester.assertRenderedPage(SignInPage.class);
        tester.assertErrorMessages("There is no such user, or the password is another.");
        tester.startPage(MembersPage.class);
        tester.assertRenderedPage(SignInPage.class);
    }

    @Test
    void theLibrarianSeesTheMembers() {
        aMemberJoins();
        tester.startPage(MembersPage.class);
        FormTester form = tester.newFormTester("form");
        form.setValue("username", "librarian");
        form.setValue("password", "quiet please");
        form.submit();

        // Where they were going.
        tester.assertRenderedPage(MembersPage.class);
        tester.assertLabel("rows:0:name", "Ana");
        tester.assertLabel("rows:0:email", "ana@example.com");
        tester.assertLabel("rows:0:branch", "The harbour");
        tester.assertVisible("members");
        tester.assertInvisible("signIn");

        tester.clickLink("signOut");
        tester.assertRenderedPage(HomePage.class);
        assertFalse(((LibrarySession) tester.getSession()).isSignedIn());
        tester.startPage(MembersPage.class);
        tester.assertRenderedPage(SignInPage.class);
    }
}
