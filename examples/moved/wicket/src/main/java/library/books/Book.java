package library.books;

import java.io.Serializable;

/** A book the library lends. */
public record Book(long id, String title, String author, int year) implements Serializable {
}
