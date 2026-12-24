# Hosting Bails on several servers

What a Bails application keeps between requests, where, so that several servers behind one load balancer share it;
how servers of two versions share it while a deploy replaces them one by one (#233); and what compressing the answers
gives away, and what it does not (#210). [Deploying a first application](deploying.md) is about one server, and comes
before this page.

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
  with NTP. So is the age of a page's renders (#218): a render's id carries when its server made it, and a store
  that forgot a page's older renders refuses those made no later than the newest it forgot; a server whose clock
  lags by more than the span of a page's last 64 renders has its renders of that page refused, and the page reloads,
  never runs an event twice.

## Encrypting what goes to the stores

The sessions and the pages' states hold the users' data, and the connections to the stores are **not encrypted by
default** (#1671). When a store is on another machine:

- **PostgreSQL, MySQL and MariaDB**: turn on the feature `tls` of `bails-sqlx`, and require TLS in the URL. Without a
  mode, the connection goes on in the clear, without an error, when the server offers no TLS.

  ```text
  postgres://user:password@db.example.com/shop?sslmode=verify-full
  mysql://user:password@db.example.com/shop?ssl-mode=VERIFY_IDENTITY
  ```

  `sslmode=require` encrypts too, but does not check which server answers. The store warns in the log when no mode was
  chosen; `sslmode=disable` or `ssl-mode=DISABLED` accepts a connection in the clear, on a network you trust.
- **Redis**: turn on the feature `tls` of `bails-redis`, and write the URL with `rediss://`:
  `rediss://user:password@redis.example.com:6380`. It checks the server's certificate and never falls back. A `redis://`
  URL is never encrypted.

[`bails-sqlx`](../crates/bails-sqlx/src/lib.rs) and [`bails-redis`](../crates/bails-redis/src/lib.rs) say how to trust
an authority of your own.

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

The tokens Bails gives the browser, such as the download tickets, the grants of the file fields and the sealed states,
start with a format of their own too (#281): a server refuses one of a format it does not know, and never misreads it.

The release that masks the request token and keys the links for each answer (#210) changed both: a server of either
version refuses the other's, `403`. A page another version rendered gets that answer to its next event, which the
client shows as an error, and a reload gives it the tokens of the server that answers. Deploy that release with sticky
sessions, or at an hour when few pages are open.

The other sites the browser may be sent to, `AppBuilder::redirect_origins`, are each server's own (#374), and every
server checks every push that the bus brings it against them, whichever server sent it. While a deploy adds an origin,
a push that sends the browser there is dropped by the servers that do not list it yet, with an error in their log, and
the pages connected to them stay where they are; a redirect answered by such a server is refused, as an error. Deploy
the origin before the code that sends the browser there, or with sticky sessions.

## Compressing the answers

A proxy in front of the application compresses its answers, as the examples' site's Caddy does
(`encode zstd gzip`, [`deploy/bails.caddy`](../deploy/bails.caddy)), or a layer of the application's own, as
`tower_http`'s `CompressionLayer` with [`bails-axum`](../crates/bails-axum/src/lib.rs). An HTTPS answer that is
compressed, holds a secret that stays the same from one answer to the next, and reflects what an attacker chose, such
as a search field's text or a form refused with its values, gives the secret away to whoever can make the victim's
browser ask for many such pages and see how long the answers are: BREACH, and its relatives such as HEIST.

Bails writes no such secret of its own (#210). What a page holds of its session and of its page instance:

- **Drawn anew for each answer**, so no two answers hold the same bytes for them:
  - The request token, in the `bails-token` meta element and in the forms' hidden fields. It is the session's, an
    HMAC of its id, but each answer writes it masked with a random pad of its own: the pad, then the HMAC XOR the
    pad. The server unmasks it before it compares it, in constant time; the client sends it as the page holds it,
    and never needs it unmasked.
  - The links' keys (#131), which each answer makes with a random nonce of its own, which the key carries.
  - The render's id in the state token of the events (#176), when it was made and 20 random bits (#218), drawn again
    when another render the server made in the same millisecond has them (#388), the download tickets (#179) and the
    nonce of the Content Security Policy (#183).
  - The pad and the nonce come from the operating system's generator. An answer for which it gives none fails, with
    `500`; it never goes out without them.
- **Bound to the page instance**, which each fresh visit makes anew, with a random id. They stay the same only over
  the answers of one instance: those of its events, which another site cannot send (the request token, the links'
  keys and the check of `Origin` stop them), and those of its URL with its state token, `?s=`, which only whoever
  holds the token can ask for. None of them lets a request go on its own:
  - The push tokens, `data-bails-push` (#13), which subscribe the page to its topics through its connection. That
    connection checks the session's cookie and the request's `Origin`, and another site cannot read what it brings.
    The client connects again when they change, so they stay the same over a page's answers.
  - The push mark, `bails-push-mark` (#139): where the pushes stood, from which the page's own connection catches up.
    It moves with the pushes.
  - The page's public id, `bails-page` (#180), with which the tabs tell their pages apart. They compare it over a
    page's answers, so it stays the same too; it lets nothing go.
  - The grants of the file fields (#177), in their inputs' names. They bound what a post brings to the field, and
    the post needs the request token besides.
  - The version's state token, without the render's id, in the resources' URLs and in `s`. A link's event needs a
    render's id with it, which each answer draws anew, and an event the request token.
- **No secret**: the paths of the socket (`bails-socket`) and of the base (`bails-base`), and the debug bar's sizes
  in development.

What remains is the application's own: a value it writes into a page that stays the same over the answers and is
worth something to an attacker, next to what the page reflects. Such as:

- the session's key (`PageContext::session_key`, #66) or a page's key (`EventContext::page_key`, #13), which Bails
  never writes into a page;
- a token or a key of another service;
- a user's own data, as an address or an account number.

Antilia-widgets' upload grants hold their expiry, to the second, and need the request token besides.

So:

- Compressing the assets under `/_bails/`, the client and the widgets' scripts and styles, is always safe.
- Compressing the pages and the Ajax answers is safe for what Bails writes. A page that writes a secret of the
  application's next to what it reflects is not: keep the secret out of the page, mask it for each answer as Bails
  masks its request token, or leave that page uncompressed.
