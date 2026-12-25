package library.books;

import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/** The books, and how many readers recommend each. */
public class Books {
    private final List<Book> books = List.of(
        new Book(1, "Don Quixote", "Miguel de Cervantes", 1605),
        new Book(2, "Robinson Crusoe", "Daniel Defoe", 1719),
        new Book(3, "Gulliver's Travels", "Jonathan Swift", 1726),
        new Book(4, "Pride and Prejudice", "Jane Austen", 1813),
        new Book(5, "Frankenstein", "Mary Shelley", 1818),
        new Book(6, "The Three Musketeers", "Alexandre Dumas", 1844),
        new Book(7, "Jane Eyre", "Charlotte Brontë", 1847),
        new Book(8, "Moby-Dick", "Herman Melville", 1851),
        new Book(9, "Madame Bovary", "Gustave Flaubert", 1856),
        new Book(10, "Les Misérables", "Victor Hugo", 1862),
        new Book(11, "War and Peace", "Leo Tolstoy", 1869),
        new Book(12, "Middlemarch", "George Eliot", 1871),
        new Book(13, "La Regenta", "Leopoldo Alas", 1884),
        new Book(14, "Dracula", "Bram Stoker", 1897));
    private final Map<Long, Integer> recommended = new ConcurrentHashMap<>();

    public List<Book> all() {
        return books;
    }

    public int count() {
        return books.size();
    }

    /** The book, or null. */
    public Book find(long id) {
        return books.stream().filter(book -> book.id() == id).findFirst().orElse(null);
    }

    public int recommendations(long id) {
        return recommended.getOrDefault(id, 0);
    }

    public void recommend(long id) {
        recommended.merge(id, 1, Integer::sum);
    }
}
