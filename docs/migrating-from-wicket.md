# Moving a Wicket application to Bails

A Wicket application can move to Bails one page at a time. Both applications run side by side behind a reverse proxy,
which sends the pages already moved to Bails and everything else to Wicket. The users see one site, and signed in once
they are signed in on both.

[Bails for Wicket developers](for-wicket-developers.md) maps each Wicket idea to Bails, and [Converting a Wicket
application, step by step](converting-an-application.md) converts a small one whole, from its templates to its tests:
start there to see what the work is like. This page is about moving a large one while it runs. A command converts
the [templates](#templates) and the [texts](#texts), and [writes a skeleton of each
page](converting-an-application.md#5-write-the-skeletons-of-the-pages), whose logic is left to you; the tables below say
how to do it by hand.

1. [Choose the order](#the-order)
2. [Put both applications behind one proxy](#side-by-side)
3. [Share the sign-in](#one-sign-in)
4. For each page, convert [its template](#templates), [its texts](#texts) and [its class](#a-page), then
   [send its path to Bails](#moving-a-page)

The Rust of this page is one program, which CI compiles and runs as doc tests (`examples/guide`).

## The order

What the two applications share is the URL, the database and the sign-in. They do not share the session, nor a page's
state. So start with the pages that need the least of those:

- **First, a page reached by its URL alone**, mounted with `mountPage`, whose constructor reads only its
  `PageParameters`: a detail page, a search, a report. A page that is not mounted needs a mounted path in Wicket first.
- **Then whole flows.** Pages that hand objects to each other with `setResponsePage(new EditPage(customer))`, or keep
  them in the session, move together. A wizard moves in one step.
- **What every page has**, the menu and the footer, exists twice while both run. Keep it to links, and let both use the
  same style sheet.
- **Last, the sign-in page**, and with it the session.

## Side by side

The proxy chooses by path. This is the configuration of [Caddy](https://caddyserver.com), with Bails at port 3000 and
the servlet container at port 8080:

```caddyfile
shop.example {
	@bails path /customers/* /_bails/*
	handle @bails {
		reverse_proxy 127.0.0.1:3000
	}
	handle {
		reverse_proxy 127.0.0.1:8080
	}
}
```

- `/_bails/*` always goes to Bails: its JavaScript client, its assets and its pushes are there.
- An event of a Bails page goes to the page's own path, so a page needs no other line.
- Both applications must see the host the browser asked for. Caddy passes it on; another proxy may have to be told, as
  nginx with `proxy_set_header Host $http_host;`.
- The proxy ends TLS, and says so in `X-Forwarded-Proto`. Bails believes only the proxies it is told of:
  `AppBuilder::https(Https::host("shop.example").behind_proxy([address]))`.
- The session cookies have different names, `JSESSIONID` and `__Host-bails-session`, so neither application touches the
  other's.

A link between the two is a plain URL. In a Bails template it is `<a href="/orders">`. In Wicket the
`BookmarkablePageLink` to a page that moved becomes an `ExternalLink` to its path, and `setResponsePage` a
`RedirectToUrlException`.

## One sign-in

While the sign-in page is Wicket's, Wicket tells Bails who the user is with a signed cookie, which holds the user's
name, when it expires, and an HMAC of both with a key the two applications share. Whoever has the cookie is the user
until it expires, as with a session cookie, so it is `HttpOnly`, `Secure` and short-lived. The key is 32 random bytes
of its own, not `AppBuilder::secret`, and comes from the configuration of both.

In Wicket, a listener renews the cookie at each request of a signed-in user. `ShopSession` stands for the
application's session, with its `isSignedIn()` and the name of its user:

```java
public class SharedSignIn implements IRequestCycleListener {
    private static final String COOKIE = "__Host-shop-user";
    private static final String ATTRIBUTES = "; Path=/; Secure; HttpOnly; SameSite=Lax";
    private static final long SECONDS = 30 * 60;

    private final byte[] key;

    public SharedSignIn(byte[] key) {
        this.key = key;
    }

    @Override
    public void onBeginRequest(RequestCycle cycle) {
        if (Session.exists() && ShopSession.get().isSignedIn()) {
            write(ShopSession.get().getUser(), (WebResponse) cycle.getResponse());
        }
    }

    /** Also for the sign-in page, when it sends the browser straight to a page of Bails. */
    public void write(String user, WebResponse response) {
        long expires = Instant.now().getEpochSecond() + SECONDS;
        String signed = encode(user.getBytes(StandardCharsets.UTF_8)) + "." + expires;
        response.addHeader("Set-Cookie", COOKIE + "=" + signed + "." + encode(mac(signed)) + ATTRIBUTES);
    }

    /** At sign-out: Bails' session ends with Wicket's, so the next user of the browser finds none of its pages. */
    public static void remove(WebResponse response) {
        for (String name : List.of(COOKIE, "__Host-bails-session")) {
            response.addHeader("Set-Cookie", name + "=; Max-Age=0" + ATTRIBUTES);
        }
    }

    private byte[] mac(String signed) {
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(key, "HmacSHA256"));
            return mac.doFinal(signed.getBytes(StandardCharsets.US_ASCII));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    private static String encode(byte[] bytes) {
        return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes);
    }
}
```

The application adds it in `init()`, `getRequestCycleListeners().add(new SharedSignIn(key))`, and its sign-out calls
`SharedSignIn.remove`. A user who works on Bails' pages alone sends Wicket no request, so neither the cookie nor
Wicket's session is renewed: give both a time that suits.

In Bails, these are the imports of the whole page:

```rust
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use bails::access::{Access, AccessContext, AccessRule};
use bails::lifecycle::{FailureInfo, Mapped, RequestInfo, RequestListener};
use bails::{
    App, Component, ComponentExt, Container, Error, ErrorKind, Label, Link, ListView, Page, PageContext, Result,
    template,
};
use bails_axum::RouterExt;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
```

A layer of Axum around the application reads the cookie, and puts the user into the request:

```rust
/// The user signed in at the Wicket application.
#[derive(Clone, Debug, PartialEq)]
struct WicketUser(String);

type Key = Arc<[u8; 32]>;

/// The user a cookie's `value` names, when `key` signed it and it has not expired at `now`, in seconds since 1970.
fn signed_in(key: &Key, value: &str, now: u64) -> Option<WicketUser> {
    let (signed, mac) = value.rsplit_once('.')?;
    let mut expected = Hmac::<Sha256>::new_from_slice(&key[..]).ok()?;
    expected.update(signed.as_bytes());
    expected.verify_slice(&BASE64.decode(mac).ok()?).ok()?;

    let (user, expires) = signed.split_once('.')?;
    if expires.parse::<u64>().ok()? <= now {
        return None;
    }
    String::from_utf8(BASE64.decode(user).ok()?).ok().map(WicketUser)
}

/// The value of the cookie `name`.
fn cookie<'h>(headers: &'h HeaderMap, name: &str) -> Option<&'h str> {
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|value| value.to_str().ok());
    cookies
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(named, value)| (named == name).then_some(value))
}

async fn read_user(State(key): State<Key>, mut request: Request, next: Next) -> Response {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(u64::MAX, |since| since.as_secs());
    let user = cookie(request.headers(), "__Host-shop-user").and_then(|value| signed_in(&key, value, now));
    if let Some(user) = user {
        request.extensions_mut().insert(user);
    }
    next.run(request).await
}
```

The application's access rule asks for that user, at each request and each event, and who is not signed in goes to
Wicket's sign-in page:

```rust
struct SignedIn;

impl AccessRule for SignedIn {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        match cx.extension::<WicketUser>() {
            Some(_) => Access::Allow,
            None => Access::Deny,
        }
    }

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        self.page(cx)
    }
}

struct ToWicketsSignIn;

impl RequestListener for ToWicketsSignIn {
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        let signed_in = request.extension::<WicketUser>().is_some();
        (failure.kind() == ErrorKind::Forbidden && !signed_in).then(|| Mapped::Redirect("/signin".to_owned()))
    }
}
```

`WicketUser` holds a name and no roles: Bails reads those from the database, as Wicket does. A handler and a page's
`init` find the user with `cx.extension::<WicketUser>()` too. Once the sign-in page moves, all of this goes, and
`AppBuilder::sign_in_page` and a `SignInPanel` take its place ([Authorization](for-wicket-developers.md#authorization-iauthorizationstrategy-wicket-auth-roles-and-the-sign-in-page)).

## Templates

A Wicket template is most of a Bails one, and `cargo bails-convert` writes the rest:

```sh
cargo install --locked bails-convert
cargo bails-convert templates src/main/java src/main/resources                  # says what it would do
cargo bails-convert templates src/main/java src/main/resources --out templates  # writes the new templates
```

It lists what is left to do by hand, with the file, the line and the column, as a link in a `<wicket:link>` or an
`onclick`. `CustomerPage.html` becomes `customer.html`, and the Java classes tell the layout a page extends. The
command's [README](../crates/bails-convert/README.md) says the rest. What it does, by hand:

| In the Wicket template | In the Bails template |
|---|---|
| `xmlns:wicket="…"` | Nothing |
| `wicket:id="firstName"` | `bails:id="firstName"`; the struct's field is `first_name` |
| `<wicket:panel>`, `<wicket:container>`, `<wicket:remove>` | `<bails:panel>`, `<bails:container>`, `<bails:remove>` |
| `<wicket:border>`, `<wicket:body/>` | `<bails:border>`, `<bails:body/>` |
| `<wicket:child/>` | `<bails:child/>` |
| `<wicket:extend>` | `<bails:extend layout="layout.html">`: the layout is named here, not by a superclass |
| `<wicket:head>` | `<bails:head>` |
| `<wicket:fragment wicket:id="edit">` | `<bails:fragment name="edit">` |
| `<wicket:enclosure child="phone">` | `<bails:enclosure child="phone">` |
| `<wicket:message key="form.title"/>` | `<bails:message key="form-title"/>` |
| `wicket:message="title:search.title"` | `bails:message-title="search-title"` |
| `wicket:for="name"` | `bails:for="name"` |
| `<wicket:link><a href="OrdersPage.html">` | `<a bails:page="orders">`, or a plain URL while the page is Wicket's |
| `<wicket:link><img src="logo.png">` | `<img bails:asset="logo.png">`, with the file next to the template |
| `<script>` with code, `onclick="…"` | A script file of its own: a Bails page runs [no inline script](for-wicket-developers.md#security-headers) |

## Texts

`cargo bails-convert` writes these too, given the same folders:

```sh
cargo bails-convert texts src/main/java src/main/resources              # says what it would do
cargo bails-convert texts src/main/java src/main/resources --out texts  # writes the new texts
```

It reads `.properties` as Java does, `.utf8.properties` and `.properties.xml`, and lists what is left to do by hand,
with the file, the line and the column, as a `ChoiceFormat` or markup in a text. What it does, by hand:

`CustomerPage.properties` and `CustomerPage_es.properties` become `texts/en/customer.ftl` and
`texts/es/customer.ftl`, named after the template `customer.html`; the texts of the application class become
`texts/en.ftl` and `texts/es.ftl`. Bails finds a template's texts by its file's name alone, so two templates of one name
in two folders, `orders/home.html` and `returns/home.html`, need another name for one of them.

| In `.properties` | In Fluent |
|---|---|
| `form.title=…` | `form-title = …`: a key has letters, digits, `-` and `_` |
| `form.name.Required=…` | `form-name-required = …`: the messages of validators have [the names of Bails](#the-messages-of-validators) |
| `Hello, ${name}` | `Hello, { $name }` |
| `${address.city}` | `{ $address-city }`: the code gives the text an argument of that name |
| `{0} of {1}` | `{ $shown } of { $total }`: every argument has a name |
| `''` in a text with `{0}` | `'` |
| `\u00f1` | `ñ`: the files are UTF-8 |
| `\n` | A new line, indented |
| A line that ends in `\` | One text with the next line, as Java reads it |
| `{` as a character | `{"{"}` |
| `ChoiceFormat` | A [selector](for-wicket-developers.md#texts-properties-and-fluent) |

A text never holds markup in Bails: `<b>` in one shows as it is written. A test that calls `Texts::check` finds the keys
one language has and another lacks.

### The messages of validators

What Wicket looks up by itself has another key in Bails, after the component's path or alone, and other names for its
arguments: `${minimum}` and `${maximum}` are `$min` and `$max`. The converter writes them in the texts, and in the keys
the templates name:

| In Wicket | In Bails |
|---|---|
| `Required` | `required` |
| `IConverter.Integer`, `.Long`; `.Double`, `.BigDecimal`; `.Date`, `.LocalDate` | `not-an-integer`; `not-a-number`; `not-a-date` |
| `StringValidator.minimum`, `.maximum`, `.range` | `too-short`, `too-long`, `length-out-of-range` |
| `RangeValidator.minimum`, `.maximum`, `.range`, and `DateValidator`'s | `too-small`, `too-large`, `out-of-range` |
| `PatternValidator` | `no-match` |
| `EmailAddressValidator`, `UrlValidator`, `CreditCardValidator` | `not-an-email`, `not-a-url`, `not-a-card-number` |
| `EqualInputValidator`, `EqualPasswordInputValidator` | `not-equal`, with `$other`, the first field's label |
| `null`, `nullValid` | `empty-choice` |
| `uploadTooLarge`, `uploadSingleFileTooLarge`, `uploadTooManyFiles` | `form-files-too-large`, `file-too-large`, `form-too-many-files` |
| `NavigatorLabel`, `datatable.no-records-found`, `PagingNavigator.next` | `table-rows`, `table-no-records`, `table-next` |

`IConverter` alone, `StringValidator.exact` and the classes of a style sheet, as `Folder.CSS.open`, have no such key: the
converter leaves them and says so.

## A page

The page of a customer in Wicket, mounted at `/customers/${id}`:

```java
public class CustomerPage extends WebPage {
    public CustomerPage(PageParameters parameters) {
        IModel<Customer> customer = new CustomerModel(parameters.get("id").toLong());
        setDefaultModel(customer);
        add(new Label("name", customer.map(Customer::getName)));
        add(new ListView<String>("phones", customer.map(Customer::getPhones)) {
            @Override
            protected void populateItem(ListItem<String> item) {
                item.add(new Label("number", item.getModel()));
            }
        });
        add(new Link<Void>("block") {
            @Override
            public void onClick() {
                customers.block(customer.getObject().getId());
            }
        });
        add(new BookmarkablePageLink<>("orders", OrdersPage.class));
    }
}
```

Its template, converted:

```html
<!-- src/customer.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Customer</title>
</head>
<body>
<h1 bails:id="name">Ana</h1>
<ul>
<li bails:id="phones"><span bails:id="number">6000-0000</span></li>
</ul>
<p><a href="#" bails:id="block">Block</a> <a bails:id="orders" href="/orders">Orders</a></p>
</body>
</html>
```

Write the class in this order, and it compiles at each step but the last with a `todo!()` for what is not there yet:

1. The `PageParameters` it reads are the type `Params`.
2. What its fields and models hold is the type `State`: the values, not the services nor the entities' proxies.
3. Its constructor is split in two. What reads parameters and data goes to `init`; what adds components goes to `build`.
4. Each `add(…)` fills the field of the struct that `#[template]` writes, and each overridden method becomes a
   [closure or a call](reusing-components.md).

```rust
#[template("customer.html")]
struct CustomerView;

#[derive(Serialize, Deserialize)]
struct CustomerId {
    id: u64,
}

#[derive(Serialize, Deserialize)]
struct Customer {
    id: u64,
    name: String,
    phones: Vec<String>,
    blocked: bool,
}

/// Stands for the query of the database that both applications use.
async fn find_customer(id: u64) -> Option<Customer> {
    (id == 7).then(|| Customer {
        id,
        name: "Ana".to_owned(),
        phones: vec!["6000-0001".to_owned(), "6000-0002".to_owned()],
        blocked: false,
    })
}

struct CustomerPage;

impl Page for CustomerPage {
    type Params = CustomerId;
    type State = Customer;

    async fn init(params: CustomerId, _cx: &PageContext<'_>) -> Result<Customer> {
        let customer = find_customer(params.id).await;
        customer.ok_or_else(|| Error::new(ErrorKind::NotFound, "no such customer"))
    }

    fn build(_customer: &Customer) -> Box<dyn Component<Customer>> {
        Box::new(CustomerView {
            name: Label::new(|customer: &Customer| customer.name.clone()),
            phones: ListView::new(
                |customer: &Customer| customer.phones.clone(),
                |phone: String| customer_view::Phones {
                    number: Label::new(move |_: &Customer| phone.clone()),
                },
            ),
            // `Link::new_async` awaits, for the query that blocks the customer in the database.
            block: Link::new(|customer: &mut Customer, _| customer.blocked = true)
                .visible_when(|customer: &Customer| !customer.blocked),
            // Still a page of Wicket's.
            orders: Container::empty(),
        })
    }
}
```

This state holds the customer as `init` read it. A page that must show the rows as they are at each request, as a
`LoadableDetachableModel` does, is a
[`DataPage`](for-wicket-developers.md#loadabledetachablemodel-data-for-each-request).

The page's `WicketTester` test becomes one with `bails-test`'s `Tester`
([`WicketTester`](for-wicket-developers.md#wickettester)), and is what shows that the page still does what it did.

## Moving a page

The application mounts the page at the path it had in Wicket, so bookmarks and links stay right:

```rust
fn shop(key: Key) -> Router {
    let app = App::builder()
        .mount::<CustomerPage>("/customers/{id}")
        .access_rule(SignedIn)
        .request_listener(ToWicketsSignIn)
        .build();
    Router::new().bails(app).layer(middleware::from_fn_with_state(key, read_user))
}
```

Deploy it, then add the path to the proxy's `@bails` line and reload the proxy. Leave the page in Wicket for a while:
taking the path out of the line again brings it back. When the page has proven itself, delete its Wicket class, and go
on with the next. When the last one has moved, the proxy's second `handle` goes, and Wicket with it.

A test sends a request with the cookie as Wicket writes it, and one without:

```rust
use axum::http::{Request as HttpRequest, StatusCode};
use tower::ServiceExt;

/// The cookie `SharedSignIn` writes for `ana` with a key of 32 times 7, valid until 2100.
const COOKIE: &str = "__Host-shop-user=YW5h.4102444800.8ZWovjSC2Do6eJ29ylSoLByPKDuYlEbJNPgyMjqv-_8";

async fn visit(cookie: &str) -> Response {
    let request = HttpRequest::get("/customers/7").header("cookie", cookie).body(axum::body::Body::empty()).unwrap();
    shop(Arc::new([7; 32])).oneshot(request).await.unwrap()
}

#[tokio::test]
async fn wickets_user_sees_the_page() {
    assert_eq!(visit(COOKIE).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn without_the_cookie_the_browser_goes_to_wickets_sign_in() {
    for cookie in ["", &COOKIE.replace("YW5h", "Ym9i")] {
        let answer = visit(cookie).await;
        assert_eq!(answer.status(), StatusCode::SEE_OTHER);
        assert_eq!(answer.headers()["location"], "/signin");
    }
}
```
