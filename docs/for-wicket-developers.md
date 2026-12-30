# Bails for Wicket developers

You know [Apache Wicket](https://wicket.apache.org): pages and panels as classes, plain HTML templates with
`wicket:id`s, models, forms that convert and validate, Ajax that re-renders components, and `WicketTester`. Bails is
built on the same ideas, in Rust. This guide takes each Wicket idea in turn and shows where it is in Bails, with a
short Wicket snippet next to the Bails code that does the same.

The Wicket snippets are sketches, written as a Wicket 10 or 11 application would write them. The Bails snippets are taken
from the [examples](../examples/) and from the crates' documentation tests, which CI builds and tests; each one
links to its source, where the whole of it is. `// …` marks what was left out.

Bails is early: its version 0.2.0 is on crates.io, and its interfaces still change. Where something Wicket has is still
missing, the guide says so and links its issue. [Who Bails is for](audience.md) and [the comparison](comparison.md)
say where it stands; [Benchmarks](benchmarks.md) measures one page written in both. [Moving a Wicket application to
Bails](migrating-from-wicket.md) is about the move itself, one page at a time, and [Converting a Wicket application, step
by step](converting-an-application.md) does it with a small one.

Bails is the core, as Wicket is. The components of Advanced Widgets, its `ui-components` for Wicket, are a layer on
top of it: Antilia Widgets for Rust, the crate `antilia-widgets` (#225), which this guide names where one of them is
the counterpart of a Wicket component. The core knows nothing of them.

## At a glance

| Wicket | Bails |
|---|---|
| `WebApplication.init()`, `mountPage`, `mountResource` | `App::builder().mount::<P>(…)`, `.mount_resource::<R>(…)`, served by Axum |
| The servlet context's path and the filter's `filterMappingUrlPattern`, `getContextPath()`, `getFilterPath()` | `AppBuilder::base_path("/shop")`, from the configuration; every URL Bails writes begins with it (#199) |
| `getHomePage()`, `setResponsePage(getHomePage())` | `AppBuilder::home::<P>()`, or the page mounted at `/`; `cx.redirect_home()` (#184) |
| A `getHomePage()` that depends on the user, an `IPageProvider` of one's own | `AppBuilder::mount_provider::<Home>("/")`, a `PageProvider` that chooses the page at each request (#1811) |
| `RuntimeConfigurationType.DEVELOPMENT` and its warning in the log | `Mode::Development`, which answers only the machines near it (#272) |
| Markup and `.properties` read again in development, `ResourceSettings.setResourcePollFrequency` | Templates and texts read again in `Mode::Development`, `AppBuilder::poll_interval` (#255) |
| `DebugSettings.setAjaxDebugModeEnabled`, the Ajax debug window; `DebugBar` of `wicket-devutils` | `AppBuilder::client_log`, the calls in the browser's console; `AppBuilder::debug_bar`; in `Mode::Development` only (#184) |
| `RequestLoggerSettings.setRequestLoggerEnabled`, `IRequestLogger`'s live sessions and requests | `AppBuilder::request_stats(RequestStats::new())`, read with `App::request_stats()` (#184) |
| `HttpsConfig`, `HttpsMapper`, `@RequireHttps` | `AppBuilder::https(Https::host("example.com"))`, `.require_https::<P>()`, `Https::everywhere()` (#184) |
| A request mapper of one's own after the mounted ones, for the paths nothing is mounted at | `AppBuilder::fallback(…)`, before the page not found (#184) |
| `ResourceSettings.setCachingStrategy`, `FilenameWithVersionResourceCachingStrategy` | The content's hash in each asset's URL; in development, the hash of its file as it is now (#255) |
| `setUseMinifiedResources`, `setJavaScriptCompressor`, `setCssCompressor` | `cart.min.js` next to `cart.js`, or `AppBuilder::minifier`, served in production (#323) |
| `WebPage` and `PageParameters` | `Page` with typed `Params` (a `serde` struct) and a `State` |
| `Panel` with `<wicket:panel>` | A `#[template]` struct of a file with `<bails:panel>` |
| `wicket:id` | `bails:id`, checked at compile time |
| `IModel`, `PropertyModel`, `CompoundPropertyModel`, `IModel.map` | Closures (`Fn(&S) -> T`) and lenses, `lens!(Order => customer.name)` |
| `LoadableDetachableModel` | `DataPage`: data loaded for each request, never stored |
| `WebSession` | `SessionData`, a `serde` struct of the application's |
| `getResponse().addCookie(…)`, `CookieUtils` | `cx.set_cookie(Cookie::new(…))`, `cx.cookie(name)`, safe by default (#239) |
| `RequestCycle.get()`, `Session.get()`, `Application.get()`, `getLocale()` | The contexts; from code without one, `bails::current::request()`, read only (#187) |
| The locale in the URL's first segment, as the `LocaleFirstMapper` of Wicket's examples | `AppBuilder::language_prefix(true)`: `/es/orders/7` for the texts' languages (#184) |
| `IRequestCycleListener`, `IExceptionMapper`, a request mapper that encodes a page's URL | `RequestListener`, `RequestListener::map_failure`, `UrlListener` (#181) |
| `RestartResponseAtInterceptPageException`, `continueToOriginalDestination()` | `request.intercept::<P>(&params)` in `map_failure`, `cx.intercept::<P>(params)`, `cx.continue_to_destination()` (#270) |
| `RestartResponseException(P.class, parameters)`, `setResponsePage` in a page's constructor or `onConfigure` | `cx.redirect::<P>(params)?` or `cx.redirect_home()?` in the page's `init`, or in its `load` when it is shown (#296) |
| `RedirectToUrlException(url)` in a page's constructor, `onConfigure` or an event's handler | `cx.redirect_to_site(url)?` in the page's `init` or `load`, or in the handler, to an origin of `AppBuilder::redirect_origins` alone: no open redirect (#372), as for every other redirect (#374) |
| `IAuthorizationStrategy`, `@AuthorizeInstantiation`, `@AuthorizeAction`, `getSignInPageClass()` | `DataPage::access`, `AppBuilder::access_rule`, `ComponentExt::needs`, `AppBuilder::sign_in_page` (#160) |
| `ISessionListener`, `IApplicationListener` | `SessionListener`, `ApplicationListener` and `App::stop` (#181) |
| `IComponentInstantiationListener` on pages, `onInitialize`, `onConfigure` for a page, an authorization check per page | `PageListener`: `making` and `handling` guard, the rest hear (#181) |
| `Form`, `FormComponent`, `IValidator`, `IFormValidator`, `FeedbackPanel` | `Form`, `TextField`…, `Validator`, `Form::validator`, `FeedbackPanel` |
| `RadioGroup` with `Radio`, `CheckGroup` with `Check` | `RadioGroup` with `Radio`, `CheckGroup` with `Check` |
| `FormComponentPanel` | `FieldPanel` |
| `Form#setDefaultButton` | `Form::default_button` |
| `IFeedbackMessageFilter`, `FencedFeedbackPanel` | `FeedbackPanel::at_least`, `only`, `matching` and `fenced` |
| `FileUploadField`, `MultiFileUploadField`, `UploadProgressBar` | `FileField`, `FilesField`, `UploadProgress` |
| `AjaxLink`, `AjaxFallbackLink`, `AjaxEventBehavior`, `AjaxRequestTarget.add` | `Link`, `ComponentExt::on`, `EventContext::add` with the component's `Handle` |
| `AjaxRequestTarget.IListener` | `AjaxRequestListener`, `AppBuilder::ajax_request_listener` |
| `send(sink, Broadcast, payload)`, `onEvent(IEvent)` | `cx.announce(payload)`, `cx.announce_to(Reach, payload)`, `ComponentExt::on_announce` |
| `onEvent` with the `AjaxRequestTarget` every Ajax request broadcasts | `AppBuilder::announce_ajax_answers(true)` and `.on_announce(\|_: &AjaxAnswer, _, cx\| cx.add_self())`: see [Events between components](#events-between-components-send-and-onevent) |
| `AjaxCallListener`, `Wicket.Event.subscribe` | `ComponentExt::ajax_call_listener` with `Bails.ajaxCallListener`, `Bails.Event.subscribe` |
| `AjaxFormComponentUpdatingBehavior` | `ComponentExt::on_update` |
| `OnChangeAjaxBehavior`, `AjaxFormValidatingBehavior` | `ComponentExt::on_change`, `Form::validating` |
| `AjaxClientInfoBehavior`, `WebClientInfo` | `ComponentExt::on_client_info`, `bails::client_info::ClientInfo` |
| `appendJavaScript`, `prependJavaScript` | `EventContext::call`, `EventContext::prepend_call`, of functions the page's scripts registered |
| `RadioChoice`, `CheckBoxMultipleChoice`, `AjaxFormChoiceComponentUpdatingBehavior` | `RadioChoice`, `CheckBoxMultipleChoice`, with `on_update` |
| `<wicket:extend>`, `<wicket:child>`, `<wicket:head>` | `<bails:extend>`, `<bails:child/>`, `<bails:head>` |
| `Fragment` and `<wicket:fragment>` | `<bails:fragment>`, whose struct `#[template]` writes |
| `<wicket:enclosure>` | `<bails:enclosure child="…">`, or `bails:enclosure="…"` on an element |
| `MarkupSettings.setCompressWhitespace`, `setStripWicketTags` | Both in every build: one space or newline for each run of white space, `whitespace = "keep"` and `bails:keep-whitespace` to keep it; the `bails:` markup never written in production (#184) |
| `MarkupSettings.setStripComments` | `#[template("…", comments = "strip")]`, or the `strip-comments` feature for every template; `bails:keep-comments` keeps an element's (#322) |
| `findParent(Class)`, `visitParents` to read a setting of a component around, as it renders or in its `onClick`; a model of it passed down through every constructor between | `Component::provide` gives it, pure, from the state alone and changing nothing; `RenderContext::given::<T>()` reads the nearest while rendering (#287), `EventContext::given::<T>()` and `ResourceContext::given::<T>()` in a handler, as the event came (#230) |
| `renderHead(IHeaderResponse)`, `PackageResourceReference` | `Component::head`, `Asset`, `asset!("panel.css")` next to the code (#255) |
| `getHeaderContributorListeners()`, `setHeaderResponseDecorator` | `AppBuilder::head`, `AppBuilder::head_decorator` |
| `getResourceBundles()`, `ResourceBundleReference` | `AppBuilder::bundle` with a `Bundle`, `AppBuilder::bundling` |
| `IResource`, `AbstractAjaxBehavior` callbacks | `Resource`, `ComponentExt::with_resource`, `with_resource_async` for one that waits (#1860) |
| `AjaxDownloadBehavior` | `EventContext::download` with a `Download`, `ComponentExt::on_downloaded`, `on_download_failed` |
| `ListView`, `RepeatingView` | `ListView` (rows by key), `RepeatingView` |
| `DataTable`, `SortableDataProvider`, `FilterToolbar` | `bails::table::DataTable`, `DataProvider`, `Toolbar::Filters` |
| `TextFilter`, `ChoiceFilter`, `GoAndClearFilter` | `TextFilter`, `ChoiceFilter` and `Filter::Buttons`, of `bails::table` |
| `DataView`, `GridView`, `PagingNavigator`, `OrderByLink`, `OrderByBorder` | `DataView`, `GridView`, `PagingNavigator`, `SortLink`, `SortHeader`, of `bails::table` |
| A `DataTable` with a `ModalDialog` to create, edit and delete, wired by hand | `antilia_widgets::crud::Crud` over a `CrudProvider` |
| Advanced Widgets' `ThemeEditorPanel` | `antilia_widgets::theme_editor::ThemeEditor`, rendered on the server with no script, the theme in the page state |
| `TabbedPanel`, `AjaxTabbedPanel` and its `ITab`s | `antilia_widgets::Tabs`, a panel per child of its element, the tab chosen in the state and the URL; `lazy()` for `AjaxTabbedPanel`'s panels rendered when chosen. `on_select(\|state, cx, key\| …)` is `onAjaxUpdate` (#285) |
| `.properties` and `<wicket:message>` | Fluent `.ftl` bundles and `<bails:message>` |
| `wicket:message="placeholder:search.hint"` on a tag | `bails:message-placeholder="search-hint"`, one per attribute (#242) |
| `StringResourceModel` in a `Label` or an `AttributeModifier` | `Label::text("count", \|book\| Args::new().with("count", …))`, a model that gives a `Text`, `set_attribute("title", \|row\| Text::new(…))` (#243) |
| `WicketTester`, `FormTester` | `bails_test::Tester`, `tester.form(…)` |
| `WebSocketBehavior`, `WebSocketPushBroadcaster` | `ComponentExt::on_topic`, `EventContext::push`, over server-sent events or WebSockets |
| Security headers in the container or a filter (Tomcat's `HttpHeaderSecurityFilter`) | Sent by Bails, `AppBuilder::security_headers` |
| `visitChildren(Class, IVisitor)`, `IVisit` | `cx.visit_children(&handle, \|found, visit\| …)` in a handler, `bails::visit_children` with a component at hand: see [Walking the components](#walking-the-components-visitchildren-and-ivisitor) |
| Serialized pages, `detach()`, the page store | None: the state is a small `serde` struct, the tree lives for one request |
| The page lock, the render count, `StalePageException` | A render's id in its events' state token, spent once by the server (#176) |

Wicket's settings objects, one by one, are in [Wicket's settings in Bails](#wickets-settings-in-bails).

## The application

A Wicket application mounts its pages in `init()`:

```java
public class HelloApplication extends WebApplication {
    @Override
    protected void init() {
        super.init();
        mountPage("/hello/${name}", HelloPage.class);
        mountResource("/cards/${name}", new CardReference());
    }
    // … getHomePage()
}
```

A Bails application is built once, with its pages and resources mounted at URLs, and handed to Axum. It is a
`tower::Service`, so any tower middleware goes in front of it:

```rust
let app = App::builder()
    .mount::<Home>("/")
    .mount::<Hello>("/hello/{name}")
    .mount_resource::<Card>("/cards/{name}")
    .mode(Mode::Development)
    .build();
let router = Router::new().bails(app);
```

From [`crates/bails-axum/examples/hello.rs`](../crates/bails-axum/examples/hello.rs).

Wicket's `getHomePage()` is abstract: every application names its home page. In Bails the home page is the page mounted
at `/`, or the one `AppBuilder::home::<P>()` names, with its default parameters (#184). The error pages link to it, a
handler sends the browser there with `cx.redirect_home()`, as a sign-in does with nowhere to go back to, and so does
a page's `init` (#296), and a component links to it with `cx.home_url()`. An application with neither has no home page,
and the error pages no such link.

`getHomePage()` runs for each request, so it may give each user another page. In Bails a `PageProvider` does (#1811),
mounted at `/` or at any other path with `AppBuilder::mount_provider`: its `page` reads the session, or anything else of
the request, and gives a mounted page with its parameters, which answers there without a redirect.

```rust
struct Home;

impl PageProvider for Home {
    type Params = ();

    async fn page(_params: (), cx: &PageContext<'_>) -> Result<ProvidedPage> {
        Ok(match cx.session::<User>()?.role {
            Role::Admin => ProvidedPage::of::<AdminHome>(()),
            Role::Seller => ProvidedPage::of::<SalesHome>(()),
            Role::Guest => ProvidedPage::of::<Welcome>(()),
        })
    }
}

let app = App::builder()
    .mount_provider::<Home>("/")
    .mount::<AdminHome>("/admin")
    // …
```

The page is asked its access, its HTTPS and its policy as at its own path, and its events and versions are of its own
URL: the address bar shows `/` until the page's first new version, `/admin?s=…`. The provider is asked again whenever
the browser comes back to `/`, by a reload or after the user signs in.

`Mode::Development` is Wicket's development mode: the `bails:` attributes stay in the HTML, each component's element
gets its path, and error pages show details. `Mode::Production`, the default, strips them. See [Development
mode](#development-mode).

A panic in a page, a handler or a resource is Wicket's runtime exception: it is answered with the internal error page,
and an Ajax call with an error, which the client reports as Wicket's Ajax client reports a failed call (#156). The
state the request changed is not stored. A program built with `panic = "abort"` cannot catch it.

## An application under a path: the context path and the filter path

A Wicket application runs under its servlet context's path and its filter's `filterMappingUrlPattern`, so that
`https://example.com/shop/` is one application and `https://example.com/blog/` another, behind one proxy. Wicket writes
its URLs relative to the page, and finds the rest through `getContextPath()` and `getFilterPath()`.

In Bails the path is `AppBuilder::base_path` (#199), set from the configuration and never from a request, so no
`X-Forwarded-Prefix` header can move it:

```rust
let app = App::builder()
    .base_path("/shop")
    .mount::<Home>("/")
    .mount::<Orders>("/orders/{id}")
    .build();
let router = Router::new().bails_at_base_path(app);
```

The pages are mounted at their paths within the application, as Wicket mounts them below its filter path: `/shop` and
`/shop/` reach the page at `/`, `/shop/orders/7` the one at `/orders/{id}`. Any other request, `/shopping` or
`/shop%2Forders/7` too, gets a bare `404 Not Found` that opens no session, sets no cookie and runs no listener. Every URL
Bails writes begins with the base path, before the language of the URL (`/shop/es/orders/7`): links, forms, events,
redirects, `App::url_of`, the sign-in page and where it sends the user on, the home page, and Bails' own under
`/shop/_bails/`: the JavaScript client, the assets, the pushes, the socket, the downloads and the reports of the
Content Security Policy. The page tells the client in `<meta name="bails-base">`. A component that writes an asset's URL
into its markup writes `cx.url_of_asset(&ASSET)`; a style sheet's relative `url()`s hold in a bundle too.

The session's cookies keep `Path=/` and the `__Host-` prefix, and take the base path in their names,
`__Host-bails-session.shop`, so the applications of one host never share or overwrite a session; every other cookie,
the application's and Bails' own, has `Path=/shop`, and `Cookie::path` is a path within the application. As in a
servlet container, a cookie's path is no wall between applications of one host: two that must not trust each other
belong on hosts of their own.

A proxy that removes the base path before it passes the request on, which Wicket's relative URLs allow, is told with
`AppBuilder::base_path_stripped(true)` (#330). A path within the application written by hand in a template is
`bails:href="/favicon.svg"`, and `bails:src`, `bails:action`, `bails:formaction` and `bails:poster` alike: the base
path goes in front of it, as Wicket resolves its markup's relative URLs. It goes in front of each path of a list too,
`bails:srcset="/cover.jpg 1x, /cover-2x.jpg 2x"` on an `<img>` or a `<source>` and `bails:imagesrcset` on a
`<link rel="preload" as="image">` (#1815); a plain `srcset` stays as it is written, as a plain `src` does. In code it is `RenderContext::url_of_path`,
and a head item's is `HeadItem::in_app` (#331).

## Development mode

Wicket's `RuntimeConfigurationType.DEVELOPMENT` logs a warning that it must not run in production. A Bails application
in `Mode::Development` goes further (#272): its error pages show the details of what failed, so it answers only the
machines near it, loopback, private and link-local addresses, and every other request with `403 Forbidden`, logged
once. Bails does not bind the server's socket, so it checks each request's peer, the `bails::app::PeerAddress` the
server's adapter puts into it: `bails-axum` copies it from Axum's `ConnectInfo`, there when the router is served with
`into_make_service_with_connect_info`, as the examples are:

```rust
let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
```

Served without it, the application cannot tell where a request comes from, and answers it, with a warning logged
once. Behind a proxy on the same machine every request comes from loopback. A development server reached on purpose
through a tunnel or from a public test host is built with `AppBuilder::development_from_anywhere(true)`.
`Mode::Production` answers anyone.

In `Mode::Development` a template is also read again when its file, or a layout it extends, changes (#255), as Wicket
reads markup again in its development mode: the next render shows the new texts, attributes and elements, without a
rebuild. The application looks at the files on a render of the template, at most once per
`AppBuilder::poll_interval`, 250 milliseconds by default, as Wicket's resource poll frequency. The components stay
those compiled: a `bails:id` moved among those of its level renders where it now is (#990), but a change that
adds, removes or renames one, moves it to another level, turns a component's element into one of
another kind, or changes the enclosures, the fragments or the layouts a template extends is answered with an error page
that names the change and asks for a rebuild, and the page renders again once the change is undone. A file that
cannot be read or parsed is answered the same way.

The macro records where a template's files are only in a build with debug assertions, so a release binary carries no
path of the machine it was built on, and renders its templates as compiled in every mode, with a warning logged once
in development. Only the files under the crate's directory are read, each up to 1 MiB; one outside it, through a
symbolic link, renders as compiled. Each change read keeps its markup until the process ends, and after 1,000 a
warning says to restart. `Mode::Production` never looks at the files, which need not be there.

Wicket's Ajax debug mode shows each call and its answer in a window of the page, and the `DebugBar` of
`wicket-devutils` the session's size and inspectors. A Bails application in `Mode::Development` asks for their
counterparts (#184): `AppBuilder::client_log(true)` logs each Ajax call in the browser's console, as it goes and as its
answer comes, each in a collapsed group, and `AppBuilder::debug_bar(true)` shows a bar at the bottom of each page with
the size of the page's state as the store keeps it, the size of the session's data and the page's version, after every
event too. The log cuts every token to its first 4 characters and hides password fields; the bar shows sizes and the
version, never an id, a token or what the session holds, so it has no inspector of the session's data. Both come from
a script and a style sheet of Bails' own, which only such an application serves, to the machines near it; they keep
to the default Content Security Policy. `Mode::Production` never writes nor serves them, nor the components' paths,
even when asked: the build logs a warning. The [Ajax protocol](ajax-protocol.md#development-aids) tells what they read.

Wicket's request logger (`RequestLoggerSettings`, `IRequestLogger`) counts the live sessions and the requests, and
keeps the last requests with their URLs and sessions. Bails' statistics (#184), in any mode, count on this server
without keeping a request: `AppBuilder::request_stats(stats)` counts the sessions it started that have not ended, the
requests of each second of the last minute, how long each route's requests of each kind took on average and at most,
with those that failed on the server, the ten slowest requests and the ten largest states of the pages, which
`App::request_stats()` and any clone of `stats` read as a copy, a `StatsSnapshot`. They name a route as it is mounted,
`/customers/{id}`, and a kind of request, page, event, resource, asset, push or not found, never a URL, a query, a
session's id or a token, and their memory is bounded by the routes. A page of the application's may show them to its
administrators, behind an access rule.

Wicket's `HttpsMapper`, with an `HttpsConfig` of ports, sends a page annotated `@RequireHttps` to HTTPS, and the
others back to plain HTTP. Bails' counterpart (#184), `AppBuilder::https(Https::host("example.com"))` with
`.require_https::<P>()` for each such page, or `Https::everywhere()` for all of them, answers a `GET` or `HEAD` over
plain HTTP with a `308` to `https://` and the configured host and port, never one read from the request's `Host`, and
any other method with a `403`, since what was posted has already crossed the network in clear. It never sends a request
back to plain HTTP. A request came over HTTPS when its URI says so, when the server that ended TLS put
`bails::https::Tls` into its extensions, or when a proxy the application trusts, `Https::behind_proxy([…])`, says so in
`Forwarded` or `X-Forwarded-Proto`: the last value of each, which the proxy must overwrite or append to, and each that
names a protocol must say `https`, so a browser's own header the proxy passes on beside the one it sets is not
believed, and a header that cannot be read makes the request one over plain HTTP. The same headers from any other peer are ignored, and no proxy is trusted by default.
`Strict-Transport-Security` follows that judgment then. The paths no page is mounted at, which Wicket leaves to a
request mapper of one's own added after the others, go to `AppBuilder::fallback(…)`, an `async` closure that gets the
request's method, path, query and headers but the credentials and answers with a `Mapped` redirect or answer, or with
`None` for the page not found. It runs after the mounted pages and resources, and never for Bails' own paths under
`/_bails/`.

The assets of `asset!` are read again the same way, as Wicket serves a changed package resource with a new version in
its URL. Their files are looked at once per poll interval at most, and hashed only when their time or length changed; an
asset's URL is then that of its file as it is now, `/_bails/shop/cart/cart-<hash>.css`, whose answer is that file, kept
as any asset's since the URL names its content. The URL of an older version of the asset gets the file as it is now
too, with `Cache-Control: no-cache`, and any other path under `/_bails/` is still not found. Files are read up to
16 MiB. `Asset::bytes` and the bundles, written in production, stay those compiled; an `Asset::new` of bytes knows no file.

The texts of a directory, `TextsBuilder::dir`, are read again too, as Wicket reads a changed `.properties`: a request
that starts looks at their `.ftl` files once per poll interval at most, and when one was added, removed or changed
the texts are read again, so a translator's change shows at the next request without a restart. Each request
answers with the texts it started with to its end. New texts that cannot be read, or in which `Texts::check` finds a
problem the texts before did not have, such as a key added in one language only, are not taken: the texts stay as
they were and the problem is logged, until the files are mended. A file of texts is read, in every mode, only inside
its directory, symbolic links resolved, and up to 4 MiB. Texts added to the builder from memory, such as
`include_str!`, are compiled in and never change. In any mode, `App::reload_texts` reads the texts again on demand,
with the same rule, and answers why when it does not take them, as clearing Wicket's localizer and properties caches
would read the `.properties` again.

A page where an administrator edits the texts has what it needs (#1870). `Texts::entries` lists each text with its
language, its template, its key, its pattern and the arguments it takes, those of `form_texts` and `widget_texts` among
them. An `AsyncTextSource` reads what they changed from a database, a row each, and its `overrides` puts the changes over
the application's own texts, one text at a time. The handler that saved a change has the texts read again, and shows why
when they are refused:

```rust
let texts = cx.extension::<SharedTexts>().cloned();
if let Some(texts) = texts
    && let Err(error) = texts.reload().await
{
    cx.error(error.to_string());
}
```

Each server of a cluster reads its own texts again.

Wicket's pages show a change at the next reload by hand. `AppBuilder::live_reload(true)` has Bails' pages reload by
themselves in development: each subscribes, in its `<html>`, to the application's own topic, and its connection to
the server (#13) looks at the files at the poll interval, at least 100 ms apart. When a template a page rendered, an
asset or a file of the texts changed, the application pushes a reload to its pages. It needs the runtime's timer,
which `bails-axum` gives. A development error page reloads too, when the browser keeps its session; production
never does.

## Pages and `PageParameters`

In Wicket a page is an object: its constructor reads the `PageParameters` and adds its components, and the object
lives on, serialized, between requests.

```java
public class HelloPage extends WebPage {
    private final String name;
    private int times;

    public HelloPage(PageParameters parameters) {
        super(parameters);
        name = parameters.get("name").toString();
        times = Math.clamp(parameters.get("times").toInt(1), 1, 10);
        // … add(new Label("greeting", …)), add(new AjaxLink<Void>("more") { … })
    }
}
```

In Bails a page is a type, not an object. Its parameters are a `serde` struct, read from the path and the query
(`/hello/Ana?times=3`); `init` makes the page's state from them; `build` makes the component tree from the state.
What lives on between requests is the state alone:

```rust
/// The parameters of `/hello/{name}?times=3`.
#[derive(Serialize, Deserialize)]
struct HelloParams {
    name: String,
    times: Option<usize>,
}

/// The page at `/hello/{name}`, which greets someone, as many times as asked.
struct Hello;

impl Page for Hello {
    type Params = HelloParams;
    type State = Greeting;

    async fn init(params: HelloParams, _cx: &PageContext<'_>) -> Result<Greeting> {
        Ok(Greeting {
            name: params.name,
            times: params.times.unwrap_or(1).clamp(1, 10),
        })
    }

    fn build(_state: &Greeting) -> Box<dyn Component<Greeting>> {
        view()
    }
}
```

From [`crates/bails-axum/examples/hello.rs`](../crates/bails-axum/examples/hello.rs).

Parameters that do not fit the struct are a `400`, not a `null` deep in a constructor. Wicket's page instance in the
URL, `?0`, is Bails' version token, `?s=<token>`: each event makes a new version of the state, the browser's address
follows it, and the back button and a reload show the version they name. A page can also put its state into its own
parameters, so the address bar follows what it shows, such as the tab chosen (`Page::params`):

```rust
fn params(settings: &Settings) -> Option<Tab> {
    Some(Tab { tab: Some(settings.tab.clone()) })
}
```

From the documentation of `Page::params`, [`crates/bails/src/page.rs`](../crates/bails/src/page.rs).

A version whose state is gone, left open past `AppBuilder::state_ttl`, evicted, or of a session that ended, is Wicket's
expired page. Wicket starts a bookmarkable page again by default (`recreateBookmarkablePagesAfterExpiry`); Bails
answers with the "page expired" page, `410`, which links to the page's start and the home page, unless the application
asks for `AppBuilder::expired_pages(ExpiredPages::Recreate { notice: true })` (#184). Bails keeps the error page as its
default because a page's `init` may do more than read, as count a visit or reserve a seat, and a page started again
runs it without the user asking. Recreated, the page starts from its URL's own parameters, in a new instance, guarded
as any fresh visit, with a warning that says so when `notice`. An event of an expired page does not run, as with
Wicket's `callListenerAfterExpiry` off, its default: without the client it goes to the page started again, by Ajax it
reloads the page. `AppBuilder::run_expired_events_of::<P>()` runs it on the page started again, for a page whose events
may run twice, as a search (#1126).

Wicket 1.4's automatic multi-window support gave a page opened in a new window, found by its `window.name`, a page of
its own. In Bails the client finds a page instance that a second tab shows, a duplicated tab or a `?s=` URL opened in a
new tab while the tab that has it is open, from an id each tab keeps in its `sessionStorage`, and sends the second tab
to the home page before it sends any event (#180). `AppBuilder::duplicate_tabs` chooses: `DuplicateTabs::Home`, the
default, `Recreate`, a fresh visit of the same page, `Fork`, a copy of the page, or `Allow`, both tabs on one instance;
`duplicate_tabs_of::<P>` chooses for one page. A reload and the back button stay, and the topic `/tab/duplicate` lets
the page's script show a message in place of leaving. `Fork` is what Wicket's was: a new instance with the state of the
version the tab shows, without what was typed and not sent (#318).

`setResponsePage(OrdersPage.class, parameters)` in a handler is `cx.redirect::<OrdersPage>(params)`. A
`BookmarkablePageLink` is `PageLink::to::<OrdersPage>(params)`. A page mounted under a name,
`AppBuilder::mount_named::<OrdersPage>("orders", "/orders")`, is linked to by the template alone, as `<wicket:link>`
does: `<a bails:page="orders?tab=open">`. The link to the page shown has `aria-current="page"` and the class `current`,
and `App::check_page_links` finds the names no page has, in a test (#159).

A constructor that throws `RestartResponseException(ReceiptPage.class, parameters)`, as one of an order paid already
does, is `cx.redirect::<ReceiptPage>(params)?` in `init` (#296): Bails answers with a `303` there, and the page is
neither loaded, kept nor rendered. `load` sends the browser elsewhere too when the page is shown, a fresh visit or a
version shown again by a reload or the back button, as `onConfigure` does on a page rendered again: a page whose order
was deleted since goes to the list. Before an event's handler `load` sends it nowhere, and says so with `false`; the
handler does it. A redirect to the page itself with the parameters of its visit is dropped, so a page never loops on
itself; two pages that send the browser to each other do, until the browser gives up. See
[`lifecycle`](../crates/bails/src/lifecycle.rs), a page sends the browser elsewhere.

`throw new RedirectToUrlException(url)`, to a payment provider's form or an identity provider's sign-in, is
`cx.redirect_to_site(&url)?` (#372), from an event's handler and from where `cx.redirect` goes. Wicket follows any URL
it is given, so an application that passes it a `?return=` parameter has an open redirect; Bails sends the browser
only to an origin the application lists with `AppBuilder::redirect_origins(["https://pay.example"])`, parses the URL as
the browser does and sends it as it parsed it, and refuses any other, a relative one, `//…`, `javascript:` or one of
another origin, with an error of kind `Internal`. The other site gets no `Referer`.

The rule holds for every way Bails sends the browser elsewhere (#374), not only for `redirect_to_site`: Bails never
sends the browser to an origin the application did not list, but for the HTTPS host `AppBuilder::https` names, which
plain requests are moved to. A request listener's `Mapped::Redirect`, as an `IExceptionMapper` that answers with a
`RedirectRequestHandler`, the fallback's, a resource's `Answer::redirect`, a `302` whose `Location` a resource set by
hand, what an Ajax listener puts into an answer and a push's `redirect` go to a path of the application's, or to
another site of a listed origin, as the URL was parsed. Any other is refused at the last moment and logged with its
origin alone: the failure's own answer goes, the answer is an error, or the push is dropped before any page gets it.
A redirect to the application's own origin written whole, `https://shop.example/orders`, is one to another site too,
which goes once the origin is listed; Bails writes its own URLs as paths.

## Panels and templates

A Wicket panel is a class and an HTML file with `<wicket:panel>`; its constructor adds a component for each
`wicket:id`, and a mismatch shows when the page renders:

```java
public class CounterPanel extends Panel {
    public CounterPanel(String id, IModel<Integer> count) {
        super(id, count);
        add(new Label("count", count));
        add(new Link<Void>("increment") {
            @Override
            public void onClick() {
                count.setObject(count.getObject() + 1);
            }
        });
    }
}
```

A Bails panel's template is the same kind of file, with `<bails:panel>` and `bails:id`s:

```html
<bails:panel>
<p>Clicked <strong bails:id="count">0</strong> times.</p>
<p><a href="#" bails:id="increment">Click me</a> <a href="#" bails:id="reset">Start again</a></p>
</bails:panel>
```

From [`examples/counter/src/counter.html`](../examples/counter/src/counter.html).

`#[template]` reads the file when the crate compiles and writes a struct with one field for each id. Filling the
fields is adding the components; a missing one, one too many, or a component that cannot hold the ids nested in its
element does not compile:

```rust
#[template("counter.html")]
struct CounterPanel;

// …

fn panel(counter: Counter) -> impl Component<Counters> {
    CounterPanel {
        count: Label::new(move |counters: &Counters| counters.count(counter)),
        increment: Link::new(move |counters: &mut Counters, cx| {
            let count = counters.count_mut(counter);
            *count = count.saturating_add(1);
            answer(counter, cx);
        }),
        reset: Link::new(move |counters: &mut Counters, cx| {
            *counters.count_mut(counter) = 0;
            answer(counter, cx);
        })
        .enabled_when(move |counters: &Counters| counters.count(counter) > 0),
    }
}
```

From [`examples/counter/src/lib.rs`](../examples/counter/src/lib.rs).

The page's template holds the panel twice, at `<div bails:id="plain">` and `<div bails:id="ajax">`, so its
components are at `plain:count` and `ajax:count`: paths as Wicket's. Ids nested in an element with an id get a
struct of their own, in a module named after the template's struct: `guestbook_view::Form { name, message, sign }`
for the ids inside `<form bails:id="form">`.

`<wicket:container>` is `<bails:container>`. Wicket's `Fragment`, markup for a component written inside the template
that uses it, is `<bails:fragment name="…">`, whose struct `#[template]` writes, checked as a panel's
([Fragments](layouts.md#fragments), #157): the code puts `person_view::Edit { … }` or `person_view::Show { … }` in a
slot, chosen by a plain `if` on the state, where Wicket gives `new Fragment(id, markupId, this)` the id of the markup.
`<wicket:enclosure child="phone">` is `<bails:enclosure child="phone">` ([Enclosures](layouts.md#enclosures),
#158): its ids belong to the level around it, as Wicket's, and it renders while its child is visible, asking once. It
also has an attribute form, `<p bails:enclosure="phone">`, whose element carries an id, so an Ajax update of the child
alone shows or hides it, where Wicket needs the enclosure's own markup id or a `setOutputMarkupPlaceholderTag` around it.
A component inside a hidden enclosure takes no request, as one that is not visible: an event of one that the page showed
and hides now, as its data changed since, runs nothing, and the browser gets the page as it is now (#1851). A `Border` is a `#[template]` of
`<bails:border>` with `<bails:body/>` where the content goes: `Border::new(view).with_children(…)`, whose
`body_visible_when` is `getBodyContainer().setVisible` (#943). Markup around a whole page is a
[layout](layouts.md).

Wicket compresses a template's white space when `MarkupSettings.setCompressWhitespace(true)` asks, off by default, and
strips its `wicket:` tags in deployment. Bails does both in every build and mode (#184), so a page is the same in
development and in production: each run of white space between the tags becomes one newline, when it holds one, or
one space. A run is never removed, since the space between two inline elements shows. The text inside `<pre>`,
`<textarea>`, `<script>`, `<style>`, `<listing>` and `<xmp>` stays as written, as do comments and attributes. Where a
style makes white space show, as `white-space: pre` on a `<div>`, the element takes `bails:keep-whitespace`, which is
never written; `#[template("poem.html", whitespace = "keep")]` keeps all of a template's. The `bails:` markup is never
written in production; development keeps the `bails:id`s and adds each component's `bails:path`, and its handles'
names in `bails:handle`.

Wicket strips a template's comments when `MarkupSettings.setStripComments(true)` asks, off by default, and keeps the
conditional ones. Bails strips them, in every build and mode, when the template asks with `#[template("page.html",
comments = "strip")]`, which covers the layouts it extends too, or when the application turns on the `strip-comments`
feature of `bails`, which makes `strip` the default of every template in the build (#322). Features add up across the
crates of a build, so any crate that turns it on strips the comments of all, a library's templates too; a template keeps
its own with `comments = "keep"`. Comments are often notes for the developers, which a page need not carry. Some stay:
the conditional ones, those inside `<script>`, `<style>`, `<textarea>`, `<title>`, `<pre>`, `<listing>`, `<xmp>`,
`<plaintext>`, `<iframe>`, `<noembed>`, `<noframes>` and `<noscript>`, where a comment is no comment or shows, those
inside an element with `bails:keep-comments`, which is never written, and one whose leaving out would join a `<` or a
character reference to what follows it, as `&am<!-- -->p;`. Attributes and CDATA sections are never touched, and the
text on both sides of a comment keeps its white space, so no words run together. A comment a browser ends elsewhere
than at its `-->`, written `<!-->`, `<!--->` or holding `--!>`, does not compile, whatever the template does with its
comments: Bails reads it as a browser does or not at all.

## Models: `IModel`, `PropertyModel`, `CompoundPropertyModel`

Wicket reaches into the model's object by reflection, from a string, and finds a mistake at runtime:

```java
IModel<Order> order = Model.of(new Order());
add(new Label("name", new PropertyModel<String>(order, "customer.name")));
add(new Label("total", order.map(Order::total)));
form.setDefaultModel(new CompoundPropertyModel<>(order)); // the fields find their property by their id
```

In Bails a component reads the page's state, and a model is anything that reads it: a closure, `Fn(&S) -> T`, is a
model, as `IModel.map` and Wicket's lambda models are. A form field, which also writes, takes a lens: a place in the
state, written as a path the compiler checks.

```rust
let name = lens!(Order => customer.name);                  // a field of a field
let street = lens!(Order => customer.address?.street.name); // through an Option
let quantity = lens!(Order => lines[7].quantity);           // the line whose key is 7
```

From the documentation of [`crates/bails/src/model.rs`](../crates/bails/src/model.rs).

A misspelt field does not compile. A lens through an `Option` that is `None`, or to a list item that is gone, finds
nothing, where Wicket's `PropertyModel` would throw. There is no `CompoundPropertyModel`: each field names its lens,
`TextField::new(lens!(Draft => name))`, so the template's ids and the state's fields need not match. A field bound to
a getter and a setter, as `LambdaModel.of(getter, setter)`, is `TextField::new(binding(getter, setter))`: an amount
kept in cents and edited in dollars. A page with loaded data wraps the binding in `InState` (#69).

## `LoadableDetachableModel`: data for each request

A careful Wicket page keeps its database rows out of the serialized page with a `LoadableDetachableModel`, which
loads them when the page renders and forgets them when it detaches:

```java
IModel<List<Entry>> entries = LoadableDetachableModel.of(() -> guestbook.page(page, PER_PAGE));
```

In Bails that is a page of its own kind, `DataPage`: its state keeps the ids and choices (which page of the entries),
`load` reads the data from the state for each request, and the tree reads both, through `Loaded`. The data is never
stored, so there is nothing to detach:

```rust
impl DataPage for GuestbookPage {
    type Params = ();
    type State = Browsing;
    type Data = Listing;

    // …

    async fn load(browsing: &Browsing, cx: &PageContext<'_>) -> Result<Listing> {
        let guestbook = cx.extension::<Guestbook>().ok_or_else(no_guestbook)?;
        Ok(guestbook.page(browsing.page, PER_PAGE))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        // …
                count: Label::text("count", |page: &View| Args::new().with("count", page.data().total))
                    .visible_when(|page: &View| page.data().total > 0),
        // …
    }
}
```

From [`examples/guestbook/src/lib.rs`](../examples/guestbook/src/lib.rs), where `View` is `Loaded<Browsing, Listing>`.

The database pool, or whatever the application reads from, comes in the request's extensions, put there by a layer
in front of the application (`cx.extension::<Guestbook>()`), as a Spring bean is injected into a Wicket page. A
handler that changes the database rather than the state, such as one that removes an entry, gets the data loaded
again before the page renders.

## Session

Wicket's session is a subclass of `WebSession`:

```java
public class VisitSession extends WebSession {
    private String user;
    // … getUser(), setUser()
}

// At login, against session fixation, then the user:
Session.get().replaceSession();
((VisitSession) Session.get()).setUser(user);
// At logout:
Session.get().invalidate();
```

Bails' is a `serde` struct of the application's own, given to the builder, kept in memory, sealed into a cookie, in a
SQL database or in Redis:

```rust
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

/// Who is logged in, as a page's `load` reads it into the page's data.
fn user(cx: &PageContext<'_>) -> Result<Option<String>> {
    Ok(cx.session::<Visit>()?.user.clone())
}

/// A login, in the handler of the login form: a new id, then the user.
fn login(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
    cx.renew_session();
    cx.session::<Visit>()?.user = Some(user.to_owned());
    Ok(())
}

/// A logout: the session and all it kept are gone.
fn logout(cx: &mut EventContext<'_>) {
    cx.end_session();
}

let app = App::builder().session::<Visit>().build();
```

From the documentation of [`crates/bails/src/session.rs`](../crates/bails/src/session.rs).

A page the visitor may not see sends them to sign in and back, as Wicket's `RestartResponseAtInterceptPageException`
and `continueToOriginalDestination()` do (#270). A refusal, by a page listener's guard or by the page itself, is mapped
to an intercept, and the login form's handler sends the browser on once it renewed the session:

```rust
/// A refused request goes to sign in, and the session remembers where it was going.
struct SignIn;

impl RequestListener for SignIn {
    fn map_failure(&self, request: &RequestInfo<'_>, failure: &FailureInfo<'_>) -> Option<Mapped> {
        match failure.kind() {
            ErrorKind::Forbidden => request.intercept::<LoginPage>(&()).ok(),
            _ => None,
        }
    }
}

/// The login form's handler, once the password is checked: a new id, the user, then where they were going.
fn signed_in(cx: &mut EventContext<'_>, user: &str) -> Result<()> {
    cx.renew_session();
    cx.session::<Visit>()?.user = Some(user.to_owned());
    if !cx.continue_to_destination() {
        cx.redirect::<HomePage>(())?;
    }
    Ok(())
}
```

Where Wicket keeps the URL in the session as it is, Bails keeps what it made of the request: the page's URL without
its own parameters, never the state token, and for an event, Ajax or not, the URL of its page, never the event's. A
resource remembers nothing. The destination is a path of the application's, checked when it is remembered and when it
is followed, at most 2 KiB, and is never read from a query parameter, so it is no open redirect. A handler intercepts
too, `cx.intercept::<LoginPage>(())`; a login page's `init` sends a user who signed in already on,
`cx.continue_to_destination()?` on its `PageContext`; and `cx.clear_destination()` forgets it, for a login page the
user left. See [`lifecycle`](../crates/bails/src/lifecycle.rs), intercepts. With an access rule, the sign-in page given
to the builder does it without a request listener: see
[Authorization](#authorization-iauthorizationstrategy-wicket-auth-roles-and-the-sign-in-page).

Where a servlet container keeps a session for every visitor of a stateful page, Bails keeps one only once there is
something in it; until then the visitor's id, which its pages' states are kept under, lives in its cookie alone. The
cookie is signed with the application's secret, and says whether the store keeps a record of the session, so an id the
application did not give, or one whose session ended, is never taken: the request gets a new id, as a container does
with a `JSESSIONID` it does not know (#236). In production the cookie is `__Host-bails-session`, which another site of
the domain cannot set.

Rendering does not read the session: a page's `load` reads what it shows of it, and the access rule reads it for the
components that need something (#160). The language the user chose is kept
in the session too (`cx.set_language(…)`), as Wicket's `Session.setLocale`. A session ends within the hour; to keep
the choice longer, or across the hosts of one domain, the builder keeps it in a cookie as well
(`App::builder().language_cookie(LanguageCookie::new("lang").domain("example.com"))`, #224), where a Wicket
application would write and read its own cookie: the cookie's language, when it is one the application speaks, comes
before the session's and the browser's `Accept-Language`. Where a Wicket application puts the locale in the URL with
a request mapper of its own, as the `LocaleFirstMapper` of Wicket's examples, `AppBuilder::language_prefix(true)` lets
a path begin with one of the texts' languages, as they are written (#184): `/es/orders/7` is the page at `/orders/7`,
in Spanish before anything else, and every URL of a page or a resource Bails writes in answer begins with `/es` too,
or with the language an event chooses with `cx.set_language(…)`. Another segment is a path as any other, and Bails'
own paths never carry a language. The path's language becomes the user's choice, in the session and in the language
cookie, only when the browser navigates to it from the application's own pages or the user types it
(`Sec-Fetch-Site: same-origin` or `none`), so another site's link to `/es/…` shows the page in Spanish but changes
nothing the user chose. Who may see what is the access rule's, with a sign-in page
that returns the user where they were going: see [Authorization](#authorization-iauthorizationstrategy-wicket-auth-roles-and-the-sign-in-page).

## Cookies: `addCookie` and `CookieUtils`

A Wicket page adds a cookie to its answer with `((WebResponse) getResponse()).addCookie(cookie)`, or with
`CookieUtils`, and the cookie is as safe as the code that built it: a `javax.servlet.http.Cookie` is neither
`HttpOnly` nor `Secure` until it is told so. In Bails an event's handler, a page's `init` or `load`, and a resource
set a [`Cookie`](../crates/bails/src/cookie.rs) (#239) that is `HttpOnly`, `SameSite=Lax`, `Secure` and `Path=/`
until the application loosens one, and always `Secure` over HTTPS:

```rust
use std::time::Duration;

use bails::cookie::Cookie;

// In a handler: kept for half a year, by every host under example.com.
cx.set_cookie(
    Cookie::new("units", "metric")
        .domain("example.com")
        .max_age(Duration::from_secs(180 * 24 * 60 * 60)),
)?;
// And read in the next request.
let units = cx.cookie("units");
```

The domain must be one the builder named, `App::builder().cookie_domain("example.com")`, and is written only when the
request's host is under it, so the same code keeps the cookie the host's own on `localhost`. Bails refuses its own
cookies' names, names and values RFC 6265 does not allow, and a `__Host-` or `__Secure-` cookie that breaks its
prefix's rules. A request that fails sets none of the cookies its handler set, as it keeps nothing else. An event sent
over the socket gets its cookies to the browser through the client, sealed, as a login's.

## The current request: `RequestCycle.get()`, `Session.get()` and `Application.get()`

Wicket keeps the request cycle, the session and the application in thread locals (`ThreadContext`), so code anywhere in
a request reads them: `RequestCycle.get()`, `Session.get()`, `Application.get()`, `getLocale()` in a model, a
validator, a converter or a service the page calls.

Bails gives each piece of code a context instead, `PageContext`, `EventContext`, `RenderContext` and
`ResourceContext`, and that stays the way to reach the request: what a function needs is in its signature, a test
gives it what it reads, and every change to the session, the state or the answer goes through the context, where the
rules that undo a refused or failed request's changes hold (#163, #176). For code the contexts do not reach, such as a
service deep in the application or code moved from Wicket, `bails::current` reads the same request, read only:

```rust
use bails::current;

/// Deep in a service, which takes no context.
fn greeting() -> String {
    let Some(request) = current::request() else {
        return "Hello".to_owned();
    };
    let hello = request.text("hello").unwrap_or_else(|_| "Hello".to_owned());
    match request.session::<Visit>().ok().and_then(|visit| visit.user.clone()) {
        Some(user) => format!("{hello} {user}"),
        None => hello,
    }
}
```

From [`crates/bails/tests/current.rs`](../crates/bails/tests/current.rs).

| Wicket | Bails |
|---|---|
| `RequestCycle.get()` | `current::request()`: what the request reached, `page()`, `route()`, `component()`, `event()`, `resource()`, `is_ajax()`; its headers, never those that carry credentials (`header(name)`, `headers()`); `url_of::<P>(…)` |
| `Session.get()` | `request.session::<S>()`, to read; changed through a context |
| `Session.get().getLocale()`, `getLocale()` | `current::language()`, `request.language()`, `request.text(key)`; the locale, with its region, to write numbers and dates, `current::locale()`, `request.locale()` (#244) |
| `Application.get()` | `current::extension::<T>()`, `request.extension::<T>()`: what `AppBuilder::extension` or a layer put into the request, such as a database pool; `current::mode()` |
| `ThreadContext` | None: the request's future carries it, `current::scope(future)` carries it into a task on purpose |

- Every function gives `None` outside a request and never panics. It is set for the requests of the pages, their
  events by Ajax, without JavaScript and over the socket, the handlers of pushes, the resources and the error pages.
- Why not thread locals: a request's future may move to another thread at each `.await`, so a thread local set when
  the request starts is not the request's after the first one. Bails sets the request on the thread around each poll
  of the request's future, and takes it away after, also when the poll panics.
- A task the request spawns, with `tokio::spawn` or `spawn_blocking`, is not part of the request's future and does not
  see it, so a task that outlives the request never reads it by mistake; `tokio::spawn(current::scope(future))`
  carries it on purpose, and such a task reads what the request had when it ended.
- It gives no writer: no session to change, no state, no pusher. Nor the URL, whose query holds the page's state token
  and a link's key, nor the session's id, nor `Cookie`, `Authorization`, `Proxy-Authorization`, `Bails-Token` or
  `Bails-State`, so a log of what it gives holds no credentials.
- A session read through it holds the session while it lives, as a context's guard does: it fails while a guard of a
  context lives, and cannot be kept across an `.await`.

## The request cycle: `IRequestCycleListener` and `IExceptionMapper`

Wicket's `IRequestCycleListener` runs code around every request: `onBeginRequest`, `onRequestHandlerResolved`,
`onEndRequest`, `onException`, `onDetach`. Bails' `RequestListener` (#181) does so, with a default for every method,
which does nothing, so a listener implements what it needs; several are added with `AppBuilder::request_listener`, and
run in the order they were added. An application without one pays nothing for them.

```rust
use bails::lifecycle::{Outcome, RequestBegun, RequestEnd, RequestInfo, RequestListener};
use bails::{BoxFuture, Result};

/// A transaction for each request, which handlers find in the request's extensions.
struct Transactions;

impl RequestListener for Transactions {
    fn begun<'a>(&'a self, request: &'a mut RequestBegun<'_>) -> BoxFuture<'a, Result<()>> {
        request.insert_extension(Transaction::default()); // pool.begin().await?
        Box::pin(std::future::ready(Ok(())))
    }

    fn completing<'a>(&'a self, request: &'a RequestInfo<'_>) -> BoxFuture<'a, Result<()>> {
        if let Some(transaction) = request.extension::<Transaction>() {
            transaction.commit(); // transaction.commit().await?
        }
        Box::pin(std::future::ready(Ok(())))
    }

    fn ended<'a>(&'a self, request: &'a RequestInfo<'_>, end: &'a RequestEnd) -> BoxFuture<'a, ()> {
        if end.outcome() != Outcome::Kept
            && let Some(transaction) = request.extension::<Transaction>()
        {
            transaction.rollback(); // transaction.rollback().await
        }
        Box::pin(std::future::ready(()))
    }
}

let app = App::builder().request_listener(Transactions).build();
```

| Wicket | Bails |
|---|---|
| `onBeginRequest` | `begun`: puts values into the request's extensions and gives `tracing` spans to the rest of it; its error answers the request |
| `onRequestHandlerResolved` | `resolved`, with a `Resolved`: the page and its route, the component and the event, a resource, an asset, the pushes or the socket |
| None | `completing`: once the request's work succeeded, before Bails writes the page's new version, the session and the pushes; its error fails the request |
| `onException` | `failed`, with the failure's kind and status, and its details only in development |
| `IExceptionMapper` | `map_failure`: `Mapped::Redirect(url)`, a `303` or, by Ajax, the client's redirect, to a path of the application's or an origin of `AppBuilder::redirect_origins` (#374), or `Mapped::Answer(answer)` with its own status |
| `RestartResponseAtInterceptPageException` in a mapper | `map_failure`: `request.intercept::<LoginPage>(&())`, a redirect that remembers where the browser was going (#270) |
| `onEndRequest`, `onDetach` | `ended`, with the status, the time it took and its `Outcome`: `Kept`, `Refused`, `Failed` or `Panicked` |
| `IRequestMapper.mapHandler` for a page | `UrlListener`, which sees each URL of a page or a mounted resource Bails writes, and may change its query |

- `completing` is the place to commit. Bails writes nothing of the request before it: should it fail, the request
  fails as if its handler had, nothing it did is kept, and an event that spent its page's render (#176) leaves the
  page as it was, so the next click runs again. A page's state is written before the page renders, so `completing`
  runs before the render of a new page or version.
- A request that failed keeps nothing, also when `map_failure` answers it with a redirect or a page of its own, but
  the destination an intercept remembers. The
  failure's details, the error's message or the panic's, are given only in `Mode::Development`, so a mapped answer
  never shows internals in production. `map_failure` runs inside the catch of panics (#156): a mapper that panics is
  answered with the error page.
- A message over a page's socket (#14) is a request too, `request.over_socket()`; a download's URL (#179), Bails'
  assets, the pushes' stream and the socket's upgrade have `begun`, `resolved` and `ended`.
- A `UrlListener` sees a page's URL before anything is signed onto it: the state token, a link's key and a
  resource's or a download's URL are written onto the URL it mapped, so a parameter it adds, such as a tenant, is
  kept by every event, link and resource of the page, with or without JavaScript. It cannot change Bails' own
  parameters, `s`, `e` and `r`; the path stays the one the page is mounted at.

## Rendering: `IOnComponentTagListener` and the listeners of a component's render

Wicket's `getComponentPreOnBeforeRenderListeners`, `getComponentPostOnBeforeRenderListeners` and
`getComponentOnAfterRenderListeners` hear each component render, and its `IOnComponentTagListener` changes every
component's tag. Bails' `ComponentListener` (#181) does both, added with `AppBuilder::component_listener`:
`render_started` and `render_finished` for each visible component, in a page and in an Ajax answer, and `tag` for the
start tag of its element.

```rust
use bails::lifecycle::{ComponentInfo, ComponentListener, ComponentTag};

/// Marks the elements of the components the analytics follow.
struct Tracked;

impl ComponentListener for Tracked {
    fn tag(&self, component: &ComponentInfo<'_>, tag: &mut ComponentTag<'_>) {
        if tag.element() == "a" {
            tag.set("data-track", component.path().as_str()).append("class", "tracked", " ");
        }
    }
}
```

Unlike `onComponentTag`, which may write anything, a `ComponentTag` keeps what Bails wired on the tag: a form's
`action`, `method` and `enctype`, a link's `href` to its event, a control's `name`, the Ajax attributes; and `id`,
`nonce`, `style`, `srcdoc` and the `on…` handlers; and an SVG animation's `to`, `from`, `values`, `by` and
`attributeName`, a `<meta>`'s `content` and `http-equiv`, a `<base>`'s `href` and an `<iframe>`'s `sandbox` and
`allow`. A URL it writes is checked as the head items' are, so no
`javascript:` URL comes in. A refused change fails the render while developing, and is left out with a warning in
production.

| Wicket | Bails |
|---|---|
| `IComponentOnBeforeRenderListener` (pre and post) | `ComponentListener::render_started` |
| `IComponentOnAfterRenderListener` | `ComponentListener::render_finished` |
| `IOnComponentTagListener` | `ComponentListener::tag` |
| `IDebugSettings.setComponentPathAttributeName` | `bails:path` in `Mode::Development`, or a `tag` that writes the path |

## Pages: guards and what is done with them

Wicket checks a page before it is made with an `IAuthorizationStrategy` or an instantiation listener, and a
component before its listener runs with `isActionAuthorized`. Bails' `PageListener` (#181) guards both in one place:
`making` runs before a fresh visit's `init`, with the URL's parameters, and `handling` before an event's handler or a
component's resource, whichever way the event came: Ajax, a link without JavaScript, the page's socket or a timer.
An error refuses it with its own kind, `Error::forbidden` as a rule, before anything ran: no `init`, no handler, no
version saved, and the event's render is not spent, so the same click runs once allowed. Rights are the access rule's
(#160, [Authorization](#authorization-iauthorizationstrategy-wicket-auth-roles-and-the-sign-in-page)), which is asked
before these guards; they stay for what is no matter of rights.

A page Bails keeps is shown again from its stored state, by a reload, the back button or the redirect after an event,
where Wicket renders the page instance it keeps. `reopening` (#266) guards that too, before the version's data load:
a page made while its user was allowed shows nothing once a role was taken away. The usual way is still to renew the
session when the user's rights change (`EventContext::renew_session`), whose old pages are then gone;
`reopening` is for rights that change without it.

```rust
use bails::lifecycle::{EventInfo, PageInfo, PageListener, PageStart};
use bails::{Error, Result};

/// Only the owner may see a customer's page, and act on it.
struct Owners;

impl PageListener for Owners {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        match page.params::<CustomerPage>() {
            Some(params) if !may_see(page.extension::<User>(), params.id) => Err(Error::forbidden("not yours")),
            _ => Ok(()),
        }
    }

    fn reopening(&self, page: &PageInfo<'_>) -> Result<()> {
        match page.state::<CustomerPage>() {
            Some(state) if !may_see(page.extension::<User>(), state.id) => Err(Error::forbidden("not yours")),
            _ => Ok(()),
        }
    }

    fn handling(&self, page: &PageInfo<'_>, _event: &EventInfo<'_>) -> Result<()> {
        self.reopening(page)
    }
}
```

| Wicket | Bails |
|---|---|
| `IAuthorizationStrategy.isInstantiationAuthorized`, `IComponentInstantiationListener` on pages | `making`, before `init`; it may refuse |
| `isActionAuthorized`, `IRequestListener.canCallListener` | `handling`, before the handler or the resource; it may refuse |
| `isActionAuthorized(RENDER)` of a page rendered again | `reopening`, before a stored version shows again; it may refuse |
| `onInitialize`, `onConfigure` of a page | `made`, after `init` and `load` |
| `PageExpiredException` | `expired`, then the "page expired" page, or the page started again with `ExpiredPages::Recreate` (#184) |
| None | `loaded`, `event_handled` with whether the state changed, `saved`, `render_started` and `render_finished` |

A listener sees a page's state only for a page type it names, `page.state::<CustomerPage>()`, and a page's
parameters likewise; for any other page, `None`.

## Authorization: `IAuthorizationStrategy`, wicket-auth-roles and the sign-in page

Wicket keeps authorization in one place: an `IAuthorizationStrategy` asked whether a page may be made
(`isInstantiationAuthorized`) and whether a component may render or take events (`isActionAuthorized`), and with
wicket-auth-roles, `@AuthorizeInstantiation("ADMIN")` on a page, `@AuthorizeAction` on a component and a sign-in page
that sends the user back where they were going. Bails has the same three parts (#160), in
[`bails::access`](../crates/bails/src/access.rs):

- A page says what it needs with `DataPage::access`, given its parameters when Bails has them, and a mounted resource
  with `Resource::access`.
- The application's rule, `AppBuilder::access_rule`, an `AccessRule`, is asked after them for every page and every
  mounted resource, and for every component that needs something, `.needs(Role::Admin)`.
- `AppBuilder::sign_in_page::<SignInPage>(())` is where an anonymous visitor goes, and its handler sends them on with
  `cx.continue_to_destination()`, as the intercepts do (#270).

Each answers an `Access`: `Allow`, `SignIn` or `Deny`. `SignIn` means nobody is signed in and signing in could allow
the request; `Deny` means someone is signed in and lacks the right, or nobody may have it. `Access::for_user` keeps to
that: `SignIn` for an anonymous visitor, else `Allow` or `Deny`. The page's own answer comes first, then the rule's;
a `Deny` wins over a `SignIn`, so a user who signed in and lacks the right gets `403`, and is not sent to sign in
again. Roles are not Bails' type: the rule reads the application's own session data.

```rust
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    user: Option<u64>,
    roles: Vec<Role>,
}

/// The pages under `/admin` need an administrator, and so do the components that say so.
struct Roles;

impl AccessRule for Roles {
    type Need = Role;

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        if !cx.route().starts_with("/admin") {
            return Access::Allow;
        }
        let Ok(visit) = cx.session::<Visit>() else {
            return Access::Deny;
        };
        Access::for_user(visit.user.is_some(), || visit.roles.contains(&Role::Admin))
    }

    fn component(&self, need: &Role, cx: &AccessContext<'_>) -> Shown {
        match cx.session::<Visit>() {
            Ok(visit) if visit.roles.contains(need) => Shown::Visible,
            _ => Shown::Hidden,
        }
    }
}

impl DataPage for OrderPage {
    // …
    /// An order is its owner's alone: asked on every request, with the order of the stored state.
    fn access(params: Option<&OrderId>, cx: &AccessContext<'_>) -> Access {
        let (Some(order), Ok(visit)) = (params, cx.session::<Visit>()) else {
            return Access::Deny;
        };
        Access::for_user(visit.user.is_some(), || visit.user == Some(owner_of(order.id)))
    }

    fn params(order: &Order) -> Option<OrderId> {
        Some(OrderId { id: order.id })
    }
}

let delete = Link::new(|order: &mut Loaded<Order, Lines>, cx| { /* … */ }).needs(Role::Admin);

let app = App::builder()
    .session::<Visit>()
    .access_rule(Roles)
    .sign_in_page::<SignInPage>(())
    .build();
```

Where Wicket asks the strategy when a page is made, Bails asks on every request for the page, before anything of it
runs: a fresh visit before `init`; a version shown again, an event and a component's resource before `load`, and
before the event's component is looked for. So a right taken away takes effect on the next request, Ajax ones too, and
a page made while the user had it shows and does nothing once it is gone. The page's own access is given the URL's
parameters on a fresh visit, and on the other requests those its stored state gives (`DataPage::params`), never the
URL's, which the browser can change while it keeps the state token; a page whose state gives none checks its object
in `load`, which runs on every request, as Wicket's pages check in `onConfigure`.

| Wicket | Bails |
|---|---|
| `IAuthorizationStrategy.isInstantiationAuthorized` for pages | `DataPage::access`, then `AccessRule::page`, on every request for the page |
| `isActionAuthorized(RENDER)`, `isActionAuthorized(ENABLE)`, `@AuthorizeAction` | `ComponentExt::needs`, which `AccessRule::component` answers `Visible`, `Disabled` or `Hidden` |
| `isResourceAuthorized`, `@AuthorizeResource` | `Resource::access`, then `AccessRule::resource`, before the body is read |
| `@AuthorizeInstantiation` on a page | `DataPage::access`, or the rule by `cx.is::<P>()` or `cx.route()` |
| `AuthenticatedWebApplication.getSignInPageClass()`, `restartResponseAtSignInPage()` | `AppBuilder::sign_in_page`, which a `SignIn` goes to |
| `IUnauthorizedComponentInstantiationListener`, `AccessDeniedPage` | `Deny` answers `403` with the forbidden error page, `AppBuilder::error_pages`; `RequestListener::map_failure` may answer otherwise |
| `continueToOriginalDestination()` | `cx.continue_to_destination()`, after `cx.renew_session()` (#28) |
| `Roles`, `MetaDataRoleAuthorizationStrategy` | None: the rule reads the application's own session data |

A `Deny` answers the same `403` whichever side refused, naming neither the page nor the need. A `SignIn` for a
resource sends the browser's navigation to the sign-in page and refuses a script's `fetch` with `403`; without a sign-in
page, and on the sign-in page itself, a `SignIn` is a `403` too, so there is never a loop. The answers for the
components are kept for one request, never in the page's state or the session. Bails' assets are public, as Wicket's
package resources are unless an application guards them. The page's rule is asked too for the connection that brings a
page its pushes, as it opens and at each heartbeat, and a refusal ends it, so a right taken away stops what is pushed
to a page left open (#297); `Pusher::end_session` closes a session's connections at once. A push that arrives in
between is not asked about, so what depends on the user's rights goes by `Push::fire_of`, whose event is asked.

The page listeners' guards (#181) stay, and run after the access: for what is no matter of rights, as a page that is
closed for maintenance.

## Sessions and the application: `ISessionListener` and `IApplicationListener`

Wicket's `ISessionListener` hears a session created, `onCreated`, and its end, `onUnbound` with the session's id;
`IApplicationListener` hears the application initialized, `onAfterInitialized`, and about to be destroyed,
`onBeforeDestroyed`. Bails' `SessionListener` and `ApplicationListener` (#181) do so, each method with a default that
does nothing, added with `AppBuilder::session_listener` and `AppBuilder::application_listener`:

```rust
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use bails::lifecycle::{SessionEnd, SessionEvent, SessionListener};

/// How many sessions the store keeps.
#[derive(Clone, Default)]
struct Live(Arc<AtomicI64>);

impl SessionListener for Live {
    fn created(&self, _session: &SessionEvent<'_>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    fn ended(&self, session: &SessionEvent<'_>, end: SessionEnd) {
        self.0.fetch_sub(1, Ordering::Relaxed);
        tracing::info!(session = %session.key(), ?end, "session ended");
    }
}

let app = App::builder().session_listener(Live::default()).build();
```

| Wicket | Bails |
|---|---|
| `ISessionListener.onCreated` | `created`, once the store keeps the session: a visitor who keeps nothing in it is never told of |
| None | `renewed`, when a login gives a kept session a new id, and `language_changed` |
| `ISessionListener.onUnbound(sessionId)` | `ended`, with the session's key, never its id, and a `SessionEnd`: `Logout`, `Expired`, `Evicted`, `Revoked` or `Unreadable` |
| `IApplicationListener.onAfterInitialized` | `started`, at the end of `AppBuilder::build` |
| `IApplicationListener.onBeforeDestroyed` | `stopping`, run once by `App::stop().await`, each within `AppBuilder::stop_timeout` |

- A session ends once, on one of the servers that share its store: a logout in the request that takes its record from
  the store (`SessionStore::take`), and a session that ended on its own in the sweep that takes it
  (`SessionStore::take_expired`), which `bails-axum` runs every `AppBuilder::session_sweep` when the application has
  session listeners. The memory, SQL and Redis stores tell of every end; a `SealedSessionStore` keeps the session in
  the browser, so it tells of a logout, but not of a cookie that expired or that the browser dropped.
- A session that ended stays ended (#1660): a request that found it before, and is answered after, keeps nothing of what
  it did to it, on any of the servers. A store of your own writes `SessionStore::replace` for it.
- The session listeners are not `async`, and run in the request that did what they hear, once the session was
  written; what takes time goes to a task of its own. A listener's panic is caught and logged, and the others still
  hear; `stopping` past its timeout is logged and left, so a server never hangs as it stops.
- With `bails-axum`, call `app.stop().await` once Axum's graceful shutdown returned.

## Forms, validators and feedback

A Wicket form, its fields, a validator, and an Ajax button whose `onSubmit` and `onError` say what to re-render:

```java
Form<Draft> form = new Form<>("form", new CompoundPropertyModel<>(draft));
form.add(new RequiredTextField<String>("name").add(StringValidator.maximumLength(NAME_LENGTH)));
form.add(new TextArea<String>("message").setRequired(true).add(StringValidator.maximumLength(MESSAGE_LENGTH)));
form.add(new AjaxButton("sign") {
    @Override
    protected void onSubmit(AjaxRequestTarget target) {
        guestbook.add(draft.getName(), draft.getMessage());
        success(getString("thanks", Model.of(draft)));
        target.add(feedback, getForm(), book);
    }
});
```

The same in Bails. The processing is Wicket's, in Wicket's order: required, convert, validate each field, then the
form's validators, then write the values into the state; on a failure the state is left as it was, each error is its
field's message, and the fields show again what was typed.

```rust
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            // …
            form: Form::new(guestbook_view::Form {
                name: TextField::new(InState(lens!(Browsing => draft.name)))
                    .required()
                    .validator(Length::max(NAME_LENGTH)),
                message: TextArea::new(InState(lens!(Browsing => draft.message)))
                    .required()
                    .validator(Length::max(MESSAGE_LENGTH)),
                sign: Button::new(sign),
            })
            .on("submit", |_page: &mut View, cx| {
                cx.add(&FEEDBACK);
                cx.add(&FORM);
                cx.add(&BOOK);
            })
            .handle(FORM),
```

```rust
fn sign(page: &mut View, cx: &mut EventContext<'_>) {
    // …
    if let Ok(thanks) = cx.text_with("thanks", &Args::new().with("name", name)) {
        cx.success(thanks);
    }
}
```

From [`examples/guestbook/src/lib.rs`](../examples/guestbook/src/lib.rs). `InState` points a lens of the state into
a `DataPage`'s `Loaded`.

- `IFormValidator` is `Form::validator`, which sees the state with every field's input written into it; its error
  can name the field it is about:

  ```rust
  let to = Handle::new();
  // Among the children: to: TextField::new(lens!(Trip => to)).handle(to)
  Form::new(children).validator(move |trip: &Trip| {
      if trip.to < trip.from {
          Err(ValidationError::new("before-the-start").at(&to))
      } else {
          Ok(())
      }
  })
  ```

  From the documentation of `Form::validator`, [`crates/bails/src/form/mod.rs`](../crates/bails/src/form/mod.rs).
  The handle stands for the `FormComponent` an `IFormValidator` holds (#1375); the field's path from the form,
  `at("to")`, names it too. `EqualInputValidator(email, repeat)` is
  `Equal::new(lens!(Signup => email), lens!(Signup => repeat), &repeat).other(&email)`.
- `onError(AjaxRequestTarget)` is `Form::on_error`, whose handler adds what shows the errors. Without one, a refused
  Ajax submit loads the page's new version whole, with the messages.
- `Button.setDefaultFormProcessing(false)`, for Cancel, is `Button::skip_validation()`.
- `IConverter` is the `Convert` trait of the field's type: `String`, integers, floats, `rust_decimal::Decimal`,
  `chrono`'s dates and times, and `Option`s of them, or a type of the application's own. A field reads the text of
  HTML's inputs, `1234.5` and `2026-12-31`, whatever the language; `TextField::localized()` reads and writes it in the
  request's locale, as Wicket's converters do in the session's ([below](#converters-in-the-locale)).
- The validators are `Length`, `Range` and `Pattern`, and any closure that checks a value.
- A Wicket field takes input of any length unless a validator says otherwise; a Bails `TextField` takes at most 4 096
  characters and a `TextArea` 16 384, unless `.max_length(n)` says another number, refuses longer input with
  `too-long` before converting it, and writes the number as the element's `maxlength`. A refused form keeps its
  fields' input in the page's state, whose size has a limit, so it keeps only as much as fits, and the fields that
  drop theirs show empty with a message (#379): see Input size in the [`form`](../crates/bails/src/form/mod.rs)
  module.
- `AjaxFormComponentUpdatingBehavior` is `on_update`: the field converts, checks and writes its input before the
  handler runs, and `on_update_error` is its `onError`:

  ```rust
  let (total, feedback) = (Handle::new(), Handle::new()); // of the total's label and the feedback panel
  let quantity = TextField::new(lens!(Order => quantity))
      .on_update("change", move |_: &mut Order, cx| cx.add(&total))
      .on_update_error(move |_: &mut Order, cx| {
          cx.add_self();
          cx.add(&feedback);
      });
  ```

  From the documentation of `ComponentExt::on_update`, [`crates/bails/src/components.rs`](../crates/bails/src/components.rs).
- `OnChangeAjaxBehavior` is `on_change`, `on_update` of `input`: on a control one types into it waits until the user
  stopped typing for 300 ms, as Wicket's throttling does, and an `ajax_attributes("input", …)` of the field changes
  that (#186).
- `AjaxFormValidatingBehavior` is `Form::validating(handler)`: the form checks every field, and its validators, as the
  user types, once they stopped for 300 ms, and writes nothing to the state, as Wicket's writes no model. Its handler
  adds what shows the messages, the feedback panel and the fields; the fields keep what was typed, and a submit takes
  it. A file field is checked by the submit alone (#186).
- `RadioChoice` and `CheckBoxMultipleChoice` have their names, and a `ChoiceRenderer` as `DropDownChoice`'s; the second
  takes any collection, a `Vec` or a `BTreeSet`. Each choice is an `<input>` with its `<label for>`, in a `<span
  class="bails-choice">`, in the group's element, a `<div>`, a `<fieldset>` or a `<span>`. An `on_update` of the group
  is `AjaxFormChoiceComponentUpdatingBehavior`: its event brings every box of the group that is checked (#211).
- `RadioGroup` and `CheckGroup` are for inputs placed freely: their `Radio`s and `Check`s sit anywhere inside the
  group's element, also in the rows of a `ListView` or a data view, beside other fields. A `CheckGroup` takes a
  collection, and drops a value that no check box shows, as one of another page of a table, as Wicket does.
  `on_update` and `on_change` on the group take its whole value. `CheckGroupSelector` is the
  check box that checks them all, `CheckGroupSelector::new()` inside the group, `of("mails")` beside it (#946, #1004).
- `FormComponentPanel` is `FieldPanel::new(lens, view, split, join)`: the fields of `view` write into parts of their
  own, `split` makes the parts of the value, as `onBeforeRender` fills the inner fields, and `join` makes the value of
  the parts, as `convertInput`, or says why not. `required`, validators, labels, `on_update` and `on_change` are the
  panel's, as of any field (#948).
- `Form#setDefaultButton(save)` is `Form::default_button(&save)`, with the button's handle (#1375), or its
  path from the form. Rendering fails when the form has no such button, or it is
  hidden, disabled or a button of a form inside it (#947).
- `new SubmitLink("save", form)`, a button outside its form, is `Button::new(…).submits(&form)`, with the form's handle
  (#1375) or its path from the page's root, and `AjaxFormSubmitBehavior(form, "change")` is
  `.submit_form_on(&form, "change", …)`.
- `ComponentFeedbackPanel(id, field)` is `FeedbackPanel::of(&field)`, and a `ContainerFeedbackMessageFilter(form)`
  `FeedbackPanel::within(&form)`, with the handle of the component, wherever it is, or its path from the panel's parent,
  `of("field")` (#1375).
- `IFeedbackMessageFilter` is `FeedbackPanel`'s `at_least(Level::Warning)`, `only(Level::Error)` and
  `matching(|message| …)`, which combine with the panel's scope, `of` or `within`; `bails::form::MessageFilter` is the
  same choice for `antilia-widgets`' notifications (#942). `FencedFeedbackPanel` is
  `FeedbackPanel::within(&form).fenced()`: it leaves out what a visible panel of a narrower scope inside its own
  shows, in an Ajax answer only if that answer renders that panel too (#949).

The messages are texts looked up as Wicket's are: `form-name-required`, then `required`, as Wicket tries
`form.name.Required`, then `Required`. A form inside a form renders as a `<div>` in the outer `<form>`, as in Wicket,
and its buttons submit it alone ([#142](https://github.com/reiern70/bails/issues/142)). A submit of the outer form
processes the forms inside it too, as Wicket's does ([#163](https://github.com/reiern70/bails/issues/163)): their
fields are checked with the outer form's, a failure in any of them refuses the whole submit and runs the `on_error`
handlers of the forms that hold one, and once nothing failed the forms' `on_submit` handlers run after the button's,
the innermost first. A form whose `wantSubmitOnParentFormSubmit()` is `false` is an independent one, which only its own
buttons submit:

```rust
// A search box in the person's form: «Save» leaves it alone.
Form::new(children).independent()
```

From the documentation of `Form::independent`, [`crates/bails/src/form/mod.rs`](../crates/bails/src/form/mod.rs).

## Files: `FileUploadField`, `MultiFileUploadField` and `UploadProgressBar`

A `FileUploadField` is a `FileField`, and a `MultiFileUploadField` a `FilesField`
([#177](https://github.com/reiern70/bails/issues/177)): an `<input type="file">` whose value in the state is an
`UploadedFile`, or a `Vec` of them, which the handler reads or persists where the application keeps its files, as
`FileUpload.writeTo`. What Wicket checks after the request came, with `Form.setMaxSize` and `setFileMaxSize`, Bails
checks as the bytes come: the limits of each field travel signed with its control, so a file too large, one too many,
or one whose first bytes show a kind the field does not take is its field's error before the rest of it is written
anywhere. The files wait in memory while they are small, else in a private temporary directory, and whatever the
handler does not persist is deleted when the request ends, however it ends.

```rust
let photo = FileField::new(lens!(Claim => photo))
    .required()
    .max_size(5 * 1024 * 1024)
    .types(&[FileType::Jpeg, FileType::Png]);
let attachments = FilesField::new(lens!(Claim => attachments))
    .max_files(5)
    .max_total(20 * 1024 * 1024);
```

From the documentation of `bails::form`, [`crates/bails/src/form/mod.rs`](../crates/bails/src/form/mod.rs).

A limit that is a setting of the application's is read from the page's state, with
`.max_size_of(|claim: &Claim| claim.settings.largest)` and `FilesField::max_total_of`
([#1845](https://github.com/reiern70/bails/issues/1845)).

An `UploadProgressBar` is an `UploadProgress` on a `<progress>` inside the form. Wicket's bar asks the server, again
and again, how much of the files came; Bails' client knows how much it sent, and fills the bar as the bytes go, with no
resource to mount. It tells the page's scripts too, as the topic `/ajax/call/progress` and the `progress` of their Ajax
call listeners, a Bails addition ([The Ajax protocol](ajax-protocol.md)). Without JavaScript, the form posts its files
all the same, and the browser shows how the request goes.

Which to use: these fields send their files whole, with the form, and need nothing but Bails; a photo, a few
documents. `antilia-widgets`' `UploadField`, the resumable uploader of Advanced Widgets, sends them in pieces before
the form is submitted, which pause, resume and go on where they stopped after a broken connection, even from a page
loaded again; large files, or users on a poor connection. The [`claims`](../examples/claims/) example has the first,
the [`album`](../examples/album/) the second.

## Ajax: links, behaviors and `AjaxRequestTarget`

In Wicket, an `AjaxLink`'s `onClick` gets an `AjaxRequestTarget` and adds the components to re-render, each with
`setOutputMarkupId(true)`:

```java
Label greeting = new Label("greeting", () -> greet(name, times));
add(greeting.setOutputMarkupId(true));
add(new AjaxFallbackLink<Void>("more") {
    @Override
    public void onClick(Optional<AjaxRequestTarget> target) {
        times = Math.min(times + 1, 10);
        target.ifPresent(t -> t.add(greeting));
    }
});
```

In Bails there is one `Link`, which is an `AjaxFallbackLink`: its handler changes the state and adds the components to
update, each by its `Handle`, to the `EventContext`. With the JavaScript client the answer brings those components
alone; without it, the browser loads the page's new version whole.

```rust
fn view() -> Box<dyn Component<Greeting>> {
    let hello = Handle::new();
    Box::new(HelloView {
        greeting: Label::new(|greeting: &Greeting| greet(&greeting.name, greeting.times)).handle(hello),
        more: Link::new(move |greeting: &mut Greeting, cx| {
            greeting.times = (greeting.times + 1).min(10);
            cx.add(&hello);
        }),
    })
}
```

From [`crates/bails-axum/examples/hello.rs`](../crates/bails-axum/examples/hello.rs).

- `setOutputMarkupId(true)` is `.handle(handle)`, or `.with_markup_id()` for one a handler names without a handle, by
  `add_self`, `add_child`, `add_beside` or `add_path`, on each component a handler adds or focuses
  ([#140](https://github.com/reiern70/bails/issues/140)): a page writes only the ids it needs. Forms and fields,
  `FeedbackPanel`s, data tables, components with `.with_placeholder()` and those that render themselves again carry
  theirs without it. A handler that adds a component without an id fails in development, with an error that names it,
  as Wicket's `AjaxRequestTarget` refuses one in every mode; in production, the component around it that has one is
  updated in its place, and the server logs a warning.
- `setOutputMarkupPlaceholderTag(true)`, for a component an Ajax answer may show, is `.with_placeholder()`.
- `target.add(component)`, with the component's object, is `cx.add(&handle)` (#1373): `let count = Handle::new();`,
  `.handle(count)` on the component, which also writes its markup id. Moving or renaming the component breaks nothing.
  Of several components that carry a handle, as a panel used twice, those nearest to the one whose event runs are
  updated. `target.add(this)` is `cx.add_self()`, and `target.add(getPage())` is `cx.add_page()`. `cx.add` takes no path
  (#1784): `cx.add_path("panel:count")` does, for the few places that have nothing else, as
  [which component a handler names](updates.md#which-component-a-handler-names) says.
  A handle that nothing in the page carries fails the event too. An update of a component inside a closed `Dialog` is
  left out when the answer updates the dialog as well, and fails the event when it does not, as by its path.
  `current::target()`, the `RequestCycle`'s `AjaxRequestTarget` in a service, updates and focuses by a handle too, and
  `cx.insert_inside(&list, "rows:12", None, None)` puts a new row into the list that carries one (#1524).
  Whatever else takes a component in Wicket takes a handle in place of a path or an element's id: the functions of
  `antilia-widgets`, `state.edit.open(cx, &dialog)`, `table::reload(cx, &people)`, `tree::update_node(cx, &files, key)`
  (#1377), and a call of the page's script for the component's element, `cx.call_on(&chart, "redraw", |id| …)`, as
  `target.appendJavaScript` with `component.getMarkupId()` in it. A component that renders finds another's path and id
  with `cx.path_of(&handle)` and `cx.id_of(&handle)`, as `getPageRelativePath()` and `getMarkupId()`.
- `target.add(component)` sends the component's whole element, as in Wicket, but the client does not replace the
  element as `Wicket.DOM.replace` does: it morphs it, keeping the nodes that stay, so the focus, the caret, what the
  user typed, the scroll positions and the listeners of the page's scripts survive, and the update's scripts never run.
  [How an Ajax answer updates the page](updates.md) says what an update keeps and what it does not, and compares it
  with Wicket's replacement.
- `AjaxEventBehavior("change")` is `.on("change", |state, cx| …)` on any component, for any event the browser or a
  script sends to its element, as `click`, `toggle`, `drop` (#1605) or a library's `shown.bs.modal` (#1632). Frequent ones, as `scroll`, come at most once
  each 200 ms, unless the component gives them a throttle of its own. Several events,
  `AjaxEventBehavior("click keyup")`, are `.on("click keyup", …)`, and `cx.event()` tells which came. `cx.key()` gives a
  key event's key and the modifiers held (#1857).
- A behavior's `updateAjaxAttributes(attributes)` is `.ajax_attributes("input", AjaxAttributes::new()…)` on the
  component, for its own events or a behavior's (#186): a channel (`Channel::drop("search")`), a throttle or a debounce
  (`.debounce(Duration::from_millis(300))`), `prevent_default()`, the event's propagation, a request timeout and a
  child selector, whose child's id the handler reads with `cx.child()`. Extra parameters are `.param("row", "7")`,
  dynamic ones `.dynamic_params("zone")`, the name of a function the page's script registered with
  `Bails.parameters("zone", fn)`, never script in the attribute; the handler reads them typed, `cx.param::<u32>("row")`,
  and a value that is no `u32` is a bad request it passes to `cx.fail(error)`, as Wicket's
  `AbortWithHttpErrorCodeException`. An `AjaxIndicatorAppender` is `.indicator("saving")`, the id of an element
  rendered `hidden`, or `.indicator(&saving)`, the handle of its component (#1377), shown in place of the veil while the
  call is on its way. The application's
  `AjaxRequestTarget.IListener.updateAjaxAttributes` is `AjaxRequestListener::update_ajax_attributes`. Unlike Wicket's,
  a page's channels share one queue, so no two calls of a page go at once; there is no `GET` for events, nor
  synchronous calls, nor a data type: [the protocol's table](ajax-protocol.md#wicket--bails) says why.
- `AbstractAjaxTimerBehavior` is `.on_timer(Timer::every(Duration::from_secs(5)), |state, cx| …)`, and
  `AjaxSelfUpdatingTimerBehavior` is `.self_updating(Timer::every(…))` (#186). Its `stop(target)` is
  `Timer::when(|state| …)`: the element has the timer while it gives `true`, so the handler that makes it `false` and
  adds the component stops it. Each tick waits for the last one's answer, shows no veil, and waits while the browser
  hides the page; none is shorter than 100 ms.
- `target.focusComponent(c)` is `cx.focus(&handle)`; `getLastFocusedElementId()` is
  `cx.focused()` (#1164).
- `target.appendJavaScript("…")` and `prependJavaScript("…")` have no equivalent that takes a string, on purpose: the
  server never sends code, so pages keep a strict Content Security Policy. `cx.call("name", args)` calls a function
  the page's own script registered with `Bails.register(name, fn)` ([the client](ajax-protocol.md#the-client)) once
  the answer is applied, and `cx.prepend_call("name", args)` before its updates, while the elements they replace are
  still in the page (#186). `suspendCall()` is a promise the function returns, which the updates wait for (#1604).
- `AjaxClientInfoBehavior` is `.on_client_info(|state, cx| …)` (#186): the page sends what the browser tells of
  itself once it shows the element, and the session keeps it, a `ClientInfo`, which `cx.client_info()` reads in any
  handler and `PageContext::client_info()` as a page starts or renders: the time zone, the languages, the screen and
  the window, the pixel ratio, the colour scheme, reduced motion and touch, each checked and bounded, since a script
  can send anything. The user agent is the request's header; there is no `BrowserInfoPage`.
- Wicket's application-wide Ajax listeners (`getAjaxRequestTargetListeners()`, each an
  `AjaxRequestTarget.IListener`) are the application's `AjaxRequestListener`s, with `on_before_respond` and
  `on_after_respond`; a closure is one:

  ```rust
  // Each page gives it to its own panel, wherever it has one: `FeedbackPanel::new().handle(FEEDBACK)` (#1374).
  static FEEDBACK: Handle = Handle::new();

  let app = App::builder()
      // Every answer that updates a page also updates its feedback panel, on the pages that have one.
      .ajax_request_listener(|cx: &mut AjaxAnswerContext<'_>| cx.add(&FEEDBACK))
      .build();
  ```

  From the documentation of [`crates/bails/src/listener.rs`](../crates/bails/src/listener.rs).
- The browser's global Ajax topics keep Wicket's names and strings: a page's script, loaded from a layout's
  `<bails:head>`, subscribes with `Bails.Event.subscribe(Bails.Event.Topic.AJAX_CALL_FAILURE, (event, attrs, error,
  status) => …)`, and `attrs` has Wicket's `u`, `e`, `c`, `f` and `ep`. An `AjaxCallListener` added in
  `updateAjaxAttributes` is a name the component gives its element, `.ajax_call_listener("confirm-delete")`, and the
  handlers a script registers under it, `Bails.ajaxCallListener('confirm-delete', { precondition: … })`: no
  JavaScript goes from the server. [The client's listeners](ajax-protocol.md#listeners) has the full table.
  To ask before a click goes, `antilia-widgets` needs no script: `.confirm(Question::new(|_: &State| "Delete it?"))` on
  a link or a button (#1858).

## Events between components: `send` and `onEvent`

In Wicket a component sends an event to others that it does not know: a panel saves a record and broadcasts it, and a
list elsewhere on the page, written by someone else, hears it in `onEvent` and adds itself to the
`AjaxRequestTarget`:

```java
// In the panel that saves.
send(getPage(), Broadcast.BREADTH, new ProductSaved(product, target));

// In the summary, anywhere on the page.
@Override
public void onEvent(IEvent<?> event) {
    if (event.getPayload() instanceof ProductSaved saved) {
        saved.target().add(this);
    }
}
```

In Bails a handler announces a value of a type of the application's, and a component listens for that type: the
payload comes typed, with no `instanceof` and no cast, and the listener's context is the one a handler gets, so it
changes the state and adds itself to the Ajax answer, which needs no target in the payload.

```rust
struct ProductSaved {
    name: String,
}

// In the panel that saves.
cx.announce(ProductSaved { name: product.name.clone() });

// The summary, anywhere on the page.
let summary = Container::new(page_view::Summary { last: Label::new(|shop: &Shop| shop.last.clone()) })
    .on_announce(|saved: &ProductSaved, shop: &mut Shop, cx| {
        shop.last = saved.name.clone();
        cx.add_self();
    });
```

The documentation of [`crates/bails/src/announce.rs`](../crates/bails/src/announce.rs) has a whole page that does it,
and says in which order the listeners hear and what they can do.

- `Broadcast` is `Reach`, given to `cx.announce_to(reach, payload)`; `cx.announce(payload)` is `Reach::Page`.
  `BREADTH` from the application is `Reach::Page`: the application's listeners, then every component, each before the
  components inside it. `DEPTH` from the page is `Reach::PageInnermostFirst`, the root last. `BUBBLE` is
  `Reach::Ancestors`, from the sender's parent up to the root and the application, without the sender itself. A
  broadcast from another sink is `Reach::Within(path)`, that component and those inside it, or `Reach::Descendants`,
  those inside the sender; `EXACT` is `Reach::Component(path)`. With a handle in place of the path, as Wicket takes the
  object, they are `Reach::WithinHandle(handle)` and `Reach::Handle(handle)` (#1374).
- `onEvent` of a component is `.on_announce::<T>(…)` on any component, one handler for each type, or
  `Component::on_announcement` in a component written by hand, which calls `announcement.hear::<T>(…)` for each type;
  its handler's `Err` fails the event. The page's `onEvent` is its root's listener, and the application's
  `AppBuilder::on_announce::<T>(…)`. A session's `onEvent` has no equivalent: a request's hooks are a
  [`RequestListener`](#the-request-cycle-irequestcyclelistener-and-iexceptionmapper), those of sessions are
  [#181](https://github.com/reiern70/bails/issues/181); code without a context reads the request and the session with
  [`bails::current`](#the-current-request-requestcycleget-sessionget-and-applicationget).
- The listeners hear in the same request, once the handler is done, before the state is kept; what they announce is
  heard after what the handler announced. Hidden and disabled components hear nothing, as they get no events, and an
  event takes at most 64 announcements, 8 deep, so listeners that announce one another in a loop fail it with an
  error rather than run for ever.
- Wicket's events reach the behaviors of a component too; in Bails what a component's decorations add,
  `.on_announce` among them, is the component's.
- Wicket broadcasts each Ajax request's `AjaxRequestTarget`, so a component that adds itself in `onEvent` repaints in
  every Ajax request, whatever sent it. Bails does it once the application asks (#1404), off by default so that an
  Ajax request walks no page to find the listeners: it announces an `AjaxAnswer` to the page, after the handler's own
  announcements, for each Ajax answer that updates components; an answer that loads the page anew repaints every
  component anyway.

  ```rust
  let count = Label::new(|cart: &Cart| cart.items.len())
      .with_markup_id()
      .on_announce(|_: &AjaxAnswer, _cart: &mut Cart, cx| cx.add_self());

  let app = App::builder().announce_ajax_answers(true).build();
  ```

  From the documentation of [`crates/bails/src/announce.rs`](../crates/bails/src/announce.rs).

## Walking the components: `visitChildren` and `IVisitor`

In Wicket a handler walks the components below one, by class, to update some of them:

```java
add(new AjaxLink<Void>("clear") {
    @Override
    public void onClick(AjaxRequestTarget target) {
        form.setModelObject(new Order());
        form.visitChildren(FormComponent.class, (field, visit) -> target.add(field));
    }
});
```

In Bails the handler names where the visit starts by a handle, and the visitor says what it wants of each
component it is called with (#1378):

```rust
let form = Handle::new();
Box::new(OrderView {
    order: Form::new(order_view::Order {
        name: TextField::new(lens!(Order => name)),
        city: TextField::new(lens!(Order => city)),
        note: Label::new(|order: &Order| order.city.clone()),
    })
    .handle(form),
    clear: Link::new(move |order: &mut Order, cx| {
        *order = Order::default();
        // Every field of the form, whatever it holds, and nothing else of it.
        cx.visit_children(&form, |found, visit| {
            if found.is_field() {
                visit.add();
            }
        });
    }),
})
```

From the documentation of [`crates/bails/src/visit.rs`](../crates/bails/src/visit.rs).

- The class is asked of what is found: `found.is::<AddressPanel>()`, a type without its parameters, as Java's are
  erased; `found.is_field()` is `FormComponent.class`, and `found.carries(&handle)` finds one component.
- `visit.dontGoDeeper()` is `visit.skip_children()`; `visit.stop()` is the same, and what `stop(result)` gives back, a
  visitor keeps in a variable of its own.
- `target.add(component)` in the visitor is `visit.add()`, of the component found; `visit.focus()` focuses it, and
  `visit.call(name, args)` calls a function of the page's scripts.
- A handler's visitor runs once the handler is done, on the components of the state it left, as the Ajax answer is
  made; so it gives nothing back to the handler, and does not run when the browser loads the page anew.
  `bails::visit_children` visits at once, with a component at hand: in the render of one that wraps others, or in a
  test.
- It sees hidden components too, as Wicket's; `found.is_visible()` is `isVisibleInHierarchy()`, and
  `found.is_enabled()` is `isEnabledInHierarchy()`, but `false` for a hidden one.
- It changes no component, as `field.add(behavior)` does: what every field of a form does is added where the fields are
  built, by a function that makes each, and what every component of the application has on its tag is a
  [`ComponentListener`](#rendering-ioncomponenttaglistener-and-the-listeners-of-a-components-render)'s.
- To tell components of something, rather than find them, announce it:
  [Events between components](#events-between-components-send-and-onevent).

## Markup inheritance

`<wicket:extend>` and `<wicket:child>` are `<bails:extend layout="layout.html">` and `<bails:child/>`, merged by the
macro at compile time rather than through a class hierarchy; the layout's components are a typed field of the page's
struct, and their paths stay at the page's level, as in Wicket:

```html
<!-- src/orders.html -->
<html><body>
<bails:extend layout="layout.html">
<h1 bails:id="heading">Orders</h1>
<ul><li bails:id="rows"><span bails:id="number">A-1001</span></li></ul>
</bails:extend>
</body></html>
```

[Layouts](layouts.md) shows it whole, beside composition, and says when to use which.

## Header contributions

A Wicket component contributes to the page's `<head>` in `renderHead`, with resources packaged next to its class:

```java
@Override
public void renderHead(IHeaderResponse response) {
    response.render(CssHeaderItem.forReference(new CssResourceReference(Chart.class, "chart.css")));
    response.render(JavaScriptHeaderItem.forReference(new JavaScriptResourceReference(Chart.class, "chart.js")));
}
```

A Bails component does it in `Component::head`; each URL is written once, and an Ajax answer that brings the
component brings its items, which the client loads before it applies the answer:

```rust
fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
    head.style("/assets/chart-5d41402a.css");
    head.script("/assets/chart-9e107d9d.js");
    Ok(())
}
```

From the documentation of [`crates/bails/src/head/mod.rs`](../crates/bails/src/head/mod.rs).

A `PackageResourceReference` is an `Asset`: a file compiled into the binary, served under `/_bails/` at a URL with a
hash of its content, which browsers keep for a year. `asset!` makes one of a file next to the code, as a package
resource is next to its class (#255): it is named below the path of its module, and its content type is its
extension's. In `src/cart.rs` of the crate `shop`:

```rust
static STYLE: Asset = asset!("cart.css"); // src/cart.css, served as /_bails/shop/cart/cart-<hash>.css
static NAMED: Asset = Asset::new("shop/cart.css", "text/css; charset=utf-8", b".cart { display: grid }");
```

From the documentation of [`crates/bails/src/asset/mod.rs`](../crates/bails/src/asset/mod.rs).

A style sheet of `asset!`, or of a template's `bails:asset`, names its pictures and fonts relative to itself, and the
sheets it imports, as in Wicket's package with `CssUrlReplacer` (#1813):

```css
@import "base.css";

.cart {
    background: url(img/cart.svg);
}
```

Naming the sheet brings the files: they are compiled in, and the sheet is served with the hash of each in its URL, so a
changed picture is fetched again. A file that is not there does not compile. `Asset::new` serves a sheet as it is given.

The hash in the URL is Wicket's `FilenameWithVersionResourceCachingStrategy` with a content hash, always on: in
production it is the compiled content's, and the answer is kept for a year; in development, an asset of `asset!` is
read again when its file changes, and its URL has the hash of the file as it is now (see
[Development mode](#development-mode)).

Wicket's `ResourceBundles`, several files served as one, are a `Bundle`, added with `AppBuilder::bundle`: style sheets
Bails joins at startup, or a file the application's bundler made of its scripts, which stands for them. A component
that asks for any part gets the bundle, once; in development, the parts:

```rust
let app = App::builder()
    .bundle(Bundle::styles("shop/all.css", [&LOOK, &CART]))
    .bundle(Bundle::covering(&SHOP_JS, [&CART_JS, &CHECKOUT_JS]))
    .build();
```

Bails rewrites the relative `url()`s of the joined sheets, as Wicket's `CssUrlReplacer` does, refuses an `@import`,
and never joins scripts itself: ES modules cannot be glued. `AppBuilder::asset_integrity` gives the assets' items their
`integrity`. See [`crates/bails/src/asset/bundle.rs`](../crates/bails/src/asset/bundle.rs).

Wicket's minified resources and its JavaScript and CSS compressors (#323): in production, a component that asks for
`cart.js` gets `cart.min.js` when that file is next to it, as `setUseMinifiedResources` does, or what the
application's minifier makes of it, as a compressor:

```rust
let app = App::builder()
    .minifier(|_name: &str, content_type: &str, bytes: &[u8]| -> Result<Option<Vec<u8>>, BoxError> {
        my_minifier::minify(content_type, bytes) // a crate of the application's choice; `None` leaves the asset
    })
    .build();
```

Bails brings no minifier. The minifier runs once for each asset when the application is built, and an error stops the
build. Each form is served at the URL of its own content, with its own `integrity`; development serves the files as
written, and `AppBuilder::minifying` says otherwise. A `.min` file is the application's to keep in step with its
source. See [`crates/bails/src/asset/mod.rs`](../crates/bails/src/asset/mod.rs), "Minified".

`<wicket:head>` in a template is `<bails:head>`, where `<link rel="stylesheet" bails:asset="cart.css">` and
`<script type="module" bails:asset="cart.js"></script>` ask for the files next to the template, as a
`PackageResourceReference` of the panel's class: assets the macro compiles in, which every application serves and
development reads again (#255, see [Layouts](layouts.md)). Inline items, as `OnDomReadyHeaderItem` and
`JavaScriptHeaderItem.forScript`, have no equivalent, as the server sends no code: a script module registers its
functions, and `Bails.onNodeAdded` starts what an Ajax answer brings.

A picture in a `<wicket:link>` is `<img alt="Shop" bails:asset="logo.png">` (#1814): the file next to the template, or in
a folder below it, compiled in and served like those of the head, its URL with a hash and under the base path. It goes on
an `<img>`, a `<source>`, a `<video>`, whose poster is a `bails:asset-poster`, an `<audio>`, a `<track>` and an `<a>` to a
file such as a PDF, and on a `<link rel="icon">` or a `<link rel="preload">`. A file that is not there does not compile.
`logo.es.png` next to it is the picture of the pages in Spanish, as a template has its forms.

A style sheet the visitor chooses, such as a theme, gets a name, `HeadItem::style(url).named("theme")`: an Ajax answer
that brings another one of that name replaces the page's once it has loaded, and one that brings a `<meta>` the page has
gives it the new content (#1606).

What a Wicket application adds to every page with `getHeaderContributorListeners().add(…)`, a Bails application adds
with `AppBuilder::head`: a style sheet, a script, an icon or a `<meta>`, before the components' items or after them,
to every page or to those of a type or mounted under a path, and to their Ajax answers. A header response decorator,
which moves scripts to the end of the body or filters what components contribute, is a `HeadDecorator`, set with
`AppBuilder::head_decorator`; it sees the items of every page and of every Ajax answer:

```rust
let app = App::builder()
    .head(HeadItem::meta("theme-color", "#1f2a5c"))
    .head(GlobalHeadItem::new(HeadItem::style("/assets/admin-5d41402a.css")).under("/admin"))
    .head_decorator(|_cx: &HeadContext<'_>, head: &mut HeadItems| {
        for item in head.iter_mut().filter(|item| item.is_script() && item.is_classic()) {
            item.set_defer(true);
            item.set_body_end(true);
        }
    })
    .build();
```

Unlike Wicket's, an item is never inline code, and the decorator never sees the page's nonce, which the page adds to
each script and style sheet it writes; a script of a CDN takes `integrity` and `crossorigin`. The pages of the
application's `ErrorPages` get none of these items. See [`crates/bails/src/head/mod.rs`](../crates/bails/src/head/mod.rs).

## Resources

`mountResource` with an `IResource` is a `Resource`, mounted beside the pages, with typed parameters like a page's:

```rust
pub struct EntriesJson;

impl Resource for EntriesJson {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let guestbook = cx.extension::<Guestbook>().ok_or_else(no_guestbook)?;
        Ok(Answer::json(&guestbook.entries())?.download("guestbook.json"))
    }
}
```

From [`examples/guestbook/src/lib.rs`](../examples/guestbook/src/lib.rs), mounted with
`.mount_resource::<EntriesJson>("/entries.json")`.

An `Answer` takes an entity tag and answers a conditional `GET` with `304`. A resource of a component, which Wicket
writes as an `AbstractAjaxBehavior` with a callback URL (`IResourceListener`), answers from the page's state at a URL
the component writes into the page:

```rust
let orders = Container::empty().with_resource("rows", |_params, orders: &mut Orders, _cx| {
    Answer::json(&orders.ids)
});
```

From the documentation of `ComponentExt::with_resource`, [`crates/bails/src/components.rs`](../crates/bails/src/components.rs).

A resource that takes uploads, as the target of a JavaScript uploader, a drop zone or an API client, which Wicket
reads with a `MultipartServletWebRequest` or the servlet's input stream, streams its body
([`Resource::BODY`](../crates/bails/src/request_body.rs) `= ResourceBody::streamed().limit(…)`, or
`Component::resource_body` for a component's resource, #178): `ResourceContext::body_stream` gives its pieces as the
client sends them, and asks for the next only once the resource took the last, so a file of gigabytes never sits in
memory. Its limit counts the bytes as they come, and a `Content-Length` past it is refused before the body is read. As
`setMaxSize` does, but before anything of the body was read: the method, the resource's access and the application's
rule, and the request token in the `Bails-Token` header are checked first.

A `multipart/form-data` body, which Wicket parses with `MultipartServletWebRequest` and its `FileItem`s, is read with
`ResourceContext::multipart` ([`crates/bails/src/multipart.rs`](../crates/bails/src/multipart.rs)): its fields, and
its files as their bytes come, kept by Bails as `UploadedFile`s or given to the application's `FileParts`. Where
Wicket bounds the whole body (`setMaxSize`), each file (`setFileMaxSize`) and their number (`setFileCountMax`),
`MultipartLimits` bounds those and the parts, each field and the fields together, the headers of a part and the names
of the files: a file too large is refused alone, the others kept, and any other bound fails the body with no file
kept.

### Downloads by Ajax

Wicket's `AjaxDownloadBehavior` lets an Ajax handler hand the browser a file without leaving the page, and tells the
component how it went. In Bails the handler orders it with `cx.download`, of a component's resource or a mounted one,
and the component hears the outcome by Ajax (#179):

```rust
const CSV: ResourceName = ResourceName::new("csv");

let export = Handle::new();
// …
export: Link::new(move |_directory: &mut Directory, cx| {
    cx.download(Download::resource(&export, CSV))
        .expect("the export has its resource");
})
.handle(export)
.with_resource(CSV, |_params, directory: &mut Directory, _cx| {
    let people = found(directory.people.filter());
    Ok(Answer::bytes("text/csv; charset=utf-8", csv(&people)).download("people.csv"))
})
.on_downloaded(|directory: &mut Directory, cx| {
    let count = found(directory.people.filter()).len();
    directory.exported = Some(format!("Exported {count} people to people.csv."));
    cx.add(&EXPORTED);
})
.on_download_failed(|directory: &mut Directory, cx, failure| {
    directory.exported = Some(format!("The export failed: {}", failure.text()));
    cx.add(&EXPORTED);
}),
```

From [`examples/people/src/lib.rs`](../examples/people/src/lib.rs). `Download::resource` names the component by its
handle, or by its path, `"export"`, and the resource by a `ResourceName` declared once, or a string (#1376). The modes
are Wicket's: `DownloadMode::Blob`, the default, read whole and saved, never saved when it failed; `Frame`, for large
files, since a blob holds the veil and the Ajax queue until its last byte came; `NewWindow` and `SameWindow`, for a file
the browser shows. The URL the client fetches is good for one use, by the same session and page, for a minute, and never
reaches the history. Without the client, the event's answer is the file itself, saved as an attachment, and the browser
stays on the page; the component then hears nothing. The tester follows a download as the client does
(`tester.downloaded()`). The [protocol](ajax-protocol.md) has the details.

## `ListView` and `RepeatingView`

Wicket's `ListView` populates an item for each element of a list, at an index:

```java
add(new ListView<Entry>("entries", entries) {
    @Override
    protected void populateItem(ListItem<Entry> item) {
        item.add(new Label("name", item.getModel().map(Entry::name)));
        item.add(new Label("message", item.getModel().map(Entry::message)));
        // … an AjaxLink "remove"
    }
});
```

Bails' `ListView` takes the rows' keys and builds a row for each key. A row's path holds its key, not its index, so an
event finds its row however the list changed since it rendered (`book:entries:2:remove` is entry 2's):

```rust
                entries: ListView::new(
                    |page: &View| page.data().entries.iter().map(|entry| entry.id).collect::<Vec<_>>(),
                    |id: u64| book::Entries {
                        name: Label::new(move |page: &View| shown(page, id, |entry| entry.name.clone())),
                        message: Label::new(move |page: &View| shown(page, id, |entry| entry.message.clone())),
                        remove: Link::new(move |_page: &mut View, cx| {
                            // …
                            if let Some(guestbook) = cx.extension::<Guestbook>() {
                                guestbook.remove(id);
                            }
                            cx.add(&BOOK);
                        }),
                    },
                ),
```

From [`examples/guestbook/src/lib.rs`](../examples/guestbook/src/lib.rs). For a list in the state, `keys(lens)`
gives the keys of its `Keyed` items, and a lens by key reaches each one (`lens!(Order => lines[key].quantity)`).

`RepeatingView`, children of different types under keys of the code's choice:

```rust
fn actions(show_clear: bool) -> RepeatingView<Cart> {
    let mut actions = RepeatingView::new()
        .child("count", Label::new(|cart: &Cart| cart.items))
        .child("add", Link::new(|cart: &mut Cart, _| cart.items += 1));
    if show_clear {
        actions.push("clear", Link::new(|cart: &mut Cart, _| cart.items = 0));
    }
    actions
}
```

From the documentation of `RepeatingView`, [`crates/bails/src/components.rs`](../crates/bails/src/components.rs).

As in Wicket, a repeater writes no element of its own: an Ajax answer updates a `Container` around it.

## `DataTable`

Wicket's `DataTable`, `DefaultDataTable` and `AjaxFallbackDefaultDataTable`, with a `SortableDataProvider` and a
filter toolbar, are one `DataTable` in Bails, rendered on the server, its headers and navigator working by Ajax or
without the client:

```java
List<IColumn<Person, String>> columns = List.of(
        new PropertyColumn<>(Model.of("Name"), "name", "name"),
        new PropertyColumn<>(Model.of("City"), "city", "city"),
        new PropertyColumn<>(Model.of("Number"), "id"));
add(new AjaxFallbackDefaultDataTable<>("people", columns, new PeopleProvider(), 20));
```

```rust
        let people = DataTable::new(InState(lens!(Listing => people)), |page: &View| &page.data().people)
            .column(
                PropertyColumn::new("name", lens!(Person => name))
                    .sortable("name")
                    .filter(TextFilter::new(InState(lens!(Listing => people.filter))).label("search")),
            )
            .column(PropertyColumn::new("city", lens!(Person => city)).sortable("city"))
            .column(PropertyColumn::new("number", |person: &Person| person.id).class("number"))
            .column(
                LinkColumn::new("greet", |page: &mut View, person: &Person, cx| {
                    page.greeted = Some(person.name.clone());
                    cx.add(&GREETED);
                })
                .header("actions")
                .text("greet")
                .filter_buttons(),
            )
            .top_toolbars([Toolbar::Navigation, Toolbar::Headers, Toolbar::Filters])
            .bottom_toolbars([Toolbar::NoRecords, Toolbar::Navigation]);
```

From [`examples/people/src/server.rs`](../examples/people/src/server.rs).

The paging, the sort and the filter are kept in the page's state (a `TableState`); the rows are read for each request
by a `DataProvider` (`count`, `rows` for a page of them sorted and filtered, `row` for one by key), never
stored. The table writes Wicket's CSS classes (`navigator`, `headers`,
`wicket_orderUp`…), so a style sheet made for Wicket's table dresses it.

A column's filter is a `TextFilter`, a `ChoiceFilter` or a component of the application's (#1390). A `ChoiceFilter` is
the drop-down of `ChoiceFilteredPropertyColumn`, which applies itself as the user chooses, and `yes_or_no` one of an
`Option<bool>`:

```rust
let status = ChoiceFilter::new(DropDownChoice::optional(
    lens!(Shown => orders.filter.status),
    |_: &Shown| vec!["new".to_owned(), "sent".to_owned()],
))
.all("every-status");
let paid = ChoiceFilter::yes_or_no(lens!(Shown => orders.filter.paid));
```

From the documentation of [`crates/bails/src/table/column.rs`](../crates/bails/src/table/column.rs).

In markup of the page's own, a `DataView` repeats the rows, a `PagingNavigator` turns their pages and a `SortLink`
sorts them, with a `SortHeader` for the `<th>` around it (#1388): Wicket's `OrderByLink` and `OrderByBorder`, over the
same `TableState` as the table's headers. The link gives the key and the state it sorts, and a click updates the
component around the link, or around the cell:

```rust
let view = UsersView {
    by_name: SortHeader::new(users_view::ByName {
        link: SortLink::new(lens!(Shown => users), "name"),
    }),
};
```

From the documentation of [`crates/bails/src/table/sort.rs`](../crates/bails/src/table/sort.rs).

`antilia-widgets` has the data table of [Advanced Widgets](https://github.com/reiern70/advanced-widgets) too, drawn in
the browser from rows as JSON, as in `examples/people`: it sorts only by its columns' keys, as Bails' own table does,
so a provider gets no key the browser made up ([#151](https://github.com/reiern70/bails/issues/151)), and it keeps its
paging, sorting and filter in the same `TableState` ([#135](https://github.com/reiern70/bails/issues/135)).

## CRUD: a list with new, edit and delete

In Wicket a screen that lists records, searches, sorts and pages them, and creates, edits and deletes them in a
dialog is wired by hand: a `DataTable` and its provider, a column of links, a `ModalDialog` with a form panel, a
confirmation for the delete, the Ajax that refreshes the table after each, and a check that nobody saved the record
in the meantime:

```java
List<IColumn<Product, String>> columns = List.of(
        new PropertyColumn<>(Model.of("Name"), "name", "name"),
        new PropertyColumn<>(Model.of("Price"), "price", "price"),
        new AbstractColumn<>(Model.of("Actions")) {
            @Override
            public void populateItem(Item<ICellPopulator<Product>> cell, String id, IModel<Product> row) {
                cell.add(new EditDeletePanel(id, row, dialog, table));
            }
        });
table = new AjaxFallbackDefaultDataTable<>("products", columns, new ProductProvider(), 10);
add(table.setOutputMarkupId(true), dialog, new SearchForm("search", table));
add(new AjaxLink<Void>("new") {
    @Override
    public void onClick(AjaxRequestTarget target) {
        dialog.open(new ProductForm(ModalDialog.CONTENT_ID, Model.of(new Product()), table), target);
    }
});
// ProductForm saves, closes the dialog and adds the table to the target; EditDeletePanel opens the form,
// or a confirmation, for its row; the version check is the application's.
```

In Bails it is one panel of `antilia-widgets`, [`Crud`](crud.md), over [`CrudProvider`](../crates/bails/src/data/crud.rs):
a provider that also reads a record with its version and writes one at that version, in memory or in a table of
SQLite or PostgreSQL (`bails-sqlx`'s `SqlCrud`). The page's HTML writes the columns and the form's fields, and the
panel the rest:

```rust
        products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
            &page.data().products
        })
        .rows_per_page(PER_PAGE)
        .with_children(page_view::Products {
            columns: Columns::new(page_view::products::Columns {
                name: Column::new(fields!(Product: name)).sortable("name"),
                category: Column::new(fields!(Product: category)).sortable("category"),
                price: Column::new(fields!(Product: price)).sortable("price"),
                added: Column::new(fields!(Product: added)).sortable("added"),
            }),
            form: Container::new(page_view::products::Form {
                name: TextField::new(lens!(Product => name)).required(),
                price: TextField::new(lens!(Product => price)).required(),
                category: Dropdown::new(lens!(Product => category), categories)
                    .renderer((category_name, category_name))
                    .required(),
                added: DatePicker::new(lens!(Product => added)).required(),
            }),
        })
        .describe(|product: &Product| product.name.clone()),
```

From [`examples/showcase/src/crud.rs`](../examples/showcase/src/crud.rs), the products of a shop in SQLite, in English and
Spanish.

What Wicket leaves to the application, the panel does:

- **The version.** An edit is saved at the version it was read at; a record someone else saved since is not
  overwritten, and the dialog stays open and says so. A delete is at the version read too.
- **The keys.** The panel takes a key only from the rows its page loaded, as Wicket's row models hold their rows; a
  key the browser made up, of another page, or of a record the user may not see gets the same warning, and the list
  loaded again. The table sorts only by its columns' keys (#151).
- **Without JavaScript.** Bails' own table shows the same rows, its actions links, the dialogs forms the browser
  posts: as an `AjaxFallbackLink` falls back to a full request.
- **The state.** The page keeps the table's page, sort and search and the record being edited, never a page of rows.
- **What it wrote.** Once it wrote a record, the panel announces a `crud::Changed` to the page, as a Wicket panel would
  `send` an event of its own: the components next to it hear it and update themselves (#185,
  [above](#events-between-components-send-and-onevent)).

## Texts: `.properties` and Fluent

Wicket's texts are `.properties` files next to the page's class, one per locale, looked up by component path:

```properties
# GuestbookPage.properties
title=Guestbook
form.name.Required=Please write your name.
thanks=Thank you for writing, ${name}!
```

Bails' are [Fluent](https://projectfluent.org) bundles, the application's and one for each template, one per
language, looked up by component path the same way, with `-` for Wicket's `.`:

```ftl
title = Guestbook
count =
    { $count ->
        [one] One entry
       *[other] { $count } entries
    }
form-name-required = Please write your name.
thanks = Thank you for writing, { $name }!
```

From [`examples/guestbook/texts/en/guestbook.ftl`](../examples/guestbook/texts/en/guestbook.ftl).

As in Wicket, the page's texts, and its layout's, go before those of a panel in it, so a page can word a panel's text its
own way: `polls-title` for the `title` of the panel `polls`. A plain `title` of the page or the layout goes before it
too, which is seldom meant: development logs it (#1869). Give the panel a key that no page uses for its own.

`<wicket:message key="title"/>` is `<bails:message key="title">Guestbook</bails:message>`, whose content only
previews the template. A tag's `wicket:message="placeholder:search.hint,title:search.title"` is
`bails:message-placeholder="search-hint" bails:message-title="search-title"`, one attribute each (#242): on a plain
tag a text of the component whose markup holds it, on a component's tag that component's, escaped, and written again
by an Ajax update in the request's language. Only attributes people read or hear take a text, `title`, `alt`,
`placeholder`, `label`, `abbr`, the `aria-` labels and descriptions, and `value` on a submit, button or reset
`<input>`; the template macro refuses an event handler, a URL such as `href` or `src`, `style`, `data-*` and any
other, since a text is never code nor a URL, and the list grows one name at a time, each argued in its issue. It
refuses too an attribute the tag also writes itself; the code that writes one, as `set_attribute`, wins over the
template's text as over a value the template wrote. `getString("thanks", model)` in a handler is
`cx.text_with("thanks", &Args::new().with("name", name))`.

A `StringResourceModel`, a text with arguments read from a model each time its component renders, is a model that
gives a `Text` (#243), a text of the bundles with its arguments, in no language yet:

```rust
                count: Label::text("count", |page: &View| Args::new().with("count", page.data().total))
                    .visible_when(|page: &View| page.data().total > 0),
```

From [`examples/guestbook/src/lib.rs`](../examples/guestbook/src/lib.rs); `count`'s plural is the bundle's, above. A
closure that gives a `Text` is one too, and so is an attribute's, as the title of a task's toggle in
[`examples/tasks/src/lib.rs`](../examples/tasks/src/lib.rs), which is gone when the task is:

```rust
                                .set_attribute("title", move |page: &View| {
                                    page.data().tasks.iter().find(|task| task.id == id).map(|task| {
                                        Text::new(if task.done { "mark-not-done" } else { "mark-done" })
                                    })
                                }),
```

It is looked up as a text of the component that shows it, as a `StringResourceModel` given that component, and formatted
at each render in the page's language: a label of it follows `set_language`, by Ajax too, as Wicket's follows
`Session.setLocale`. Its arguments are escaped with it, never markup. A text goes only into the attributes a template's
`bails:message-…` takes: in `onclick` or `href` it panics as the component is built, since a text is never code nor a
URL; a plain string goes into any attribute, as an `AttributeModifier`'s does. A missing text fails the render, as a
missing resource throws in Wicket, and `Texts::check` cannot know the keys the code names: render such pages in each
language in a test. A handler that keeps a `Text` in the state, rather than the text it read, keeps no language: the
page shows it in its own. What somebody else reads, as an email, takes its reader's language, not that of the request
that causes it: `Texts::text_in(&language, key, &args)`, of `cx.texts()` in a handler and of `app.texts()` in a task, as
`Localizer.getString` with a locale (#1868). Fluent's plurals and selectors, in the texts themselves, replace `ChoiceFormat`.
`Texts::check`, in a test, finds the keys one language has and another lacks, and the arguments a text takes in one
language and not in another (#1871). The texts of a directory are read again in
development when a file changes, and in any mode with `App::reload_texts` ([above](#development-mode)). Where a Wicket
page writes `<html lang>` itself, from `getLocale()`, Bails writes it on a page whose `<html>` has none: the request's
language, and `dir="rtl"` for one written right to left (#252). How a `.properties` file becomes a `.ftl` one is in
[Moving a Wicket application to Bails](migrating-from-wicket.md#texts), and `cargo bails-convert texts` does it (#35).

### Numbers, amounts and dates in the locale

Wicket writes a number or a date in the session's locale through its converters, and a text writes one with
`MessageFormat`'s `{0,number,currency}` or `{0,date,long}`. A Bails request has a locale besides its language
(#244): the language of its texts, with the region the user chose or the browser asks for, `es-PA` where the texts
are `es`, `RenderContext::locale()` and the handlers' `cx.locale()`, as `getLocale()`. A Fluent text writes in it with
`NUMBER` and `DATETIME`, whose options are the browsers' `Intl`'s:

```ftl
summary = { NUMBER($count) } items, { NUMBER($total, style: "currency", currency: "EUR") }, due { DATETIME($day, dateStyle: "long") }
```

A `rust_decimal::Decimal`, a `BigDecimal`'s place, and `chrono`'s `NaiveDate` and `NaiveDateTime` are arguments of
their own, exact, and written in the locale with no function at all; an integer or a float is written as it was,
`2026`, unless `NUMBER` writes it, `2,026`, since an integer is as often a year or a number of an order as a count. The
options are checked when the texts are read, where `MessageFormat`'s fail as the text is written. A `Label` of a
`BigDecimal` with its converter is a `Label` of a `bails::format::Number`:

```rust
            total: Label::new(|order: &Order| Number::from(order.total).currency("EUR")),
            day: Label::new(|order: &Order| bails::format::Date::from(order.day).style(DateStyle::Long)),
```

From [`crates/bails/tests/formats.rs`](../crates/bails/tests/formats.rs). `Month` is a month with its year, «diciembre de
2026», the title of a calendar (#1872). A moment, a `DateTime<Utc>`, has a date and a time in a time zone only:
`bails::format::DateTime::in_zone(order.placed, &zone)` in a label, and `Arg::in_zone` in a text, as a `DateConverter`
with its `getTimeZone()`; the zone is any `chrono::TimeZone`, as a `chrono_tz::Tz`. `Number`, `Date`, `Month` and
`DateTime` go into an attribute too, and `format(cx.locale())` writes one in a handler. The data is the Unicode CLDR's, compiled in by ICU4X
behind the default feature `formats`, as Java has it from the JDK: where Java's `Locale` knows `getFirstDayOfWeek()`
through `Calendar`, `Language::first_day_of_week()` and `Language::uses_12_hours()` tell it.

### Converters in the locale

A Wicket `TextField<BigDecimal>` converts with the converter the `IConverterLocator` gives its type, in the
session's locale: `1.234,50` in Germany. A Bails field converts with its type's `Convert`, and by default reads the
text of HTML's inputs, the same in every language, which is what an `<input type="number">` or `type="date"` sends.
A field the user types into as text is made `localized()` (#244):

```rust
                    // The price as people type it in the request's locale: 12,50 in Spain (#244).
                    price: TextField::new(lens!(Product => price))
                        .localized()
                        .required()
```

From [`examples/showcase/src/crud.rs`](../examples/showcase/src/crud.rs). It shows its value with `Convert::to_text` and reads
it with `Convert::from_text`, in the request's locale with its region; Bails' integers, floats, decimals, dates, times
and dates with times have their own, and a type of the application's own may write them, which otherwise default to
`to_input` and `from_input`. Where `NumberFormat.parse` reads what it can and drops the rest, so that `1.5` in Germany
is fifteen and `12abc` twelve, Bails reads strictly:

- a number takes the locale's decimal separator once, and its group separators only between groups of the locale's
  sizes, `1.234,50` in Spain, `12,34,567.5` in India; any space for a locale whose separator is a space, and either
  apostrophe in Switzerland;
- the other convention's separator is refused, and so is a number whose only separator is a group separator `.` or `,`
  with three digits after it, `1.234` in Spain or `1,234` in English, which the other convention reads as a fraction:
  the user writes `1234` or `1.234,00`;
- a field writes a number without group separators, `1234,50`, so what it shows always reads back;
- a date takes the locale's numbers in its order, with the year in full, `31/12/2026` in Spain and `12/31/2026` in
  Panama, or ISO 8601's `2026-12-31`; a time a clock of 24 hours, or of 12 with the locale's words where its clock has
  12, `2:30 PM`;
- at most 256 bytes of input, and 64 digits in a number; more is refused, never truncated.

The errors keep their keys, `not-a-number`, `not-a-date`, and carry an `$example` in the locale, `1234,56`, which a
text shows: `not-a-number = { $label } must be a number, such as { $example }.` A `Range`'s bounds are arguments of
its message as any text's are, so a decimal or a date bound is written in the locale too. A localized field on an
`<input type="number">`, `date`, `time` or `datetime-local` fails the render: the browser sends those in a format of
its own. `type="text" inputmode="decimal"` keeps a phone's keyboard of numbers.

## `WicketTester`

```java
WicketTester tester = new WicketTester(new GuestbookApplication());
tester.startPage(GuestbookPage.class);
FormTester form = tester.newFormTester("form");
form.setValue("name", "Ana");
form.setValue("message", "Hello from Panama!");
tester.executeAjaxEvent("form:sign", "click");
tester.assertComponentOnAjaxResponse("book");
tester.assertFeedback("feedback", "Thank you for writing, Ana!");
```

`bails-test` drives the application in memory through the same `tower` service a server mounts, keeps the cookies,
follows redirects, and finds components by path:

```rust
    tester
        .form("form")
        .fill("name", "  Ana  ")
        .fill("message", "Hello from Panama!")
        .submit_with("sign")
        .await;

    tester
        .assert_updated("feedback")
        .assert_updated("form")
        .assert_updated("book")
        .assert_feedback("feedback", &["Thank you for writing, Ana!"])
        .assert_text("book:count", "7 entries")
        .assert_text("book:pager:position", "Page 1 of 2")
        .assert_value("form:name", "Ana")
        .assert_visible("book:entries:2:name");
```

From [`examples/guestbook/tests/guestbook.rs`](../examples/guestbook/tests/guestbook.rs).

Wicket's tester takes a component by its path alone. Bails' takes a handle as well (#1376), so moving or renaming a
component breaks no test: the page declares it as a constant, `pub const SIGN: Handle = Handle::new();`, gives it to the
component, `.handle(SIGN)`, and the test says `tester.click(&SIGN)`, `.submit_with(&SIGN)` or
`.assert_text(&COUNT, "7 entries")`. The page must show one component that carries it, and a form tester its form: a
row of a list is named by its path.

It sends an event only to a component the page shows and lets take it, as a user could. `tester.set_javascript(false)`
drives the page as a browser without JavaScript does: it follows `href`s and posts forms with what they carry, so a
test passes without JavaScript only when a real browser would. A form's `select` and `select_many` check the boxes of
a `RadioChoice` or a `CheckBoxMultipleChoice` too, and its `validate()` sends what was filled to a validating form's
check, as typing does. `tester.connect()` and `tester.receive()` test pushes.

The content of a lazy panel comes when the test loads it, as with Wicket's `AjaxLazyLoadPanelTester` (#1816), and is a
part of the page then, for every assertion and step:

```rust,ignore
tester.start::<ReportPage>(()).await;
tester.assert_not_loaded("report");
tester.load_lazy("report").await.assert_text("report:total", "7 entries");
```

`load_all_lazy()` loads those of the whole page, the panels inside a loaded one too. A panel with `ready_when` that is
not ready fails `load_lazy`; `load_lazy_if_ready` says whether it was, and `load_lazy_within("report", bound)` asks again
at the panel's interval until it is, for `bound` at most. What `on_content_loaded` does is applied to the page too.

The JavaScript client itself is tested in a real Chrome, against the examples (`bails-browser-tests`).

## Push and WebSockets

Wicket pushes through its WebSocket module, to the pages with a `WebSocketBehavior`:

```java
add(new WebSocketBehavior() {
    @Override
    protected void onPush(WebSocketRequestHandler handler, IWebSocketPushMessage message) {
        handler.add(tasks);
    }
});
// Elsewhere:
new WebSocketPushBroadcaster(registry).broadcastAll(application, new TasksChanged());
```

In Bails a component subscribes its page to a topic, and a push that fires the topic runs its handler on the server,
in the page's own session, with the page's current state. The topic is declared once, with the type of its data, so
whoever pushes and whoever subscribes cannot name two topics, nor disagree on the data:

```rust
pub const TOPIC: TopicOf<News> = TopicOf::new("tasks");
```

```rust
                .on_topic(topic, |_page: &mut View, cx, news| {
                    if news.page == cx.page_key() {
                        return;
                    }
                    cx.add(&TASKS);
                    // …
                }),
```

```rust
    match Push::new().fire_of(board.topic(), &news) {
        Ok(push) => cx.push(board.topic(), push),
        Err(error) => cx.fail(error),
    }
```

From [`examples/tasks/src/lib.rs`](../examples/tasks/src/lib.rs), where the topic of a board is `TOPIC`, or one of its
own.

`TOPIC.at(42)` is the topic of one user or record, `tasks:42`, and a topic that only says that something changed is a
`TopicOf<()>`. `subscribe_to(TOPIC)` subscribes the page without a handler, and an `AntiliaTable` takes the topic of the
rows that change with `rows_topic`, a `TopicOf<RowsPush>`. A topic whose name is known only at run time goes into the
same methods, as `Topic::parse(name)?`; the type of its handler's data says what it brings, and `serde_json::Value`
takes any. The data comes back from the browser, so take it as the user's input: what is not of the topic's type is a
bad request, and the handler does not run.

A push goes to a topic, a session or a page, from a handler (`cx.push`) or from anywhere (`app.pusher()`), and
reaches every server through a bus (`bails-redis`). It travels over server-sent events by default; an application
that calls `.websockets()` on its builder gets a WebSocket per page, over which the page also sends its events, and
falls back to server-sent events and Ajax where a socket does not open. Unlike LiveView, the page's state is not held
on the socket: the socket only carries messages, and a page that loses it loses nothing.

## Pages without JavaScript

Wicket's links and forms work without JavaScript, and `AjaxFallbackLink` and `AjaxFallbackButton` fall back to a
full request. In Bails every `Link` on an `<a>` and every `Form` does: without the client, a link is a `GET` with
the page's version and a key bound to the session, the page and the event, and a form posts the page's tokens as
hidden fields; the answer sends the browser to the page's new version ([pages without the
client](ajax-protocol.md#pages-without-the-client)). Behaviors on other events (`change`, `input`, keys), pushes and
the widgets drawn in the browser need the client, as Wicket's `AjaxEventBehavior` needs JavaScript.

A link is a `GET` that carries none of a form's fields, so what the user typed or picked and did not post with a
button is lost when they follow one, a table's sort or page link among them; and a field that sends itself on `change`
cannot be sent at all. So every page starts its `<body>` with a notice in a `<noscript>`, which a browser shows only
when it runs no script: JavaScript is off, and parts of the page may not work (#835). Its text is the key
`bails-noscript`: the application's, when its texts have it, else Bails' own in the page's language, English, German,
Spanish or French, else in English. It is a `<p class="bails-noscript" role="alert">`, with no inline script or style,
which the application's style sheet styles. An application built on page loads alone, whose pages lose nothing
without the client, turns it off with `AppBuilder::noscript_notice(false)`.

## Security headers

A Wicket application's security headers usually come from outside Wicket. The servlet container sends them, as
Tomcat's `HttpHeaderSecurityFilter` does, or a filter of the application's, or the proxy in front. Bails sends them
itself ([`bails::headers`](../crates/bails/src/headers.rs), #188). `X-Content-Type-Options: nosniff` and
`Referrer-Policy: strict-origin-when-cross-origin` go on every answer. `X-Frame-Options: SAMEORIGIN` and
`Cross-Origin-Opener-Policy: same-origin` go on HTML and XML answers, SVG images too. `Strict-Transport-Security` goes
over HTTPS when the application asks for it, over HTTPS as `AppBuilder::https` judges it when the application has one
(#184):

```rust
let app = App::builder()
    .mount::<Home>("/")
    .security_headers(
        SecurityHeaders::default()
            .framing(Framing::Deny)
            .hsts(Hsts::max_age(Duration::from_secs(365 * 24 * 60 * 60))),
    )
    .build();
```

Each is changed, or turned off with `None`. `SecurityHeaders::none()` leaves them all to a proxy. A header the
application sets itself wins: on a resource's answer, with `Answer::header`, or in a `tower` layer in front. The keys
in the URLs of links followed without JavaScript stay on the site. The browser never keeps such a URL in its address
bar, and the `Referrer-Policy` sends other sites only the origin. A redirect to another site sends it nothing at all,
`Referrer-Policy: no-referrer`, whatever the policy, and goes only to an origin of `AppBuilder::redirect_origins`
(#372, #374): see [Pages and `PageParameters`](#pages-and-pageparameters).

The Content-Security-Policy, Wicket's `getCspSettings()`, is `SecurityHeaders::csp` (#183). Wicket's
`blocking()` is Bails' default, `Csp::strict()`: scripts and style sheets of the application's own origin, or with the
answer's nonce, a new one for each HTML answer. Bails writes the nonce on the elements it writes: the client's
`<script>`, the scripts and style sheets of `Component::head`, and the plain `<script>` and `<style>` of a template.
A component of a `<script bails:id>` writes it with `cx.nonce()`, as Wicket's `getNonce()` gives it. The policy is
enforced in development too; Wicket's `reporting()` is `Csp::report_only()`, and `Csp::log_reports()` logs the
browser's reports at an endpoint of Bails' own: Firefox and Safari send them there through `report-uri`, and Chromium,
on pages served over HTTPS, through the Reporting API's `report-to` and the `Reporting-Endpoints` header (#202).
`Csp::report_uri(url)` and `Csp::report_to(group, url)` send them to a collector of another service. `Framing::Sites`
writes `frame-ancestors` with the sites that may show the pages in a frame:

```rust
let app = App::builder()
    .mount::<Home>("/")
    .security_headers(
        SecurityHeaders::default()
            .csp(Csp::strict().allow(Directive::ImgSrc, "https://images.example"))
            .framing(Framing::Sites(vec!["https://portal.partner.example".into()])),
    )
    .build();
```

The tester fails a test for a page that the policy would refuse, such as one with a `style` attribute, and the browser
tests for any violation the browser reports.

## Reusing components without subclassing

Rust has no subclasses, so what Wicket does by overriding is done another way:

- An anonymous subclass with `onClick()` is a closure: `Link::new(|state, cx| …)`.
- An overridden `isVisible()` or `isEnabled()` is `.visible_when(…)` or `.enabled_when(…)` with a model, as the
  counter's `reset` above.
- An overridden `onComponentTag` is `.set_attribute(…)`, `.append_attribute(…)` or `.remove_attribute(…)`. Unlike
  Wicket's, they write no URL that runs code (#1673), `javascript:` or `vbscript:` in an `href`, `src`, `action`,
  `formaction` or `data`, nor a `data:` one of a script or of a frame's page: it fails the render while developing, and is
  left out with a warning in production. Other URLs stay as given.
- A factory method (`newLabel(id)`) is a function that returns `impl Component<S>`, or a field of a panel's struct
  filled with another component. `.with_<id>(…)` on the struct replaces one part of a ready-made panel.

[Reusing components](reusing-components.md) shows each of these ways with its code, and two more: a trait with default
methods for a family of factory methods, and a `Behavior` or a component around another for a subclass that calls
`super`.

## Wicket's interfaces and Bails' traits

Wicket's interfaces are Bails' traits, named without the `I`. Where Wicket has an abstract class to extend, Bails has a
trait with default methods; where one method is enough, a closure implements it. [CONTRIBUTING.md](../CONTRIBUTING.md)
says how Bails names them, and how inheritance maps to Rust.

| Wicket | Bails |
|---|---|
| `IModel<T>` | `Model<S>` reads a value from the page's state `S`, `Lens<S>` reads and writes a place in it; any `Fn(&S) -> T` is a `Model` |
| `IDataProvider<T>` | `DataProvider`, its rows an associated type |
| `ISortableDataProvider<T, S>` | `DataProvider` too: the `Query` its `rows` gets holds the sort |
| `IValidator<T>`, `IFormValidator` | `Validator<T>`; a form's validator is a `Validator<S>` of the state, given to `Form::validator` |
| `IFormSubmitter` | `Submitter<S>` |
| `IResource` | `Resource`, mounted by its type |
| `IPageProvider` | `PageProvider`, mounted by its type, which gives a mounted page and its parameters (#1811) |
| `IRequestCycleListener` | `RequestListener`, every method with a default |
| `IExceptionMapper` | No trait: `RequestListener::map_failure` |
| `ISessionListener` | `SessionListener`, every method with a default |
| `IAuthorizationStrategy` | `AccessRule`, set with `AppBuilder::access_rule` (#160) |
| `IOnComponentTagListener`, `IComponentOnBeforeRenderListener`, `IComponentOnAfterRenderListener` | `ComponentListener` |
| `IApplicationListener` | `ApplicationListener`, every method with a default |
| `ISessionStore` | `SessionStore`; what its `UnboundListener` hears, a store tells with `take` and `take_expired` (#181), each session's end once, on one of the servers |
| `IPageStore` | `StateStore`, which keeps the versions of a page's state, not of the page |
| `IHeaderContributor` | No trait: `Component::head`, a method every component has |
| `IEventSink`, `IEvent<T>` | No trait: `Component::on_announcement`, a method every component has, and the typed `Announcement` it gets; `ComponentExt::on_announce` for a closure |
| `IVisitor<T, R>`, `IVisit<R>` | No trait: a closure, given what it [found](../crates/bails/src/visit.rs) and the visit |
| `IAjaxCallListener` | No trait: the handlers a script registers with `Bails.ajaxCallListener(name, { … })`, named by `ComponentExt::ajax_call_listener(name)` |
| `AjaxRequestTarget.IListener` | `AjaxRequestListener` |
| `IChoiceRenderer<T>` | `ChoiceRenderer<T>` |
| `IConverter<C>` | `Convert`, implemented by the value's type itself |
| `IConverterLocator`, a converter per locale | `TextField::localized()`, and `Convert::from_text` and `to_text` of the request's locale (#244) |
| `IColumn<T, S>` | `Column<S, R>` |

## Wicket's settings in Bails

Wicket gathers its options in settings objects, `getApplicationSettings()`, `getMarkupSettings()` and the rest, set in
`init()`. Bails' options are the methods of `AppBuilder`, each with its default in its documentation, and the
arguments of `#[template]`. Many of Wicket's settings have nothing to set in Bails, because what they tune is not
there: the serialized pages and their store, the page lock, jQuery, the markup read at runtime.

| Wicket | Bails |
|---|---|
| **Application settings** | |
| `getHomePage()` | `AppBuilder::home::<P>()`, or the page mounted at `/` (#184); a `PageProvider` at `/` for one that depends on the request (#1811) |
| `setAccessDeniedPage`, `setInternalErrorPage`, `setPageExpiredErrorPage` | `AppBuilder::error_pages` with an `ErrorPages`; `DefaultErrorPages` by default |
| `setDefaultMaximumUploadSize` | `AppBuilder::body_limit`, `file_limit`, `file_count_limit`, `upload_dir` |
| `setUploadProgressUpdatesEnabled` | The `UploadProgress` component, which needs no setting |
| `setFeedbackMessageCleanupFilter` | None: feedback messages live for the request that renders them |
| **Page settings** | |
| `setRecreateBookmarkablePagesAfterExpiry` | `AppBuilder::expired_pages(ExpiredPages::Recreate { notice })`; off by default, where Wicket's is on (#184) |
| `setCallListenerAfterExpiry` | Off, as Wicket's default (#184); `AppBuilder::run_expired_events_of::<P>()` turns it on for one page (#1126) |
| `setVersionPagesByDefault` | Always: each event's state is a new version, kept `AppBuilder::state_ttl`, up to `state_limit` bytes |
| `addComponentResolver` | None: each `bails:id` is a field of the template's struct, filled by the code |
| **Markup settings** | |
| `setCompressWhitespace` | On in every build: `#[template("…", whitespace = "keep")]` or `bails:keep-whitespace` to keep it (#184) |
| `setStripWicketTags` | Always in production; development keeps `bails:id` and adds `bails:path` and `bails:handle` |
| `setStripComments` | Off by default, as Wicket's: `#[template("…", comments = "strip")]`, or the `strip-comments` feature of `bails` for every template of the build, which a template's `comments = "keep"` overrides; conditional comments, those in `<script>`, `<style>`, `<pre>` and the like, and those inside an element with `bails:keep-comments` stay (#322) |
| `setAutomaticLinking` | None: a link to a page says so, `<a bails:page="orders">` (#159) |
| `setDefaultMarkupEncoding` | None: templates are UTF-8, as Rust's sources are |
| `setMarkupFactory`, the markup cache | None: templates are compiled into the program; development reads a changed one again (#255) |
| **Debug settings** | |
| `setComponentUseCheck`, `setLinePreciseReportingOnAddComponentEnabled` | Always, when the crate compiles: a missing or extra component does not compile, and template errors name a line and column |
| `setComponentPathAttributeName` | `bails:path` on each component's element, in `Mode::Development` only (#184) |
| `setAjaxDebugModeEnabled` | `AppBuilder::client_log`, the Ajax calls in the browser's console, in `Mode::Development` only (#184) |
| `setDevelopmentUtilitiesEnabled`, `DebugBar` | `AppBuilder::debug_bar`, in `Mode::Development` only (#184) |
| **Exception settings** | |
| `setUnexpectedExceptionDisplay` | `Mode`: the default error pages show the details in `Mode::Development` only; `AppBuilder::forward_panics` |
| `setThreadDumpStrategy` | None: no page lock to wait on (#176) |
| **Request cycle settings** | |
| `setRenderStrategy` | One: a non-Ajax event answers `303 See Other` to the page's new version, as `REDIRECT_TO_BUFFER` does, without the buffer |
| `setGatherExtendedBrowserInfo` | `ComponentExt::on_client_info` (#186) |
| `setResponseRequestEncoding` | None: always UTF-8 |
| `setTimeout` | None for a page lock; `AppBuilder::stale_wait` is how long a double submit waits for the first (#176) |
| **Request logger settings** | |
| `setRequestLoggerEnabled`, `setRequestsWindowSize`, `setRecordSessionSize` | `AppBuilder::request_stats(RequestStats::new())`, read with `App::request_stats()`; bounded, with no session ids nor URLs (#184) |
| **Resource settings** | |
| `setResourcePollFrequency` | `AppBuilder::poll_interval`, in `Mode::Development` (#255) |
| `setCachingStrategy` | The content's hash in each asset's URL (#61); `AppBuilder::asset_integrity` |
| `setUseMinifiedResources` | A file named as minified next to an asset's, `cart.min.js` for `cart.js`, which `asset!` and `bails:asset` compile in (`Asset::minified`), served in its place when `AppBuilder::minifying`: by default in `Mode::Production` (#323) |
| `setJavaScriptCompressor`, `setCssCompressor` | `AppBuilder::minifier` with a `Minifier` of the application's, one for every content type, run once for each asset without a minified file when the application is built; none by default (#323) |
| `setLocalizer`, `getStringResourceLoaders`, `setThrowExceptionOnMissingResource` | `Texts` with `TextsBuilder::dir`, `add`, `add_template`; `Texts::check` in a test finds the missing ones, and `TextsBuilder::show_missing_keys` shows a missing one by its key (#1146) |
| `setPackageResourceGuard` | None: only the files named with `asset!` or `bails:asset` are served, and none outside their folder |
| **Security settings** | |
| `setAuthorizationStrategy`, `setUnauthorizedComponentInstantiationListener` | `AppBuilder::access_rule`, `DataPage::access`, `AppBuilder::sign_in_page` (#160) |
| `setCryptFactory` | `AppBuilder::secret`, `previous_secrets` |
| `setEnforceMounts` | None: only mounted pages answer, there are no URLs by class name |
| **Store settings and the framework's** | |
| `setMaxSizePerSession`, `setInmemoryCacheSize`, `setFileStoreFolder`, `setAsynchronous` | `AppBuilder::store` with a `StateStore`: in memory, sealed, SQL or Redis |
| `setSerializer` | None: the states and sessions are `serde`; `page_state_format`, `session_format` for rolling deploys (#233) |
| `setDetachListener` | None: nothing outlives the request but the state |
| **JavaScript library settings** | |
| `setJQueryReference`, `setWicketAjaxReference` | None: no jQuery; Bails' own client at `/_bails/` |
| **Request mappers** | |
| `HttpsConfig`, `HttpsMapper` | `AppBuilder::https(Https::host("example.com"))`, `.require_https::<P>()`, `Https::everywhere()` (#184) |
| A mapper of one's own after the mounted ones | `AppBuilder::fallback(…)` (#184) |
| A mapper of one's own that chooses the page of a path | `AppBuilder::mount_provider::<P>(path)`, a `PageProvider` (#1811) |
| The locale in the first segment, as `LocaleFirstMapper` | `AppBuilder::language_prefix(true)` (#184) |
| **CSP and WebSocket settings** | |
| `getCspSettings()` | `AppBuilder::security_headers` with a `Csp` (#183) |
| `WebSocketSettings` | `AppBuilder::websockets`, `push_heartbeat`, `push_limits` |

## More of Wicket's classes and methods

What the sections above do not name, in short; each name's API documentation has its example.

### Components and markup

| Wicket | Bails |
|---|---|
| `MultiLineLabel`, `SmartLinkLabel` | `Label::multi_line`, `Label::links` (#494, #1135) |
| `AjaxEditableLabel`, `AjaxEditableMultiLineLabel` | `EditableLabel::new(open, text, editor)` with any field as its editor, `on_save` and `on_error` (#1133) |
| `AjaxLazyLoadPanel` | `LazyPanel::new(inner)`: the panel comes after the page |
| `Behavior`: `onComponentTag`, `renderHead`, `onEvent` | The trait `Behavior`, added with `ComponentExt::with_behavior` (#1128, #1387) |
| `renderHead` of one component | `ComponentExt::with_head` |
| `onConfigure` | `ComponentExt::on_configure` (#765) |
| `onInitialize`, `onRemove`, `onReAdd`, `onBeforeRender`, `onAfterRender` | `on_initialize`, `on_remove`, `on_readded`, `on_before_render`, `on_after_render` of `ComponentExt` (#766) |
| `tag.setName(…)`, `setRenderBodyOnly` | `ComponentExt::element_name`, `body_only_when` (#1141) |
| `ClassAttributeModifier`, a class by a condition | `ComponentExt::class_when` (#1139) |
| `<wicket:remove>` | `<bails:remove>` (#944) |
| `getVariation()`, `Session.setStyle` | `card.variation-compact.html` and `page.style-dark.html` next to the template; a `Variation`, and `cx.set_style` (#245, #452) |
| `PopupSettings`, `PopupCloseLink` | `ComponentExt::opens_popup(Popup::new("name"))`, `PageLink::closes_popup`, `cx.close_popup` (#1143, #1395) |
| `Link.setAnchor` | `PageLink::with_fragment`, `PageLink::to_component`, `cx.redirect_to_fragment` (#1385) |
| `DataView`, `GridView`, `PagingNavigator`, `PagingNavigation` | `DataView`, `GridView`, `PagingNavigator`, `PageNavigation` (#498, #1391) |
| `DataTable`: `newRowItem`, `addTopToolbar`, the caption, `getCssClass` of a column, `ColGroup` | `DataTable::row_attributes`, `top_toolbar`, `caption`; `cell_attributes`, `header_component` and `col_attributes` of a column (#1389, #1597) |

### Forms

| Wicket | Bails |
|---|---|
| `PasswordTextField`, `ListChoice`, `ListMultipleChoice` | `PasswordField`, `ListChoice`, `ListMultipleChoice` (#495, #945) |
| `Palette`, `TimeField`, `ZonedDateTimeField` | `Palette`, `TimeField` and `ZonedDatePicker` of `antilia-widgets` (#370, #371) |
| `EmailAddressValidator`, `UrlValidator`, `CreditCardValidator`, `EqualInputValidator` | `Email`, `Url`, `CreditCard`, `Equal` (#496, #1166) |
| `StringValidator`, `PatternValidator`, `RangeValidator`, `NumberTextField.setStep` | `Length`, `Pattern`, `Range`, `StepRange`, whose bounds the field writes into its element, as `maxlength`, `pattern`, `min` and `step` (#1159, #1396) |
| A validator that asks the database | `Awaiting::new(check)`, awaited once the others passed (#1151) |
| Bean validation, `PropertyValidator` | `#[derive(Constrained)]` on the state's type, and the `validator` crate's attributes (#1587) |
| `EnumChoiceRenderer` | `TextChoices` (#264) |
| A `ChoiceRenderer` of `Locale.getDisplayCountry`, choices sorted by a `Collator` | `CountryNames`, `LanguageNames` and `sorted_by_label` of the fields (#1847) |
| `Select` with `SelectOptions` | `DropDownChoice::groups`, `ListChoice::groups` (#1156) |
| `setNullValid(true)` | `DropDownChoice::optional` (#1157) |
| `isDisabled(choice, …)`, `setLabelPosition` | `disabled_when` and `label_position` of the choices (#335, #464) |
| `FormComponent.setLabel`, `wicket:for`, `FormComponentLabel` | `ComponentExt::label`, `bails:for` (#1382, #316) |
| `setRequired` decided while rendering | `ComponentExt::required_when` (#1155) |
| `shouldTrimInput` | `trim` of a text field (#1165) |
| `AjaxButton.onError` | `Button::on_error` (#1152) |
| `SubmitLink` outside its form | `Button::submits(&form)` (#1153) |
| `AjaxFormSubmitBehavior` | `ComponentExt::submit_on` (#1154) |
| `setDefaultFormProcessing(false)` | `Button::keep_input`, or `take_input(path)` for one field; `cx.input` and `cx.clear_input` in its handler (#1383) |
| `Button` beside an `AjaxButton` | `Button::posts_page` (#471) |
| `FeedbackPanel.setMaxMessages`, a sorting comparator | `FeedbackPanel::max_messages`, `ordered_by`, `errors_first` (#1161) |
| `Session.info` shown after a redirect | `cx.message_on_next_page(level, text)`, shown by the next page's `FeedbackPanel` (#278); any value with `cx.leave_for_next_page(key, value)`, which that page's `load` or a component reads with `left_for_next_page(key)` (#1861) |

### Ajax

| Wicket | Bails |
|---|---|
| Handlers that wait for a service | `Link::new_async`, `on_update_async` and an `_async` form of each other handler (#1150) |
| `AjaxIndicatorAppender`, `IAjaxIndicatorAware` | The veil: `AppBuilder::veil`, `RenderContext::page_veil`, and `AjaxAttributes::no_veil` to show none (#462, #487) |
| `target.add` that replaces the element | An update morphs the element; `ComponentExt::replaced_on_update` and `AppBuilder::replace_updates` replace it whole (#852) |
| An error page shown for a failed Ajax request | `AppBuilder::ajax_errors(AjaxErrors::Page)` (#1138) |
| An element removed by JavaScript, as by `AjaxListPanel` | `cx.remove`, `cx.remove_inside` (#1393) |

### Pages, URLs and requests

| Wicket | Bails |
|---|---|
| Stateless pages, `getStatelessHint` | `Page::stateless`, for a page that takes no events (#1381) |
| `${id}`, `#{id}` in a mount path, and indexed parameters | `{id}`, `{id?}`, and `{path*}` for the rest of the path (#1120) |
| A page mounted twice | `AppBuilder::mount_also` (#1121) |
| `PageParameters.getValues` | A `Vec` in the page's `Params`: `?tag=a&tag=b` (#1384) |
| `CryptoMapper` | `AppBuilder::seal_urls`, or `seal_urls_of::<P>()` for one page (#1145) |
| `UrlRenderer.renderFullUrl` | `cx.full_url(url)`, and `AppBuilder::public_origin` (#475) |
| `setResponsePage(page)`, `PageReference` | `cx.redirect_with_state::<P>(params, state)`, `cx.page_reference()`, `cx.redirect_back_to(&reference)` (#1136) |
| `setStatus`, `setHeader` of the `WebResponse` | `PageContext::set_status`, `set_header` (#1122) |
| `setInternalErrorPage`, `setAccessDeniedPage` with a page | `AppBuilder::error_page::<P>(kind, params)` (#1029) |
| `ComponentRenderer.renderPage`, for a mail | `App::document(&language)` (#1124) |
| `Localizer` with a locale, outside a request | `app.texts().text_in(&language, key, &args)` (#1868), or `App::document` |

### Sessions, sign-in and push

| Wicket | Bails |
|---|---|
| `SignInPanel`, `SignOutPage`, "remember me" | `SignInPanel`, `SignOut`, `SignedOutPage`, `SignInLimit`, and `AttemptLimit` for other forms (#1874); `stay_signed_in` with `AppBuilder::sign_in_store` (#1127, #1593) |
| `WicketSessionFilter` | `bails_axum`'s `SessionLayer`, `App::read_session` (#1392) |
| `DiskDataStore`, `CryptingPageStore` | `BackedStore` over a `FileBacking` or an `EncryptedBacking`; for sessions, `MemorySessionStore::spill` and `spill_encrypted` (#568, #569, #1144) |
| `WebSocketBehavior.onConnect`, `onClose`, `IWebSocketConnectionRegistry` | `ConnectionListener`, `Pusher::connections` (#1596) |

### Resources, the head and security

| Wicket | Bails |
|---|---|
| `FileSystemResource`, files of a folder | `Folder`, and `Answer::file`, `temporary_file` and `stream` in a resource; ranges are answered (#470, #1123, #1129) |
| `Image` with `srcset` | `SrcSet` and `UrlOf` as an attribute's value (#1125) |
| `MetaDataHeaderItem.forLinkTag` | The head's links of each `LinkRel`, with `hreflang` (#1137) |
| `JavaScriptContentHeaderItem` of a data block | `HeadItem::json`, for JSON-LD and the like (#1386) |
| `IStringResourceLoader` | The traits `TextSource`, read again with `App::reload_texts` (#246), and `AsyncTextSource`, with `SharedTexts::reload` (#1870) |
| CSP `blocking()` and `reporting()` together, embedder policy | `SecurityHeaders::csp_report_only`, `embedder_policy` (#1131, #1132) |
| A CSP of one page | `Page::policy`, a `PagePolicy` (#1592) |
| `XForwardedRequestWrapperFactory` | `Https::behind_proxy`, and `ClientAddress` for the browser's address (#1130) |

### Development and tests

| Wicket | Bails |
|---|---|
| `DebugBar`, `InspectorBug` | `AppBuilder::debug_bar`, its component inspector, and `debug_figure` for a figure of the application's (#1149, #1394) |
| The log of feedback messages left unrendered | A warning in development (#1160), and one of a message for the next page that the page shown leaves waiting (#1865) |
| `WicketTester.startComponentInPage` | `Tester::start_component`, in `bails-test` (#1140) |

Wicket Extensions' rating panel, captcha and thumbnail resource have no counterpart.

## What has no equivalent, and why

- **The serialized component tree.** Wicket keeps the page, its components and their models, and serializes it at
  the end of each request. Bails keeps the page's state, a `serde` struct, and builds the components from it again
  for each request. On the page of [the benchmarks](benchmarks.md), 2,000 rows of 10,000 components, Wicket's
  stored page is 621 KB and Bails' state 9 bytes, and serializing it is most of Wicket's time on an Ajax click.
- **`detach()` and `onDetach()`.** Nothing outlives the request but the state, so there is nothing to detach: the
  data a `DataPage` loads is dropped with the request.
- **Page maps, the page store and `IPageManager`.** A page's versions are its states, kept by a `StateStore` (in
  memory, sealed into the page itself so the server keeps nothing, in a SQL database or in Redis) and named by the
  token in the URL. With the sealed, SQL or Redis store, several servers serve a page's versions without sticky
  sessions.
- **The page lock.** Wicket lets one request at a time use a page, and refuses a request from a render that is no
  longer the page's (the render count, `StalePageException`). Bails holds no lock (#176): each render of a page has an
  id, signed for the session, which its events bring, and the server spends it before the handler runs. The first
  event of a render runs, and its version never overwrites another's, two tabs or the back button included; a double
  submit runs no handler and goes where the first went, or, when the first takes longer than
  `AppBuilder::stale_wait`, to a copy of the page with a warning. The memory, SQL and Redis stores keep the spent
  renders for every server; with the sealed store each server keeps its own, unless the servers share a `SpentSet`
  in Redis or a SQL database (`AppBuilder::spent_set`, #198).
- **Parent pointers and `getParent()`.** The tree lives for one request and is built top-down; components read the
  state they are given, and handlers reach other components by `Handle`, `cx.add(&BOOK)`.
- **Markup that changes its components at runtime.** Templates are read at compile time, so a template's mistake is a
  build error. In development a changed template is read again, but only its markup changes: a change to its
  components, which the code names, is a rebuild.
- **Inline JavaScript.** The server never sends code; see Ajax above.

## What is still missing

- The session and the request cycle as sinks of events, as their `onEvent`: Bails' announcements reach the components,
  the page's root and the application; the lifecycle hooks of requests, pages, rendering, sessions and the application
  are `RequestListener`, `PageListener`, `ComponentListener`, `SessionListener` and `ApplicationListener` (#181).
- A tool that converts the logic of a page: `cargo bails-convert` converts the templates and the texts, and writes a
  skeleton of each page from its Java class ([#35](https://github.com/reiern70/bails/issues/35)).
  [Moving a Wicket application to Bails](migrating-from-wicket.md) does the rest by hand, page by page, with both
  applications side by side.
