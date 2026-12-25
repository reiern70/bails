package library.members;

import java.util.ArrayList;
import java.util.List;

/** The members, as they joined. */
public class Members {
    private final List<Member> members = new ArrayList<>();

    public synchronized List<Member> all() {
        return List.copyOf(members);
    }

    public synchronized void add(Member member) {
        members.add(member);
    }
}
