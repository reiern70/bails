# The examples online

Bails' examples run on the Amazon Lightsail instance of Advanced Widgets' demo site, beside it and at no extra cost
(#175): the index at `https://bails.<domain>`, each example at a host of its own, `https://crud.bails.<domain>` and the
others. The site's Caddy serves them over HTTPS and passes their requests to one container of Bails, `deploy/site`,
through an internal Docker network. Advanced Widgets' `deploy/` (its issue #208) has Caddy import a folder of site
files and join that network; this folder deploys the rest.

A host per example rather than a path: a Bails application writes its URLs from the root of its host, so two cannot
share one until #199. The album and the claims keep the files visitors send on a volume, each visitor's apart (#200,
[Files](#files)).

| File | What it does |
|---|---|
| `site/` | The binary, `bails-site`: the examples, each at its host, and their index; see its documentation, `cargo doc -p bails-site --open` |
| `Dockerfile` | The binary built statically (musl) on Rust 1.88 and Alpine, on an empty image (`scratch`): 15 MB, nothing else in it but the empty folder `/data` of the files |
| `Dockerfile.dockerignore` | Only the workspace's crates, examples, the site and the docs go to the build, never `.env` or a target |
| `compose.yaml` | The project `bails` in `/opt/bails`: one container, read-only, without capabilities, 128 MB and no swap, on the network `caddy-sites` alone, named `bails-examples` there, publishing no port; the volume `files` at `/data` for the album's and the claims' files |
| `bails.caddy` | The site blocks Caddy imports: the hosts, Advanced Widgets' security headers (`import common`), bodies up to 1 MB, 34 MiB for the album and the claims, compression, no access log |
| `.env.example` | The site's settings, none a secret, all optional but its domain, `BAILS_SITE_DOMAIN`; copied to `.env` (mode 600) on the server, never committed |
| `deploy.sh` | Builds the image here, sends it and this folder to the instance, and runs `start.sh` there: `deploy/deploy.sh ubuntu@<ip>` |
| `start.sh` | On the instance: starts the new image, keeping the one before, and gives Caddy its site file once Caddy validated it |

The image is built on the developer's machine, for `linux/amd64`, and sent with `docker save` and `docker load`: the
instance, with its 2 GB, never compiles, and pulls nothing for Bails. The builder image is pinned by its digest, the
tag kept to be read; to move it, look its digest up and replace it:

```sh
docker buildx imagetools inspect rust:1.88-alpine | grep -m1 Digest
```

## The owner's steps

Deploying is the owner's: nothing here was created or deployed. On the instance of Advanced Widgets' site:

1. **Advanced Widgets with #208.** Deploy Advanced Widgets' site from its `master` at or after `1b60eed`, whose
   Caddyfile imports `/etc/caddy/sites/*.caddy` and whose start.sh makes the network `caddy-sites`. `start.sh` here
   stops, changing nothing, while the Caddyfile on the instance lacks the import.
2. **The platform and the memory**, read only:

   ```sh
   ssh ubuntu@<static-ip> 'uname -m; free -m; docker stats --no-stream'
   ```

   `uname -m` must say `x86_64` (deploy.sh checks it too). See [Memory](#memory) for what to look for.
3. **DNS.** In Lightsail, *Domains & DNS*, the domain's zone: an **A record `bails`** and an **A record `*.bails`**,
   both to the instance's static IP. Nothing else changes: the firewalls already let in 80 and 443, and no other
   port is opened.
4. **Deploy**, from the root of this repository, with Docker (and its `buildx`), `ssh` and `rsync` here:

   ```sh
   deploy/deploy.sh ubuntu@<static-ip>
   ```

   The first time it makes `/opt/bails` (with `sudo`) and `.env` from `.env.example`, and stops: fill in
   `BAILS_SITE_DOMAIN` in `/opt/bails/.env` with the index's host, `bails.<domain>` as in `bails.caddy`, and run it
   again. `start.sh` refuses to start while it is empty. An `.env` made before #222 lacks the line: add it.
5. Open `https://bails.<domain>`: Caddy gets a certificate for each of the thirteen hosts from Let's Encrypt within a
   minute of their first request, by itself.

Each later deployment is step 4 again. Logs, which hold only the site's warnings and errors, never a request:
`ssh ubuntu@<ip> 'cd /opt/bails && docker compose logs -f site'`.

**The previews.** The index shows a picture of each example in a light and a dark theme, `site/previews/*.webp`. After
a change to how an example looks, take them again from the site running here, with Playwright, and commit them:

```sh
BAILS_ADDR=127.0.0.1:3123 BAILS_SITE_DOMAIN=localhost:3123 cargo run -p bails-site &
node deploy/site/scripts/previews.mjs http://localhost:3123
```

**Going back.** `start.sh` keeps the image that ran before as `bails-site:previous`:

```sh
ssh ubuntu@<static-ip> 'cd /opt/bails && docker tag bails-site:previous bails-site:latest && docker compose up -d'
```

**Taking it offline.** The examples' container stops, and Caddy forgets their hosts:

```sh
ssh ubuntu@<static-ip> 'cd /opt/bails && docker compose down && rm /opt/antilia-widgets/sites/bails.caddy \
  && cd /opt/antilia-widgets && docker compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile --adapter caddyfile'
```

## Caddy's site file

`start.sh` copies `bails.caddy` into `/opt/antilia-widgets/sites/` only once the new container runs, and only when it
changed. It keeps the file that was there as `bails.caddy.previous`, out of the glob `*.caddy`, copies the new one,
and has Caddy validate the whole configuration with it, in a container of its own (`docker compose run caddy caddy
validate`). When Caddy refuses it, the previous file goes back, or none when there was none, Caddy is not reloaded, and
`start.sh` fails: a bad site file never reaches Advanced Widgets' Caddy, nor breaks its next deployment, whose start.sh
validates the configuration too. Only after a valid check does Caddy reload (`caddy reload`, without a restart: the
demo's websockets stay open).

The block lists every host, as Caddy gets one certificate per host by the HTTP challenge, without access to the DNS:
a wildcard certificate would need the DNS challenge. Let's Encrypt allows 50 certificates a week per domain; these are
fourteen, renewed by Caddy every 60 days or so.

## Security

**Headers.** Every answer carries Advanced Widgets' headers, from its snippet `common`: HSTS for a year with
`includeSubDomains`, `nosniff`, `Referrer-Policy: strict-origin-when-cross-origin`, `X-Frame-Options: SAMEORIGIN`, its
`Permissions-Policy`, and no `Server` or `Via`. Bails adds its own (#188) to the examples' answers: the same
`nosniff`, `Referrer-Policy` and `X-Frame-Options`, and `Cross-Origin-Opener-Policy: same-origin`. The index sends a
Content-Security-Policy of its own, `default-src 'none'` with its style sheet, script and images, `form-action 'self'`,
`frame-ancestors 'none'` and `base-uri 'none'`.

**The client's address.** Caddy sets `X-Forwarded-For` to the address it saw, ignoring what a client sends, as it
trusts no proxy before it; the site takes the last entry. The other headers of the kind (`Forwarded`,
`X-Forwarded-Port`, `X-Forwarded-Server`, `X-Proxied-Https`, `Proxy-Auth-Cert`, `Proxy-Ssl-Id`) are dropped, as for
Advanced Widgets' Jetty.

**The container.** It runs the binary alone, on an empty image, as the user 65534, on a read-only file system with a
tmpfs of 1 MB at `/tmp` and the volume `files` at `/data`, the only place it writes ([Files](#files)), without any
capability of Linux, unable to gain privileges, with at most 256 processes, and a
small init (`init: true`) that passes on `docker stop`'s signal. It publishes no port, and its only network,
`caddy-sites`, is internal: Caddy alone reaches it, and it reaches nothing outside, the internet included. Its log is
rotated, 3 files of 10 MB.

**No secret.** The pages' states and the sessions are in memory and gone at every start, and each example makes its
secret anew at every start, so the site has no key to keep, and `.env` holds only the site's domain and optional
numbers.

## Robots, visitors and what is kept

Everything below is in memory only, bounded, and gone when the container restarts; the album's and the claims' files
are on disk, see [Files](#files).

- **Requests.** Each address gets 600 requests at once and 10 more a second, then `429 Too Many Requests` with
  `Retry-After`. An IPv6 address counts by its `/64`. 10 000 addresses are remembered at most, each forgotten after 30
  minutes without a request.
- **Visitors.** The guestbook, the CRUD example and the tasks keep what visitors write, so each visitor gets a copy
  of its own: a guestbook of at most 50 entries, a database of the shop's products in SQLite, in memory, which cannot
  grow past 512 KB, and a list of at most 50 tasks of 100 characters at most. A visitor is a random number, 32
  hexadecimal digits from the operating system's CSPRNG, in the cookie `bails-visitor`: host-only, `HttpOnly`,
  `Secure`, `SameSite=Lax`, and gone when the browser closes. Each of the three examples keeps 48 visitors' copies, the
  one idle longest going first, and one idle for 30 minutes; a visitor whose copy went starts again from a fresh one.
  An address starts 20 new visitors in 10 minutes at most, then `429`. One client that keeps making new visitors, up
  to that, can so push other visitors' copies out early: a demonstration's data, which they then find fresh.
- **Pushes** (#200). What a visitor does to the tasks is pushed to that visitor's other pages open on them, the tabs
  of the same browser, and to no other visitor's: each visitor's list has a topic of its own, `tasks.` and 32
  hexadecimal digits from the CSPRNG, not the visitor's number, and the server signs a page's subscription only to the
  topic of the list its own request brought. A page keeps a connection open for them, server-sent events: 4 at once a
  session, the oldest ending past them, and 256 in all, a new one past them answered `503` and tried again later. The
  last 256 pushes are kept, for a page that connects again, each some hundred bytes.
- **The theme and the look** a visitor chose in the bar on top of the examples or on the index, in the cookie
  `bails-look` (#222): `<theme>.<look>`, each from a fixed list, anything else read as the default; on the domain of
  `BAILS_SITE_DOMAIN`, never one a request names, so that it holds on the index and every example; `HttpOnly`,
  `Secure`, `SameSite=Lax`, for 180 days. Only a choice writes it.
- **The language** a visitor chose in the bar or on the index, in the cookie `bails-lang` (#224): one of `en`, `es`,
  `fr` and `de` exactly, anything else read as no choice, so the browser's `Accept-Language` chooses; with the same
  domain and rules as `bails-look`. Only a choice writes it.
- **Choices from another site are refused.** The index's `POST /choose` answers `403` unless the browser's
  `Sec-Fetch-Site` is `same-origin` or `same-site`, or its `Origin` is the index's or one of its examples', at
  `BAILS_SITE_DOMAIN`; a request with neither header, as from an older browser, is taken.
- **Pages and sessions.** Each example keeps 256 page instances (10 a session, 5 versions each) and 1000 sessions;
  the ones used least recently go first, and a page whose state went shows Bails' "page expired" page.
- **Robots** are asked to stay out of the examples (`robots.txt`: `Disallow: /`), whose pages make sessions; the index
  allows them.
- **No access log**, neither Caddy's nor the site's: nothing records who visited. The site writes only Bails'
  warnings and errors, which hold no URL, session or address.

`.env` changes the numbers: `BAILS_SITE_BURST`, `BAILS_SITE_PER_SECOND`, `BAILS_SITE_NEW_VISITORS`,
`BAILS_SITE_VISITORS`, `BAILS_SITE_FILE_VISITORS`, `BAILS_SITE_PAGES` and `BAILS_SITE_SESSIONS` (see `.env.example`).

## Files

The album and the claims keep the files visitors send (#200), on the instance's disk rather than in the container's
memory: in the volume `files`, at `/data` in the container (`BAILS_SITE_FILES`), owned by the user 65534, its folders
readable by it alone.

```text
/data/album/incoming/          the album's files on their way, every visitor's: its uploads' pieces, and the files
                               of a form sent whole, until they are saved or expire
/data/album/spool/             any other file a form of the album brings, while its request lasts
/data/album/visitors/<key>/    a visitor's photos and notes
/data/claims/spool/            the files of a claim, while its request lasts
/data/claims/visitors/<key>/   a visitor's claims' files
```

- **Each visitor apart.** A visitor of the album or of the claims gets a folder of its own, named by 32 hexadecimal
  digits from the CSPRNG, not the visitor's number, which each of its requests brings: its handler moves the files
  there, and nowhere else. The site names every folder and file itself; nothing a request brings names a path.
- **Nothing is served.** No route reads a file back: the pages list what was kept, by the names the visitor gave, from
  their own state. A request for a kept file by its name or its path, by its visitor or another, finds nothing: `404`,
  or `405` for a `GET` at the album's uploads, which answer tus alone and tell there is no such upload.
- **Bounds.** A visitor's folder of the album holds 40 MiB at most, of the claims 30 MiB, a file past it not kept and
  its page saying so. Each of the two examples keeps 8 visitors' folders (`BAILS_SITE_FILE_VISITORS`), the one idle
  longest going first, and one idle for 30 minutes. A folder goes when its visitor goes and the last of its requests
  running ended, so that no handler moves a file into a folder going away; up to 4 more folders, of visitors gone
  whose requests still run, may be there, and past those a new visitor's folder keeps nothing. The album's files on
  their way take 96 MiB at most together, a new piece past it answered `507`, and an upload stopped expires 15 minutes
  after its last piece; a session has 5 unfinished at most. A form with files sent whole brings 33 MiB of them at most
  to the album, 26 MiB and 6 files to the claims; each example takes 4 such forms at once, the next answered `503`
  with `Retry-After`, and Caddy refuses a body over 34 MiB at their hosts. Their files wait in the spool, while their
  requests last, within the room Bails gives them (`AppBuilder::upload_room`, #307): two forms' files at once, 66 MiB
  for the album and 52 MiB for the claims, and one form's for each visitor's session, 33 MiB and 26 MiB; a file past
  it is refused, its page saying the server has no room for it now.
- **The most on disk**, at the default numbers: the album's folders 12 × 40 MiB = 480 MiB, its files on their way 96
  MiB, its spool 66 MiB; the claims' folders 12 × 30 MiB = 360 MiB, their spool 52 MiB: 1054 MiB, some 1.03 GiB, in
  all. With `BAILS_SITE_FILE_VISITORS` at `n`, the folders take (n + 4) × 70 MiB.
- **Cleaned.** At every start the site empties `album` and `claims` under `/data`, and nothing else: what they held
  belonged to visitors and sessions that were in memory. It deletes only under those two, in the folder of the files
  as its real path read at start, and follows no symbolic link: a link there is deleted, not what it leads to, and a
  `BAILS_SITE_FILES` that is one is refused, the site not starting; so does a file there its user cannot delete, as
  one written by root. A body broken off in the middle of a file leaves nothing: the form is refused, and its files are
  deleted.
- **Churn.** One client that keeps making new visitors, up to its address's 20 in 10 minutes, can push other visitors'
  folders out early, their files then gone: acceptable for a demonstration, which keeps nothing anyone needs.

## Memory

The instance has 2 GB and a swap file of 1 GB (Advanced Widgets' `setup-server.sh`). Advanced Widgets' compose limits
Jetty to 1400 MB (a heap of 1 GB and what the JVM needs besides) and Caddy to 128 MB: 1528 MB. Of the some 1950 MB the
kernel leaves, Ubuntu, Docker, containerd and SSH take some 250 to 350 MB, so with Jetty and Caddy at their limits some
100 to 170 MB remain, and Bails' limit is 128 MB. It fits because Jetty rarely sits at its limit; at worst the
instance leans on its swap for a while.

Bails' container itself takes little: 3 MB idle, and at most 23 MB on the stand-in below, under 2000 requests a second
for 30 seconds from robots without cookies, each making a session, a page's state and, for the guestbook and the CRUD
example, a visitor. Its bounds hold it far below 128 MB: page states are some kilobytes each, the visitors' databases
512 KB at most each, their lists of tasks some 25 KB at most each, and the tasks' 256 connections and 256 pushes kept
some kilobytes each. The album's and the claims' files go to disk ([Files](#files)): a file of a form sent whole once
it passes 64 KiB, and each piece of an upload, 256 KiB at most, as it comes. Past 128 MB, the kernel would end it and
Docker start it again; it uses no swap.

Before the first deployment, look at what the instance has (step 2): `free -m` should show some 300 MB `available`
or more, and `docker stats` Jetty's real use. If it is tighter, lower Jetty's heap (`-Xmx768m` in Advanced Widgets'
`JAVA_OPTIONS`, with its `mem_limit` lowered to match), or move to the 4 GB instance: the owner's call, as the second
costs money.

## Tested on a stand-in

Before it was merged, the whole deployment ran on a stand-in of the instance, never the real one: a container
`docker:dind` with SSH, limited to 1900 MB, where Advanced Widgets' own `start.sh` started its `deploy/` of `1b60eed`
(Jetty with a WAR of one page, and Caddy), with `DOMAIN=antiliacode.localhost`, for which Caddy makes its own
certificates. Then `deploy/deploy.sh root@127.0.0.1`, with an `ssh` first on the `PATH` that added the stand-in's port and a
throwaway key, put the examples there, and:

- Advanced Widgets' site answered as before, the same page, `www.` redirected, and its start.sh ran again with Bails'
  site file in the folder;
- the index and the nine examples answered at their hosts over HTTP/2, with the headers above;
- the container published no port, its network was internal, read-only, without capabilities, 128 MB without swap;
- an address got 601 requests, then `429` with `Retry-After`, and a forged `X-Forwarded-For` did not help;
- a visitor's edit of a product, by Ajax in Chromium, was not seen by a second visitor;
- a site file Caddy refused, with a previous one or without, left the previous one, or none, and Caddy as it was;
- a second deployment kept the image before as `bails-site:previous`, and going back to it worked;
- 60 000 requests (with the limits raised) all answered `200`, the memory staying at 23 MB at most.

The album and the claims (#200) ran the same way before they were merged, on Docker on the developer's machine and
never a server: the image of their branch with `compose.yaml`, behind `caddy:2` with `bails.caddy` and Advanced
Widgets' snippet `common` stood in for, on a network of their own, and:

- the volume `files` was made with the owner and mode of the image's `/data`, 65534 and 700, on the read-only file
  system, and the site made its folders in it;
- a photo of 1 MiB sent whole through Caddy was kept in a visitor's folder of the album, and of the claims; at their
  hosts Caddy refused a body of 35 MiB, `413`, and let one of 32 MiB through to the site, while it refused one of
  2 MiB at the others;
- the tasks' server-sent events came through Caddy uncompressed, and their page compressed;
- a restart, `SIGTERM` handled in 0.4 s, and a start emptied `album` and `claims`, deleting a link in them and not what
  it led to, and kept the files beside them; a file there that root wrote stopped the site from starting, saying so;
- the memory stayed at 12 MB.
