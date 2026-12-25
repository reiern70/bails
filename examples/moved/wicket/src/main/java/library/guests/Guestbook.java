package library.guests;

import java.util.ArrayList;
import java.util.List;

/** The entries, the newest first. */
public class Guestbook {
    private final List<Entry> entries = new ArrayList<>();

    public synchronized List<Entry> entries() {
        return List.copyOf(entries);
    }

    public synchronized void add(Entry entry) {
        entries.add(0, entry);
    }
}
