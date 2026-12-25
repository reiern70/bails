package library.guests;

import java.io.Serializable;
import java.time.LocalDate;

/** What a visitor wrote. */
public class Entry implements Serializable {
    private String name;
    private String message;
    private LocalDate day;

    public String getName() {
        return name;
    }

    public void setName(String name) {
        this.name = name;
    }

    public String getMessage() {
        return message;
    }

    public void setMessage(String message) {
        this.message = message;
    }

    public LocalDate getDay() {
        return day;
    }

    public void setDay(LocalDate day) {
        this.day = day;
    }
}
