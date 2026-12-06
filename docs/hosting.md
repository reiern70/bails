# Hosting Bails on several servers

What a Bails application keeps between requests, where, so that several servers behind one load balancer share it;
and how servers of two versions share it while a deploy replaces them one by one (#233).

## What the servers share

- **The pages' states**, in the application's [`StateStore`](../crates/bails/src/state/mod.rs): in a SQL database
  ([`bails-sqlx`](../crates/bails-sqlx/src/lib.rs)) or in Redis ([`bails-redis`](../crates/bails-redis/src/lib.rs)),
  with a `CachedStore` in front if wanted; or in the page itself, with `SealedStore`, which needs no storage on the
  server at all. The default, `MemoryStore`, suits one server.
- **The sessions**, in the application's `SessionStore`: `DatabaseStore::sessions`, `RedisStore::sessions`, or
  `SealedSessionStore`, in a cookie. The default, `MemorySessionStore`, suits one server.
- **The spent renders** (#176), which make an event count once: the SQL, Redis and memory stores spend them
  themselves. A store that does not, as `SealedStore`, leaves them in each server's memory, which is right only while
  each page's requests reach the same server, unless the servers share a `SpentSet` (#198), given with
  `AppBuilder::spent_set`: `RedisStore::spent_set` or `DatabaseStore::spent_set`, in the table `bails_spent`. It gets a
  mark for each render spent and a sealed note of the version its first event made, derived and sealed with the
  application's secret: no session, no page, no state.
- **The pushes** (#13), through the application's `PushBus`: `RedisPushBus` carries them between the servers. The
  default, `MemoryPushBus`, suits one server.
- **The application's secret** (`AppBuilder::secret`), the same on every server, and the ones it used before
  (`AppBuilder::previous_secrets`) while a new one rolls out. It signs the session id's cookie, the request token and
  the pages' keys; a server with another secret takes none of them.
- **The clocks**: the timeouts and the expiry of the states are the servers' clocks, so they are kept in step, as
  with NTP.

## Rolling deploys

While a deploy replaces the servers, a page rendered by a server of the new version sends its next request to one of
the old version, and the other way round, and both read and write the same stores.

A session's record and each version of a page's state start with the number of their format, one byte, which a
release changes only when it changes what it stores: `bails::session::SESSION_FORMAT` and
`bails::state::PAGE_STATE_FORMAT` are the newest each release writes. A server reads every format up to its own:

- A **record of an older format** is read, what came after its format with its default, and written again in the
  format the server writes, at once.
- A **record of a newer format**, which a server of a newer version wrote, is left alone: not read, not written, not
  taken, not renewed. It expires on its own, at the time the newer server gave it, unless a newer server writes it
  again first; the states of its pages stay too. The request gets a new session under a new id, and the server logs
  a warning, the first time.
- A **version of a page's state of a newer format** has expired for the server, and the page starts again. Versions
  are never written over, so the newer servers lose nothing.

The stores keep the bytes as Bails gives them, so this holds alike in memory, in SQL, in Redis and in a sealed
cookie, where the format's byte is within what is signed or encrypted. The spent renders have no encoded bytes: SQL
keeps them in columns and Redis in sorted sets, and a change to them would be one of the tables or the keys, which the
changelog says, with what to run. A note in a `SpentSet` starts with the number of its format, which a server that
cannot open it ignores: a double submit on it then waits, and goes to the page as it was.

An older server never misreads what a newer one wrote, nor writes over it; but a user whose requests reach both kinds
loses the session on the older ones, which give a new one. When a release changes a format, deploy it in two steps,
and nobody does:

1. Deploy the new version with the formats of the version before pinned:

   ```rust
   let app = App::builder()
       .session_format(1)
       .page_state_format(1)
       // …
       .build();
   ```

   The new servers read every format they know, and write those the old ones read. What came in the newer format is
   not written: a session keeps it no longer.
2. Once every server runs the new version, remove the pins and deploy again.

The session format 3 (#270) keeps where an intercept found the browser going: a server that knows format 2 alone does
not read such a record, so keep `session_format(2)` until every server runs the version that reads 3. Until then,
an intercept still sends the browser to its page, but where it was going is not remembered.

Sticky sessions, which keep each user on the same server for the deploy, are the other way. A release that changes no
format needs neither: the changelog says which formats each release writes.

The application's own types, its session data and its pages' states, are encoded with `postcard`, which has no
formats: once one changes, a field added or a type changed, what the other version wrote no longer reads, so the
session's data starts from its default and the page expires. Change them in two releases as well, one that reads both
and one that writes the new, or keep them as they are while servers of two versions share the stores.

The tokens Bails gives the pages, such as the download tickets, are read across versions too; giving them formats of
their own is [#281](https://github.com/reiern70/bails/issues/281).
