package library.members;

import java.io.Serializable;
import java.time.LocalDate;

/** Who joined the library. */
public class Member implements Serializable {
    private String name;
    private String email;
    private Integer age;
    private LocalDate start;
    private boolean newsletter;
    private Branch branch;
    private Card card = Card.SMALL;
    private String about;

    public String getName() {
        return name;
    }

    public String getEmail() {
        return email;
    }

    public Integer getAge() {
        return age;
    }

    public LocalDate getStart() {
        return start;
    }

    public boolean isNewsletter() {
        return newsletter;
    }

    public Branch getBranch() {
        return branch;
    }

    public Card getCard() {
        return card;
    }

    public String getAbout() {
        return about;
    }
}
