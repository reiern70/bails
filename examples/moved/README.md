# Moved

The application of a small town's library, moved from Wicket to Bails with
[`cargo bails-convert`](../../crates/bails-convert/) and
[Converting a Wicket application, step by step](../../docs/converting-an-application.md): the books in a table that sorts
and turns its pages, a guestbook, a form to become a member with a field of each kind, a panel on two pages, and a page
for the librarian alone. In English and Spanish, with its data in memory.

| Folder | What it has |
|---|---|
| [`wicket/`](wicket/) | The Wicket application, a Maven project, with its tests |
| [`converted/`](converted/) | What the converters wrote and was then changed by hand, as they wrote it, and `notes.txt`, what they said |
| `src/`, `texts/` | The Bails application: what the converters wrote, finished |
| `tests/` | `library.rs`, the tests of the Wicket application written with `bails-test`, and `converted.rs`, below |

To see what was done by hand:

```sh
diff -ru examples/moved/converted/src examples/moved/src
```

To run it, from the workspace's root, and open <http://127.0.0.1:3000/>:

```sh
cargo run --example moved
```

The librarian signs in as `librarian` with the password `quiet please`.

The converters run again in `tests/converted.rs`, which fails when they no longer write what this example started from.
After a change of theirs, or of the Wicket application, this writes `converted/` anew:

```sh
BAILS_MOVED=write cargo test -p moved --test converted
```
