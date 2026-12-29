//! Where pages and resources are mounted, how a request's path finds its page or resource, and their URLs and
//! parameters.

use std::any::{TypeId, type_name};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use http::Uri;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use super::base::{self, BasePath};
use super::pages::PageHandler;
use super::provider::{ProvidedPage, ProviderHandler};
use super::resources::ResourceHandler;
use super::sealed_urls::{MARK, UrlSeal};
use super::sites::Sites;
use super::url_params::{self, Written};
use crate::ajax::RESOURCES_PATH;
use crate::lifecycle::{MappedUrl, UrlListener};
use crate::markup::__private::TemplatePageLink;
use crate::{DataPage, Error, ErrorKind, Resource, Result};

/// The query parameter that holds a page's state token: `/customers/42?s=7f3a.4`.
pub(crate) const STATE_PARAM: &str = "s";

/// The query parameter that asks for a page whose links hold its state token however long it is (#999), for a browser
/// without the client.
pub(crate) const STATEFUL_LINKS_PARAM: &str = "bails-links";

/// The query parameter of an event URL that names the component and the event: `?e=form:save.submit`.
pub(crate) const EVENT_PARAM: &str = "e";

/// The query parameter of a component's resource URL that names the component and the resource:
/// `?s=7f3a.4&r=orders.rows` (#27).
pub(crate) const RESOURCE_PARAM: &str = "r";

/// The query parameter of a resource's URL that holds the hash of its content: `/logo.png?bails-v=9f86d081884c7d65`
/// (#1576).
pub(crate) const HASH_PARAM: &str = "bails-v";

/// The query parameter of the URL of an event in a form with limits of its own (#1584): the grant of what it may bring.
pub(crate) const LIMITS_PARAM: &str = "bails-limits";

/// What a path segment of a URL percent-encodes.
const SEGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'/')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// What a value of Bails' own query parameters percent-encodes: little, so `form:save.submit` stays readable.
const QUERY_VALUE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'`');

/// What a fragment percent-encodes, besides what is not ASCII: a browser looks for an `id` with it decoded.
const FRAGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'\\')
    .add(b'`');

/// The pages and resources of an application, by path and by type.
#[derive(Default)]
pub(crate) struct Routes {
    routes: Vec<Route>,
    /// Where each type is mounted first, which the URLs written for it name.
    by_type: HashMap<TypeId, usize>,
    /// Whether a page is mounted at more paths than one (#1121).
    has_more_paths: bool,
    /// The pages, by the id their push tokens name them by (#297).
    by_mount: HashMap<MountId, usize>,
    /// The pages mounted under a name, which templates link to them by (#159).
    by_name: BTreeMap<String, NamedPage>,
    /// The listeners of the URLs written for them (#181), in order.
    url_listeners: Vec<Box<dyn UrlListener>>,
    /// The application's home page (#184).
    home: Option<Home>,
    /// The base path the application is served under (#199), which the URLs written outside a request begin with: set
    /// at build, once the URLs kept as paths within the application, the sign-in page's, are made.
    base: Option<BasePath>,
    /// The other sites the browser may be sent to (#372), set at build, which every redirect is checked against
    /// (#374).
    sites: Arc<Sites>,
    /// What seals the URLs of the pages that ask for it (#1145); none when no page does.
    seal: Option<UrlSeal>,
}

/// What a request's path and query are, with the URLs of some pages and resources sealed (#1145, #1308).
pub(crate) enum Opening {
    /// As they are.
    Plain,
    /// Sealed: the path with its query they stand for.
    Opened(String),
    /// Neither a sealed URL that opens nor one the page or resource may be asked for in the clear: nothing is there.
    Refused,
}

/// A page mounted under a name (#159).
struct NamedPage {
    route: usize,
    /// Whether the page's parameters convert from URL-encoded ones.
    check: fn(&Route, &str) -> Result<()>,
}

/// The application's home page (#184): the page and its URL before the URL listeners map it, which they do each time it
/// is read, as for every URL Bails writes.
pub(crate) struct Home {
    route: usize,
    url: String,
}

/// A page or a resource mounted at a path.
pub(crate) struct Route {
    /// Shared with what a request reached (#187).
    pattern: Arc<str>,
    /// The type of the page or resource, for the log (#156).
    name: &'static str,
    /// The same type, which the application's head items match (#182).
    type_id: TypeId,
    segments: Vec<Segment>,
    /// The id the push tokens of its page name it by (#297).
    mount: MountId,
    pub(crate) target: Target,
    /// The size of the HTML its page answered with last, at most [`MAX_SIZE_HINT`]: what the buffer of its next
    /// render starts at, so that it rarely grows (#141).
    rendered: AtomicUsize,
    /// Whether the URLs of its page or resource are sealed (#1145, #1308).
    sealed: bool,
}

/// What the push tokens of a page name its mount by (#297): the first 64 bits of a SHA-256 of the page's type name
/// and the pattern it is mounted at, written as 16 hexadecimal digits. Not a secret: the token's MAC covers it. The
/// name is [`std::any::type_name`]'s, which a new compiler may write otherwise; the id changes then, and the pages open
/// across that deploy reload once, as their connections are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MountId(pub(crate) u64);

impl MountId {
    /// What the push token of an error page that reloads by itself (#291) names, in place of a page's mount.
    pub(crate) const ERROR_PAGE: Self = Self(0);

    /// The id of page `name` mounted at `pattern`.
    pub(crate) fn of(name: &str, pattern: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(b"bails mount\0");
        hash.update(name.as_bytes());
        hash.update(b"\0");
        hash.update(pattern.as_bytes());
        let digest = hash.finalize();
        let mut first = [0; 8];
        first.copy_from_slice(&digest[..8]);
        Self(u64::from_be_bytes(first))
    }
}

/// The most a page's next render reserves for its HTML from the size of its last, so that one huge render does not
/// make every later one start with as much (#141).
const MAX_SIZE_HINT: usize = 4 << 20;

/// What a path is mounted for.
pub(crate) enum Target {
    Page(Box<dyn PageHandler>),
    /// A resource (#26).
    Resource(Box<dyn ResourceHandler>),
    /// What chooses the page that answers, at each request (#1811).
    Provider(Box<dyn ProviderHandler>),
}

impl Target {
    /// What it is, for messages: "a page".
    fn noun(&self) -> &'static str {
        match self {
            Self::Page(_) => "a page",
            Self::Resource(_) => "a resource",
            Self::Provider(_) => "a page provider",
        }
    }
}

#[derive(PartialEq, Eq)]
enum Segment {
    Literal(String),
    /// `{name}`
    Param(String),
    /// `{name?}`, which a path may end before (#1120).
    Optional(String),
    /// `{name*}`, every segment left of the path, or none (#1120).
    Rest(String),
}

impl Segment {
    /// The name of its parameter.
    fn param(&self) -> Option<&str> {
        match self {
            Self::Literal(_) => None,
            Self::Param(name) | Self::Optional(name) | Self::Rest(name) => Some(name),
        }
    }

    /// How closely it says what it matches: the higher, the closer.
    fn rank(&self) -> u8 {
        match self {
            Self::Literal(_) => 3,
            Self::Param(_) => 2,
            Self::Optional(_) => 1,
            Self::Rest(_) => 0,
        }
    }
}

/// Whether `part`, a decoded segment, may be one of a `{name*}`'s (#1120): never what a file system or a browser reads
/// as another path, so a value joined to a directory stays under it.
fn is_rest_part(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && !part.contains(['/', '\\', '\0'])
}

impl Routes {
    /// Mounts `target`, page or resource `T`, at `pattern`; panics on a mistake of the code, as
    /// [`AppBuilder::mount`](super::AppBuilder::mount) documents. Pages and resources share the paths: a path is a
    /// page's or a resource's, never both.
    pub(crate) fn mount<T: 'static>(&mut self, pattern: &str, target: Target) {
        if self.by_type.contains_key(&TypeId::of::<T>()) {
            panic!("cannot mount at `{pattern}`: {} is mounted already", type_name::<T>());
        }
        let index = self.add::<T>(pattern, target);
        self.by_type.insert(TypeId::of::<T>(), index);
    }

    /// Mounts page `P`, mounted already, at `pattern` too (#1121): its URLs stay those of the first path.
    pub(crate) fn mount_also<P: DataPage>(&mut self, pattern: &str, target: Target) {
        if !self.mounts_page(TypeId::of::<P>()) {
            panic!(
                "cannot mount at `{pattern}` too: {} is not mounted as a page yet",
                type_name::<P>()
            );
        }
        self.add::<P>(pattern, target);
        self.has_more_paths = true;
    }

    fn add<T: 'static>(&mut self, pattern: &str, target: Target) -> usize {
        let segments =
            parse_pattern(pattern).unwrap_or_else(|problem| panic!("cannot mount at `{pattern}`: {problem}"));
        if let Some(other) = self.routes.iter().find(|route| route.same_shape(&segments)) {
            panic!(
                "cannot mount at `{pattern}`: {} is mounted at `{}` already",
                other.target.noun(),
                other.pattern
            );
        }
        let index = self.routes.len();
        let mount = MountId::of(type_name::<T>(), pattern);
        if matches!(target, Target::Page(_)) && self.by_mount.insert(mount, index).is_some() {
            // 64 bits of SHA-256 of two different inputs: never, in practice.
            panic!("cannot mount at `{pattern}`: its id is another page's");
        }
        self.routes.push(Route {
            pattern: Arc::from(pattern),
            name: type_name::<T>(),
            type_id: TypeId::of::<T>(),
            segments,
            mount,
            target,
            rendered: AtomicUsize::new(0),
            sealed: false,
        });
        index
    }

    /// The URLs the page at `route` writes at its other paths (#1121) with the parameters of `written`, the URL it
    /// writes at `route`: those they fit.
    pub(crate) fn written_elsewhere<'r>(
        &'r self,
        route: &'r Route,
        written: &str,
    ) -> impl Iterator<Item = String> + 'r {
        let pairs = self.has_more_paths.then(|| {
            let (path, query) = written.split_once('?').unwrap_or((written, ""));
            let mut pairs = route.path_params(&decoded_segments(path).unwrap_or_default());
            pairs.extend(form_urlencoded::parse(query.as_bytes()).into_owned());
            pairs
        });
        pairs.into_iter().flat_map(move |pairs| {
            self.routes
                .iter()
                .filter(move |other| other.type_id == route.type_id && !std::ptr::eq(*other, route))
                .filter_map(move |other| other.url(&pairs).ok())
        })
    }

    /// Names page `P`, mounted already, `name` (#159); panics when the name is malformed or another page's.
    pub(crate) fn name<P: DataPage>(&mut self, name: &str) {
        let valid = name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        assert!(
            valid,
            "cannot name a page `{}`: a name starts with a letter and holds only ASCII letters, digits, `_` and `-`",
            name.escape_debug()
        );
        let route = self.by_type[&TypeId::of::<P>()];
        let check: fn(&Route, &str) -> Result<()> = |route, query| route.encoded_params::<P::Params>(query).map(|_| ());
        if let Some(other) = self.by_name.insert(name.to_owned(), NamedPage { route, check }) {
            panic!(
                "cannot name the page at `{}` `{name}`: the one at `{}` has that name already",
                self.routes[route].pattern, self.routes[other.route].pattern
            );
        }
    }

    /// The page named `name` (#159); an error of kind [`Internal`](ErrorKind::Internal) when none is.
    fn named(&self, name: &str) -> Result<&NamedPage> {
        self.by_name.get(name).ok_or_else(|| {
            let names: Vec<String> = self.by_name.keys().map(|name| format!("`{name}`")).collect();
            let names = if names.is_empty() {
                "none is named".to_owned()
            } else {
                format!("the names are {}", names.join(", "))
            };
            Error::new(
                ErrorKind::Internal,
                format!("no page is mounted under the name `{name}`: {names}"),
            )
        })
    }

    /// Where the page named `name` is mounted, and the URL it writes with the URL-encoded parameters `query` (#159), as
    /// [`written_of`](Self::written_of).
    pub(crate) fn written_of_name(&self, name: &str, query: &str) -> Result<(&Route, String)> {
        let route = &self.routes[self.named(name)?.route];
        let pairs: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        Ok((route, route.url(&pairs)?))
    }

    /// What is wrong with the `bails:page`s of the program's templates (#159), each with its place.
    pub(crate) fn broken_links(&self) -> Vec<String> {
        let mut broken: Vec<String> = inventory::iter::<TemplatePageLink>
            .into_iter()
            .filter_map(|TemplatePageLink(link)| {
                let checked = self.written_of_name(link.page(), link.query()).and_then(|(route, _)| {
                    let page = self.named(link.page())?;
                    (page.check)(route, link.query())
                });
                let error = checked.err()?;
                Some(format!("at {}: {}", link.location(), error.message()))
            })
            .collect();
        broken.sort();
        broken.dedup();
        broken
    }

    /// The page or resource at the request's `path`, and the values of its `{…}` segments, decoded. Literal segments
    /// win over parameters: `/customers/new` over `/customers/{id}`, and those over `{id?}` and `{id*}`.
    pub(crate) fn find(&self, path: &str) -> Option<(&Route, Vec<(String, String)>)> {
        if is_bails_path(path) {
            return None;
        }
        let parts = decoded_segments(path)?;
        let route = self
            .routes
            .iter()
            .filter(|route| route.matches(&parts))
            .max_by_key(|route| route.specificity())?;
        Some((route, route.path_params(&parts)))
    }

    /// The URL `uri` asks for without the `/` at the end of its path, its query kept, when a page or resource is mounted
    /// there (#1147); never one a browser takes for another host's, nor for a resource at a `{name*}`, whose path may be
    /// a file's (#1129).
    pub(crate) fn without_last_slash(&self, uri: &Uri) -> Option<String> {
        let path = uri.path().strip_suffix('/').filter(|path| !path.is_empty())?;
        if path.starts_with("//") {
            return None;
        }
        let (route, _) = self.find(path)?;
        if route.is_resource() && matches!(route.segments.last(), Some(Segment::Rest(_))) {
            return None;
        }
        let path = on_the_host(path);
        Some(match uri.query() {
            Some(query) => format!("{path}?{query}"),
            None => path.into_owned(),
        })
    }

    /// The bookmarkable URL of page `P` with `params`, as the URL listeners map it (#181).
    pub(crate) fn url_of<P: DataPage>(&self, params: &P::Params) -> Result<String> {
        self.url(self.mounted::<P>(false)?, params)
    }

    /// Where page `P` is mounted, and the URL it writes with `params` (#296): before the URL listeners, the language and
    /// the base path, so two values of `params` that write the same URL are the same. An error of kind
    /// [`Internal`](ErrorKind::Internal) when `P` is not mounted or `params` do not fit its path.
    pub(crate) fn written_of<P: DataPage>(&self, params: &P::Params) -> Result<(&Route, String)> {
        let route = self.mounted::<P>(false)?;
        Ok((route, route.url(params)?))
    }

    /// The URL of page `P` with its parameters written already, as the URL listeners map it (#181).
    pub(crate) fn url_of_written<P: 'static>(&self, params: &Written) -> Result<String> {
        let route = self.mounted::<P>(false)?;
        self.mapped(route, route.url_of_written(params.clone())?)
    }

    /// The URL of resource `R` with `params` (#26), as the URL listeners map it (#181), with the hash of its content
    /// when it gives one (#1576).
    pub(crate) fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        let route = self.mounted::<R>(true)?;
        let mut url = self.listened(route, route.url(params)?)?;
        if let Some(hash) = R::content_hash(params) {
            url = with_query(&url, HASH_PARAM, &hash.to_string());
        }
        Ok(self.placed(&self.sealed(route, url)))
    }

    /// The URL of the page or resource at `route` with `params`, as the URL listeners map it (#181).
    pub(crate) fn url(&self, route: &Route, params: &impl Serialize) -> Result<String> {
        self.mapped(route, route.url(params)?)
    }

    /// Adds `listener` to the listeners of the URLs (#181), after those added before.
    pub(crate) fn listen(&mut self, listener: Box<dyn UrlListener>) {
        self.url_listeners.push(listener);
    }

    /// Whether a page or a resource is mounted under `prefix`, its first literal segments (#184).
    pub(crate) fn any_under(&self, prefix: &[String]) -> bool {
        self.routes.iter().any(|route| route.is_under(prefix))
    }

    /// `url`, a URL of the page or resource at `route` without Bails' own parameters, as the URL listeners map it
    /// (#181), itself when there are none, with the language the current request's URLs begin with, when its path
    /// began with one (#184), and the base path in front (#199).
    pub(crate) fn mapped(&self, route: &Route, url: String) -> Result<String> {
        Ok(self.placed(&self.page_url(route, url)?))
    }

    /// `url` with the language the current request's URLs begin with (#184), and the base path in front (#199).
    fn placed(&self, url: &str) -> String {
        match crate::current::answered() {
            Some(scope) => scope.exchange.prefixed(url),
            None => base::join(self.base.as_ref(), url),
        }
    }

    /// The base path the application is served under (#199).
    pub(crate) fn base(&self) -> Option<&BasePath> {
        self.base.as_ref()
    }

    /// Writes the URLs made outside a request with `base` in front (#199).
    pub(crate) fn set_base(&mut self, base: Option<BasePath>) {
        self.base = base;
    }

    /// Lets the browser be sent to `sites` (#372).
    pub(crate) fn set_sites(&mut self, sites: Sites) {
        self.sites = Arc::new(sites);
    }

    /// The other sites the browser may be sent to (#372), which every redirect is checked against (#374).
    pub(crate) fn sites(&self) -> &Arc<Sites> {
        &self.sites
    }

    /// `url`, another site's, as Bails sends the browser to it (#372): parsed and written anew, when its origin is one
    /// the application allows; else an error of kind [`Internal`](ErrorKind::Internal) that says why. See
    /// [`sites`](super::sites).
    pub(crate) fn site(&self, url: &str) -> Result<String> {
        self.sites.check(url)
    }

    /// `url`, a URL of the page or resource at `route` without Bails' own parameters, as the URL listeners map it
    /// (#181): itself when there are none, without a language in front.
    pub(crate) fn listened(&self, route: &Route, url: String) -> Result<String> {
        if self.url_listeners.is_empty() {
            return Ok(url);
        }
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let query = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        let target = if route.is_resource() {
            (None, Some(route.name))
        } else {
            (Some(route.name), None)
        };
        let mut mapped = MappedUrl::new(target, &route.pattern, path, query);
        for listener in &self.url_listeners {
            listener.url_mapped(&mut mapped)?;
        }
        Ok(mapped.url())
    }

    /// `url` as [`listened`](Self::listened) gives it, sealed when the page or resource at `route` asks for it (#1145).
    pub(crate) fn page_url(&self, route: &Route, url: String) -> Result<String> {
        Ok(self.sealed(route, self.listened(route, url)?))
    }

    /// Seals the URLs of the pages and resources of `types`, of every page when `pages`, and of every resource that lets
    /// them be when `resources`, with the first of `secrets` (#1145, #1308).
    pub(crate) fn seal_urls(&mut self, pages: bool, resources: bool, types: &[TypeId], secrets: &[[u8; 32]]) {
        for route in &mut self.routes {
            let all = match &route.target {
                Target::Page(_) => pages,
                Target::Resource(resource) => resources && resource.sealable(),
                Target::Provider(_) => false,
            };
            route.sealed = all || types.contains(&route.type_id);
        }
        self.seal = self
            .routes
            .iter()
            .any(|route| route.sealed)
            .then(|| UrlSeal::new(secrets));
    }

    /// `params`, the URL-encoded ones a push token of the page at `route` carries, sealed when its URLs are (#1145).
    pub(crate) fn sealed_push_params(&self, route: &Route, params: &str) -> Option<String> {
        let seal = self.seal.as_ref().filter(|_| route.sealed)?;
        Some(seal.seal(super::security::PUSH_PARAMS_PURPOSE, params))
    }

    /// `url`, a path with its query of the page or resource at `route`, without the language and the base path,
    /// sealed when it asks for it (#1145): `/orders/~<sealed>` for `/orders/7?tab=lines`. A URL without any parameter
    /// stays as it is.
    pub(crate) fn sealed(&self, route: &Route, url: String) -> String {
        let Some(seal) = self.seal.as_ref().filter(|_| route.sealed) else {
            return url;
        };
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let rest = after_segments(path, route.literals().count());
        if rest.is_empty() && query.is_empty() {
            return url;
        }
        let mut hidden = rest.to_owned();
        if !query.is_empty() {
            hidden.push('?');
            hidden.push_str(query);
        }
        format!("{}/{MARK}{}", route.literal_path(), seal.seal(&route.pattern, &hidden))
    }

    /// The page or resource a sealed `path` is of, where the literal segments of its route begin in it, and what the path
    /// seals; `None` when it is not sealed, or does not open.
    fn unsealed(&self, path: &str) -> Option<(&Route, usize, String)> {
        let seal = self.seal.as_ref()?;
        let (before, last) = path.rsplit_once('/')?;
        let token = last.strip_prefix(MARK)?;
        self.routes.iter().filter(|route| route.sealed).find_map(|route| {
            let front = before.strip_suffix(&*route.literal_path())?;
            Some((route, front.len(), seal.open(&route.pattern, token)?))
        })
    }

    /// `url`, a URL Bails wrote, with what it seals in the clear (#1145): for comparing it, never to write it.
    pub(crate) fn clear<'u>(&self, url: &'u str) -> Cow<'u, str> {
        let path = url.split_once('?').map_or(url, |(path, _)| path);
        match self.unsealed(path) {
            Some((route, front, hidden)) => Cow::Owned(format!("{}{}", &path[..front], route.clear_url(&hidden))),
            None => Cow::Borrowed(url),
        }
    }

    /// What a request for `path` with `query` asks for (#1145), without the language and the base path.
    pub(crate) fn open(&self, path: &str, query: Option<&str>) -> Opening {
        if self.seal.is_none() {
            return Opening::Plain;
        }
        let pairs = || query.unwrap_or_default().split('&').filter(|pair| !pair.is_empty());
        let name = |pair: &str| {
            let name = form_urlencoded::parse(pair.as_bytes()).next();
            name.map(|(name, _)| name.into_owned()).unwrap_or_default()
        };
        // Whether the query brings in the clear what `route`, whose URL seals the query `sealed`, must have sealed.
        let shows = |route: &Route, sealed: &str| match &route.target {
            // What a component's script asks its resource for is the resource's, never the page's parameters.
            Target::Page(_) => {
                pairs().any(|pair| !is_reserved(&name(pair))) && !pairs().any(|pair| name(pair) == RESOURCE_PARAM)
            }
            Target::Resource(resource) => pairs().map(name).any(|asked| {
                !is_reserved(&asked)
                    && (!resource.clear_query().contains(&&*asked)
                        || form_urlencoded::parse(sealed.as_bytes()).any(|(name, _)| name == asked))
            }),
            // Its URLs are never sealed.
            Target::Provider(_) => false,
        };
        if let Some((route, front, hidden)) = self.unsealed(path) {
            let mut url = route.clear_url(&hidden);
            let (clear_path, sealed) = url.split_once('?').unwrap_or((&url, ""));
            let found = self.find(clear_path);
            if front != 0 || shows(route, sealed) || !found.is_some_and(|(found, _)| std::ptr::eq(found, route)) {
                return Opening::Refused;
            }
            for pair in pairs() {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(pair);
            }
            return Opening::Opened(url);
        }
        match self.find(path) {
            Some((route, params)) if route.sealed && (!params.is_empty() || shows(route, "")) => Opening::Refused,
            Some(_) => Opening::Plain,
            None => {
                let sealed = path.rsplit_once('/').is_some_and(|(before, last)| {
                    last.starts_with(MARK)
                        && self
                            .routes
                            .iter()
                            .any(|route| route.sealed && route.literal_path() == before)
                });
                if sealed { Opening::Refused } else { Opening::Plain }
            }
        }
    }

    /// `url`, the URL of the page of type `page` as Bails wrote it, with its query's parameter `name` set to `value`, in
    /// place of those it had, and sealed again when the page's URLs are (#1145).
    pub(crate) fn with_query(&self, page: Option<TypeId>, url: &str, name: &str, value: &str) -> String {
        let path = url.split_once('?').map_or(url, |(path, _)| path);
        let sealed = || {
            self.routes
                .iter()
                .filter(|route| route.sealed && Some(route.type_id) == page)
        };
        let shown = match self.unsealed(path) {
            Some((route, front, hidden)) => Some((route, &path[..front], route.clear_url(&hidden))),
            // Without any parameter, it is the literal segments of one of the page's paths.
            None => sealed().find_map(|route| {
                let literal = route.literal_path();
                let front = path.strip_suffix(if literal.is_empty() { "/" } else { &*literal })?;
                Some((route, front, route.clear_url("")))
            }),
        };
        let Some((route, front, local)) = shown else {
            return with_query(url, name, value);
        };
        format!("{front}{}", self.sealed(route, with_query(&local, name, value)))
    }

    /// The page whose mount `id` names (#297); `None` when no page is mounted so in this application, as after a
    /// deploy that moved it.
    pub(crate) fn page_by_mount(&self, id: MountId) -> Option<&Route> {
        self.by_mount.get(&id).map(|index| &self.routes[*index])
    }

    /// Whether the resource of `type_id` lets its URLs be sealed (#1308); `None` when it is not mounted as a resource.
    pub(crate) fn seals_resource(&self, type_id: TypeId) -> Option<bool> {
        match &self.routes[*self.by_type.get(&type_id)?].target {
            Target::Page(_) | Target::Provider(_) => None,
            Target::Resource(resource) => Some(resource.sealable()),
        }
    }

    /// Whether the type of `type_id` is mounted as a page.
    pub(crate) fn mounts_page(&self, type_id: TypeId) -> bool {
        self.by_type
            .get(&type_id)
            .is_some_and(|index| self.routes[*index].is_page())
    }

    /// Where `T` is mounted, as a resource or as a page.
    fn mounted<T: 'static>(&self, resource: bool) -> Result<&Route> {
        let route = self.by_type.get(&TypeId::of::<T>()).map(|index| &self.routes[*index]);
        let wanted = |route: &&Route| if resource { route.is_resource() } else { route.is_page() };
        route.filter(wanted).ok_or_else(|| {
            let kind = if resource { "a resource" } else { "a page" };
            Error::new(
                ErrorKind::Internal,
                format!("{} is not mounted as {kind}", type_name::<T>()),
            )
        })
    }

    /// The home page (#184): page `P` with `params`. An error of kind [`Internal`](ErrorKind::Internal) when `P` is not
    /// mounted or `params` do not fit its path.
    pub(crate) fn home_of<P: DataPage>(&self, params: &P::Params) -> Result<Home> {
        let route = self.mounted::<P>(false)?;
        let url = route.url(params)?;
        Ok(Home {
            route: self.by_type[&TypeId::of::<P>()],
            url,
        })
    }

    /// Page `P` with its parameters written already, for an error (#1029). An error when `P` is not mounted, or its
    /// URL does not lead to it or to parameters that convert.
    pub(crate) fn error_page_of<P: DataPage>(&self, params: &Written) -> Result<Home> {
        let url = self.mounted::<P>(false)?.url_of_written(params.clone())?;
        self.clear_params_of::<P>(&url)?;
        Ok(Home {
            route: self.by_type[&TypeId::of::<P>()],
            url,
        })
    }

    /// The route of `page` and the URL it writes, before the URL listeners, the language and the base path.
    pub(crate) fn page_at<'r>(&'r self, page: &'r Home) -> (&'r Route, &'r str) {
        (&self.routes[page.route], &page.url)
    }

    /// The page `provided` names (#1811): its route, the values of its path's `{…}` segments, and the URL it writes,
    /// before the URL listeners. An error of kind [`Internal`](ErrorKind::Internal) when the page is not mounted or its
    /// parameters do not fit its path.
    #[allow(clippy::type_complexity)]
    pub(crate) fn provided(&self, provided: ProvidedPage) -> Result<(&Route, Vec<(String, String)>, String)> {
        let (route, url) = provided.written(self)?;
        let path = url.split_once('?').map_or(&*url, |(path, _)| path);
        let params = route.path_params(&decoded_segments(path).unwrap_or_default());
        Ok((route, params, url))
    }

    /// The page, or the page provider (#1811), mounted at `/`, as the home page when the application names none (#184).
    pub(crate) fn root_home(&self) -> Option<Home> {
        let route = self
            .routes
            .iter()
            .position(|route| route.segments.is_empty() && !route.is_resource())?;
        Some(Home {
            route,
            url: "/".to_owned(),
        })
    }

    /// Makes `home` the application's home page (#184).
    pub(crate) fn set_home(&mut self, home: Option<Home>) {
        self.home = home;
    }

    /// The URL of the home page (#184), as the URL listeners map it (#181); `None` when the application has none.
    pub(crate) fn home_url(&self) -> Result<Option<String>> {
        match self.home_written() {
            Some((route, url)) => self.mapped(route, url.to_owned()).map(Some),
            None => Ok(None),
        }
    }

    /// The home page's route and the URL it writes (#296), before the URL listeners, the language and the base path;
    /// `None` when the application has none.
    pub(crate) fn home_written(&self) -> Option<(&Route, &str)> {
        let home = self.home.as_ref()?;
        Some((&self.routes[home.route], &home.url))
    }

    /// The parameters of page `P` in `url`, a path with its query, as a request for `url` would give them to `P`. An
    /// error of kind [`NotFound`](ErrorKind::NotFound) when such a request would not go to `P`, and of kind
    /// [`BadRequest`](ErrorKind::BadRequest) when the parameters do not convert.
    pub(crate) fn params_of<P: DataPage>(&self, url: &str) -> Result<P::Params> {
        let (path, query) = url
            .split_once('?')
            .map_or((url, None), |(path, query)| (path, Some(query)));
        let opened = match self.open(path, query) {
            Opening::Plain => Cow::Borrowed(url),
            Opening::Opened(opened) => Cow::Owned(opened),
            Opening::Refused => {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!("`{url}` is no sealed URL of a page"),
                ));
            }
        };
        self.clear_params_of::<P>(&opened)
    }

    /// As [`params_of`](Self::params_of), for `url` in the clear, sealed or not when written (#1145).
    fn clear_params_of<P: DataPage>(&self, url: &str) -> Result<P::Params> {
        let other = || {
            Error::new(
                ErrorKind::NotFound,
                format!("`{url}` is not a URL of {}", type_name::<P>()),
            )
        };
        let uri: Uri = url
            .parse()
            .map_err(|_| Error::new(ErrorKind::BadRequest, format!("`{url}` is not a URL")))?;
        let (route, path) = self.find(uri.path()).ok_or_else(other)?;
        if route.type_id != TypeId::of::<P>() || !route.is_page() {
            return Err(other());
        }
        let query: Vec<(String, String)> = form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
        route.params(path, &query)
    }
}

/// The parameters of a request's URL: those of its path, and of its query.
pub(crate) type UrlParams<'a> = (Vec<(String, String)>, &'a [(String, String)]);

impl Route {
    /// The path the page or resource is mounted at, as written: `/customers/{id}`.
    pub(crate) fn pattern(&self) -> &str {
        &self.pattern
    }

    /// The same pattern, shared (#187).
    pub(crate) fn shared_pattern(&self) -> &Arc<str> {
        &self.pattern
    }

    /// The size to start the buffer of its page's next render at: the size of the HTML it answered with last, at most
    /// [`MAX_SIZE_HINT`]; `0` before its first (#141).
    pub(crate) fn size_hint(&self) -> usize {
        self.rendered.load(Ordering::Relaxed)
    }

    /// Its page answered with `size` bytes of HTML.
    pub(crate) fn rendered(&self, size: usize) {
        self.rendered.store(size.min(MAX_SIZE_HINT), Ordering::Relaxed);
    }

    /// The type of the page or resource: `shop::CustomerPage`.
    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    /// The id the push tokens of its page name it by (#297).
    pub(crate) fn mount_id(&self) -> MountId {
        self.mount
    }

    /// A route of page `T` at `pattern`, for the tests.
    #[cfg(test)]
    pub(crate) fn for_test<T: 'static>(pattern: &str) -> Self {
        Self {
            pattern: Arc::from(pattern),
            name: type_name::<T>(),
            type_id: TypeId::of::<T>(),
            segments: parse_pattern(pattern).unwrap(),
            mount: MountId::of(type_name::<T>(), pattern),
            target: Target::Page(Box::new(())),
            rendered: AtomicUsize::new(0),
            sealed: false,
        }
    }

    /// The literal segments its pattern begins with.
    fn literals(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().map_while(|segment| match segment {
            Segment::Literal(literal) => Some(literal.as_str()),
            _ => None,
        })
    }

    /// The path of its [`literals`](Self::literals), as [`url`](Self::url) writes it: `/orders`, and nothing without any.
    fn literal_path(&self) -> String {
        self.literals()
            .flat_map(|literal| ["/".into(), utf8_percent_encode(literal, SEGMENT).to_string()])
            .collect()
    }

    /// The URL of its page that `hidden` is the rest of, after its [`literals`](Self::literals) (#1145).
    fn clear_url(&self, hidden: &str) -> String {
        let literal = self.literal_path();
        let slash = if literal.is_empty() && !hidden.starts_with('/') {
            "/"
        } else {
            ""
        };
        format!("{literal}{slash}{hidden}")
    }

    /// The type of the page or resource, as a [`TypeId`].
    pub(crate) fn type_id(&self) -> TypeId {
        self.type_id
    }

    /// Whether the pattern starts with the literal segments `prefix`, each whole, as [`parse_prefix`] reads them: the
    /// pattern `/admin/{id}` is under `/admin`, but not under `/admin/users`, and `/administration` is not under
    /// `/admin`.
    pub(crate) fn is_under(&self, prefix: &[String]) -> bool {
        prefix.len() <= self.segments.len()
            && prefix
                .iter()
                .zip(&self.segments)
                .all(|(wanted, segment)| matches!(segment, Segment::Literal(literal) if literal == wanted))
    }

    /// Whether a resource is mounted there, not a page.
    pub(crate) fn is_resource(&self) -> bool {
        matches!(self.target, Target::Resource(_))
    }

    /// Whether a page is mounted there, not a resource nor a page provider (#1811).
    pub(crate) fn is_page(&self) -> bool {
        matches!(self.target, Target::Page(_))
    }

    /// Whether a page that takes no events is mounted there (#1381).
    pub(crate) fn is_stateless(&self) -> bool {
        matches!(&self.target, Target::Page(page) if page.is_stateless())
    }

    /// Whether it is of a page that takes events without a session (#1611).
    pub(crate) fn takes_stateless_events(&self) -> bool {
        matches!(&self.target, Target::Page(page) if page.takes_stateless_events())
    }

    fn same_shape(&self, segments: &[Segment]) -> bool {
        self.segments.len() == segments.len()
            && self.segments.iter().zip(segments).all(|pair| match pair {
                (Segment::Literal(a), Segment::Literal(b)) => a == b,
                (a, b) => a.rank() == b.rank(),
            })
    }

    fn matches(&self, parts: &[String]) -> bool {
        let mut parts = parts.iter();
        self.segments.iter().all(|segment| match segment {
            Segment::Literal(literal) => parts.next() == Some(literal),
            Segment::Param(_) => parts.next().is_some_and(|part| !part.is_empty()),
            Segment::Optional(_) => parts.next().is_none_or(|part| !part.is_empty()),
            Segment::Rest(_) => parts.by_ref().all(|part| is_rest_part(part)),
        }) && parts.next().is_none()
    }

    /// The rank of each segment, in order, and a higher one where the pattern ends: the larger, the more specific.
    fn specificity(&self) -> Vec<u8> {
        self.segments.iter().map(Segment::rank).chain([u8::MAX]).collect()
    }

    /// The URL of this page or resource with `params`: the named ones fill the `{…}` segments, the others go into the
    /// query.
    pub(crate) fn url(&self, params: &impl Serialize) -> Result<String> {
        let written = Written::of(params)
            .map_err(|error| Error::internal(format!("cannot write the parameters of `{}`", self.pattern), error))?;
        self.url_of_written(written)
    }

    /// As [`url`](Self::url), of parameters written already.
    fn url_of_written(&self, written: Written) -> Result<String> {
        let Written { mut pairs, lists } = written;
        if let Some((name, _)) = pairs.iter().find(|(name, _)| is_reserved(name)) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("the parameter `{name}` of `{}` is Bails' own", self.pattern),
            ));
        }
        let fault = |name: &str, problem: &str| {
            Error::new(
                ErrorKind::Internal,
                format!("the parameter `{name}` of `{}` {problem}", self.pattern),
            )
        };
        if let Some(name) = self.param_names().find(|name| lists.iter().any(|list| list == name)) {
            return Err(fault(name, "is a list, and a segment of the path holds one value"));
        }
        let mut url = String::new();
        let mut left_out: Option<&str> = None;
        for segment in &self.segments {
            let name = match segment {
                Segment::Literal(literal) => {
                    url.push('/');
                    url.extend(utf8_percent_encode(literal, SEGMENT));
                    continue;
                }
                Segment::Param(name) | Segment::Optional(name) | Segment::Rest(name) => name,
            };
            let value = pairs.iter().position(|(n, _)| n == name).map(|at| pairs.remove(at).1);
            let value = match (segment, value) {
                (Segment::Param(_), None) => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!("the parameters of `{}` have no `{name}`", self.pattern),
                    ));
                }
                (Segment::Param(_), Some(value)) if value.is_empty() => return Err(fault(name, "is empty")),
                (_, Some(value)) if !value.is_empty() => value,
                _ => {
                    left_out = left_out.or(Some(name));
                    continue;
                }
            };
            if let Some(missing) = left_out {
                return Err(fault(name, &format!("comes after `{missing}`, which has no value")));
            }
            if let Segment::Rest(_) = segment {
                for part in value.split('/') {
                    if !is_rest_part(part) {
                        return Err(fault(name, "has a segment that is empty, `.`, `..` or holds a `\\`"));
                    }
                    url.push('/');
                    url.extend(utf8_percent_encode(part, SEGMENT));
                }
            } else {
                url.push('/');
                url.extend(utf8_percent_encode(&value, SEGMENT));
            }
        }
        if url.is_empty() {
            url.push('/');
        }
        if !pairs.is_empty() {
            url.push('?');
            url.push_str(
                &form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(pairs)
                    .finish(),
            );
        }
        Ok(url)
    }

    /// The names of the `{…}` segments.
    /// The values of its parameters in `parts`, the decoded segments of a path it matches.
    fn path_params(&self, parts: &[String]) -> Vec<(String, String)> {
        let mut parts = parts.iter();
        let mut params = Vec::new();
        for segment in &self.segments {
            let value = match segment {
                Segment::Rest(_) => Some(parts.by_ref().map(String::as_str).collect::<Vec<_>>().join("/"))
                    .filter(|rest| !rest.is_empty()),
                _ => parts.next().cloned(),
            };
            if let (Some(name), Some(value)) = (segment.param(), value) {
                params.push((name.to_owned(), value));
            }
        }
        params
    }

    fn param_names(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().filter_map(Segment::param)
    }

    /// The parameters of the page at this route from `encoded`, the URL-encoded pairs a push token carries (#297): read
    /// as those of the page's URL are, the first pair of each of the path's parameters as the path's and the rest as
    /// the query's.
    pub(crate) fn encoded_params<T: DeserializeOwned>(&self, encoded: &str) -> Result<T> {
        read_encoded(&self.pattern, &self.segments, encoded)
    }

    /// The page's or resource's typed parameters, from the `{…}` segments and the query; the query's own values of the
    /// segments' names, and Bails' own parameters, are left out. An error of kind [`BadRequest`](ErrorKind::BadRequest)
    /// when they do not convert.
    pub(crate) fn params<T: DeserializeOwned>(
        &self,
        path: Vec<(String, String)>,
        query: &[(String, String)],
    ) -> Result<T> {
        read_params(&self.pattern, &self.segments, path, query)
    }
}

/// What [`Route::params`] reads, for the route of `pattern` and its `segments`.
fn read_params<T: DeserializeOwned>(
    pattern: &str,
    segments: &[Segment],
    path: Vec<(String, String)>,
    query: &[(String, String)],
) -> Result<T> {
    let segments: Vec<&str> = segments.iter().filter_map(Segment::param).collect();
    let query: Vec<(&str, &str)> = query
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .filter(|(name, _)| !is_reserved(name) && !segments.contains(name))
        .collect();
    url_params::read(&path, &query, &segments).map_err(|error| {
        Error::new(
            ErrorKind::BadRequest,
            format!("the URL's parameters do not fit `{pattern}`: {error}"),
        )
    })
}

/// What [`Route::encoded_params`] reads, for the route of `pattern` and its `segments`.
fn read_encoded<T: DeserializeOwned>(pattern: &str, segments: &[Segment], encoded: &str) -> Result<T> {
    let mut path: Vec<(String, String)> = Vec::new();
    let mut query = Vec::new();
    for (name, value) in form_urlencoded::parse(encoded.as_bytes()).into_owned() {
        let mut params = segments.iter().filter_map(Segment::param);
        if params.any(|param| param == name) && !path.iter().any(|(taken, _)| *taken == name) {
            path.push((name, value));
        } else {
            query.push((name, value));
        }
    }
    read_params(pattern, segments, path, &query)
}

/// The same as [`Route::encoded_params`] of the route mounted at `pattern`, where the route is not at hand (#1880).
pub(crate) fn encoded_params_at<T: DeserializeOwned>(pattern: &str, encoded: &str) -> Result<T> {
    let segments = parse_pattern(pattern).map_err(|error| Error::new(ErrorKind::Internal, error))?;
    read_encoded(pattern, &segments, encoded)
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.pattern)
    }
}

impl fmt::Debug for Routes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.routes).finish()
    }
}

/// Whether the page shown at `shown` is the one a link goes to (#159), whose URL is `mapped`, and `written` before the
/// URL listeners, the language and the base path: the same path, and all the parameters of the link's query, as the
/// page writes them or as the listeners do.
pub(crate) fn is_shown(written: &str, mapped: &str, shown: &str) -> bool {
    fn parts(url: &str) -> (&str, &str) {
        url.split_once('?').unwrap_or((url, ""))
    }
    fn segments(path: &str) -> impl Iterator<Item = Cow<'_, [u8]>> {
        split_path(path).map(|segment| percent_decode_str(segment).into())
    }
    let ((path, query), (shown_path, shown_query)) = (parts(mapped), parts(shown));
    if !shown.starts_with('/') || !segments(path).eq(segments(shown_path)) {
        return false;
    }
    let shown: Vec<_> = form_urlencoded::parse(shown_query.as_bytes()).collect();
    let holds = |query: &str| form_urlencoded::parse(query.as_bytes()).all(|pair| shown.contains(&pair));
    holds(parts(written).1) || holds(query)
}

/// The segments of `path`, decoded; `None` when one is no UTF-8.
fn decoded_segments(path: &str) -> Option<Vec<String>> {
    split_path(path)
        .map(|segment| {
            percent_decode_str(segment)
                .decode_utf8()
                .ok()
                .map(|segment| segment.into_owned())
        })
        .collect()
}

/// Whether `name` is one of Bails' own query parameters of a page's URL: `s`, `e`, `r`, `bails-links` and `bails-limits`,
/// or of a resource's: `bails-v`.
pub(crate) fn is_reserved(name: &str) -> bool {
    [
        STATE_PARAM,
        EVENT_PARAM,
        RESOURCE_PARAM,
        STATEFUL_LINKS_PARAM,
        LIMITS_PARAM,
        HASH_PARAM,
    ]
    .contains(&name)
}

/// Whether `path` is under [`RESOURCES_PATH`], where Bails serves its own resources and no page is mounted.
pub(crate) fn is_bails_path(path: &str) -> bool {
    path.starts_with(RESOURCES_PATH) || path == RESOURCES_PATH.trim_end_matches('/')
}

fn split_path(path: &str) -> impl Iterator<Item = &str> {
    let path = path.strip_prefix('/').unwrap_or(path);
    path.split('/').filter(move |_| !path.is_empty())
}

fn parse_pattern(pattern: &str) -> Result<Vec<Segment>, String> {
    if !pattern.starts_with('/') {
        return Err("a path starts with `/`".into());
    }
    if is_bails_path(pattern) {
        return Err(format!("the paths under `{RESOURCES_PATH}` are Bails' own"));
    }
    let mut segments: Vec<Segment> = Vec::new();
    for segment in split_path(pattern) {
        if let Some(Segment::Rest(name)) = segments.last() {
            return Err(format!(
                "nothing comes after `{{{name}*}}`, which takes the rest of the path"
            ));
        }
        if segment.is_empty() {
            return Err("a path has no empty segments, and no `/` at its end".into());
        }
        if let Some(name) = segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
            let (name, kind): (&str, fn(String) -> Segment) = match (name.strip_suffix('?'), name.strip_suffix('*')) {
                (Some(name), _) => (name, Segment::Optional),
                (_, Some(name)) => (name, Segment::Rest),
                _ => (name, Segment::Param),
            };
            let mut chars = name.chars();
            let valid = chars
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(format!("`{{{name}}}` does not name a parameter"));
            }
            if is_reserved(name) {
                return Err(format!("the parameter `{name}` is Bails' own"));
            }
            if segments.iter().any(|segment| segment.param() == Some(name)) {
                return Err(format!("the parameter `{name}` comes twice"));
            }
            let segment = kind(name.to_owned());
            if let (Segment::Param(_), Some(Segment::Optional(optional))) = (&segment, segments.last()) {
                return Err(format!(
                    "`{{{name}}}` comes after `{{{optional}?}}`, which may be left out"
                ));
            }
            segments.push(segment);
        } else if segment.contains(['{', '}', '?', '#', '%']) {
            return Err(format!("the segment `{segment}` holds `{{`, `}}`, `?`, `#` or `%`"));
        } else if let Some(Segment::Optional(optional)) = segments.last() {
            return Err(format!(
                "`{segment}` comes after `{{{optional}?}}`, which may be left out"
            ));
        } else {
            segments.push(Segment::Literal(segment.to_owned()));
        }
    }
    Ok(segments)
}

/// The literal segments of `path`, a path the application's head items go under (#182): `/admin/users`, or `/` for
/// all; a malformed path, or one with a `{…}` segment, gives what is wrong.
pub(crate) fn parse_prefix(path: &str) -> Result<Vec<String>, String> {
    if path == "/" {
        return Ok(Vec::new());
    }
    parse_pattern(path)?
        .into_iter()
        .map(|segment| match segment {
            Segment::Literal(literal) => Ok(literal),
            Segment::Param(name) | Segment::Optional(name) | Segment::Rest(name) => Err(format!(
                "`{{{name}}}` is a parameter, not a path a page is mounted under"
            )),
        })
        .collect()
}

/// The URL of a page without Bails' own query parameters: the path and the query as the request has them, its path
/// [on the host](on_the_host).
pub(crate) fn base_url(uri: &Uri) -> String {
    let path = on_the_host(uri.path());
    let kept: Vec<&str> = uri
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter(|pair| {
            let name = pair.split_once('=').map_or(*pair, |(name, _)| name);
            !is_reserved(&percent_decode_str(name).decode_utf8_lossy())
        })
        .collect();
    if kept.is_empty() {
        path.into_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

/// `path`, a request's path, as Bails writes it back, never one a browser takes for another host's (#339): each `\`,
/// which a browser reads as `/`, is written `%5C`, which the routes decode to the same segment, so `/\evil.example`, a
/// page mounted at `/{slug}`, comes back as `/%5Cevil.example`; and a run of `/` at its start, which no route matches,
/// is written as one.
fn on_the_host(path: &str) -> Cow<'_, str> {
    let slashes = path.len() - path.trim_start_matches('/').len();
    let path = &path[slashes.saturating_sub(1)..];
    if path.contains('\\') {
        Cow::Owned(path.replace('\\', "%5C"))
    } else {
        Cow::Borrowed(path)
    }
}

/// What `path` has after its first `count` segments: `/7/lines` of `/orders/7/lines` after one; nothing for `/`.
fn after_segments(path: &str, count: usize) -> &str {
    let rest = path.match_indices('/').nth(count).map_or("", |(at, _)| &path[at..]);
    if rest == "/" { "" } else { rest }
}

/// `url` with its query's parameter `name` set to `value`, in place of those it had.
pub(crate) fn with_query(url: &str, name: &str, value: &str) -> String {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut out = path.to_owned();
    let kept = query.split('&').filter(|pair| {
        let own = form_urlencoded::parse(pair.as_bytes()).next();
        own.is_some_and(|(own, _)| own != name)
    });
    let set = form_urlencoded::Serializer::new(String::new())
        .append_pair(name, value)
        .finish();
    for (index, pair) in kept.chain([&*set]).enumerate() {
        out.push(if index == 0 { '?' } else { '&' });
        out.push_str(pair);
    }
    out
}

/// `url` with `fragment`, not encoded yet, in place of the one it had (#1385); without any when it is empty.
pub(crate) fn with_fragment(mut url: String, fragment: &str) -> String {
    url.truncate(url.find('#').unwrap_or(url.len()));
    if !fragment.is_empty() {
        url.push('#');
        url.extend(utf8_percent_encode(fragment, FRAGMENT));
    }
    url
}

/// `url` with one of Bails' own query parameters added.
pub(crate) fn with_param(url: &str, name: &str, value: &str) -> String {
    let mut out = String::with_capacity(url.len() + name.len() + value.len() + 2);
    out.push_str(url);
    push_param(&mut out, name, &[value]);
    out
}

/// Adds one of Bails' own query parameters to `url`, in place: `name`, and the value made of `parts`, one after the
/// other, each percent-encoded as [`with_param`] encodes the whole, so a value need not be made first (#168).
pub(crate) fn push_param(url: &mut String, name: &str, parts: &[&str]) {
    url.push(if url.contains('?') { '&' } else { '?' });
    url.push_str(name);
    url.push('=');
    for part in parts {
        for chunk in utf8_percent_encode(part, QUERY_VALUE) {
            url.push_str(chunk);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    fn route(pattern: &str) -> Route {
        Route::for_test::<()>(pattern)
    }

    #[test]
    fn a_query_s_parameter_is_set_and_the_others_kept() {
        for (url, name, value, set) in [
            ("", "tab", "billing", "?tab=billing"),
            ("/settings", "tab", "billing", "/settings?tab=billing"),
            (
                "/settings?tab=profile&q=a%20b",
                "tab",
                "billing",
                "/settings?q=a%20b&tab=billing",
            ),
            (
                "/settings?tabs=1&tab&tab=x",
                "tab",
                "history",
                "/settings?tabs=1&tab=history",
            ),
            ("/settings", "q", "a&b=c", "/settings?q=a%26b%3Dc"),
        ] {
            assert_eq!(with_query(url, name, value), set);
        }
    }

    #[test]
    fn a_route_is_under_whole_literal_segments() {
        let prefix = |path: &str| parse_prefix(path).unwrap();

        assert!(route("/admin").is_under(&prefix("/admin")));
        assert!(route("/admin/{id}").is_under(&prefix("/admin")));
        assert!(route("/admin/users/{id}").is_under(&prefix("/admin/users")));
        assert!(route("/shop").is_under(&prefix("/")));
        assert!(!route("/administrator").is_under(&prefix("/admin")));
        assert!(!route("/adm").is_under(&prefix("/admin")));
        assert!(!route("/admin/{id}").is_under(&prefix("/admin/users")));
        assert!(!route("/{section}/users").is_under(&prefix("/admin")));
        assert!(!route("/").is_under(&prefix("/admin")));
    }

    #[test]
    fn a_prefix_has_literal_segments_only() {
        assert_eq!(parse_prefix("/").unwrap(), Vec::<String>::new());
        assert_eq!(parse_prefix("/admin/users").unwrap(), ["admin", "users"]);
        for path in ["admin", "/admin/", "/admin/{id}", "/a//b", "/_bails/x", "/a%20b"] {
            assert!(parse_prefix(path).is_err(), "{path}");
        }
    }

    #[test]
    fn a_page_renders_next_into_a_buffer_the_size_of_its_last_answer_up_to_a_limit() {
        let route = route("/customers");
        assert_eq!(route.size_hint(), 0);

        route.rendered(658_612);
        assert_eq!(route.size_hint(), 658_612);

        route.rendered(100 << 20);
        assert_eq!(route.size_hint(), MAX_SIZE_HINT);

        route.rendered(1_024);
        assert_eq!(route.size_hint(), 1_024);
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Customer {
        id: u64,
        tab: Option<String>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Nothing;

    #[test]
    fn malformed_paths_are_refused() {
        for (pattern, problem) in [
            ("customers", "starts with `/`"),
            ("/customers/", "no `/` at its end"),
            ("/a//b", "no empty segments"),
            ("/a/{1x}", "does not name a parameter"),
            ("/a/{}", "does not name a parameter"),
            ("/a/{id}/{id}", "comes twice"),
            ("/a/{s}", "Bails' own"),
            ("/a/{r}", "Bails' own"),
            ("/_bails", "Bails' own"),
            ("/_bails/client.js", "Bails' own"),
            ("/a/x{id}", "holds `{`"),
            ("/a?b", "holds `{`, `}`, `?`"),
            ("/a/{?}", "does not name a parameter"),
            ("/a/{id?*}", "does not name a parameter"),
            ("/a/{id}/{id?}", "comes twice"),
            ("/a/{s*}", "Bails' own"),
            ("/a/{id?}/b", "may be left out"),
            ("/a/{id?}/{tab}", "may be left out"),
            ("/a/{path*}/b", "takes the rest"),
            ("/a/{path*}/{id?}", "takes the rest"),
        ] {
            let error = parse_pattern(pattern).map(|_| ()).unwrap_err();
            assert!(error.contains(problem), "{pattern}: {error}");
        }
        assert!(parse_pattern("/").unwrap().is_empty());
    }

    #[test]
    fn a_page_s_mount_is_named_by_its_type_and_its_pattern() {
        struct Orders;
        struct Other;
        let mut routes = Routes::default();
        routes.mount::<Orders>("/orders", Target::Page(Box::new(())));
        routes.mount::<Other>("/other", Target::Page(Box::new(())));
        let orders = MountId::of(type_name::<Orders>(), "/orders");
        assert_eq!(routes.page_by_mount(orders).map(Route::pattern), Some("/orders"));
        assert_eq!(routes.routes[0].mount_id(), orders);
        assert_eq!(
            orders,
            MountId::of(type_name::<Orders>(), "/orders"),
            "the same in every run"
        );
        assert_ne!(orders, MountId::of(type_name::<Orders>(), "/shop/orders"), "moved");
        assert_ne!(orders, MountId::of(type_name::<Other>(), "/orders"), "replaced");
        assert_ne!(MountId::of("ab", "c"), MountId::of("a", "bc"), "each part is framed");
        assert!(routes.page_by_mount(MountId(0)).is_none());
    }

    #[test]
    fn a_push_token_s_parameters_read_as_those_of_the_url_they_write() {
        #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        struct Shelf {
            id: String,
            tab: Option<String>,
            page: u32,
        }
        let route = Route::for_test::<Shelf>("/shelves/{id}");
        let shelf = Shelf {
            id: "a~b&c=d e+f%20g?h#i/j\u{fc}".to_owned(),
            tab: Some("x=y&z".to_owned()),
            page: 3,
        };
        let encoded = Written::of(&shelf).unwrap().encoded();
        assert_eq!(route.encoded_params::<Shelf>(&encoded).unwrap(), shelf);
        // The path's parameter is the path's alone, as in a URL: a second value of it is left out.
        let twice = format!("{encoded}&id=other");
        assert_eq!(route.encoded_params::<Shelf>(&twice).unwrap(), shelf);
        let error = route.encoded_params::<Shelf>("id=a&page=many").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BadRequest);
    }

    #[test]
    fn literal_segments_win_over_parameters() {
        let routes = Routes {
            seal: None,
            has_more_paths: false,
            routes: vec![
                route("/customers/{id}"),
                route("/customers/new"),
                route("/{kind}/new"),
                route("/"),
            ],
            by_type: HashMap::new(),
            by_mount: HashMap::new(),
            by_name: BTreeMap::new(),
            url_listeners: Vec::new(),
            home: None,
            base: None,
            sites: Arc::default(),
        };

        let (found, params) = routes.find("/customers/new").unwrap();
        assert_eq!(found.pattern(), "/customers/new");
        assert!(params.is_empty());

        let (found, params) = routes.find("/customers/Ana%20B").unwrap();
        assert_eq!(found.pattern(), "/customers/{id}");
        assert_eq!(params, [("id".to_owned(), "Ana B".to_owned())]);

        assert_eq!(routes.find("/shops/new").unwrap().0.pattern(), "/{kind}/new");
        assert_eq!(routes.find("/").unwrap().0.pattern(), "/");
        assert!(routes.find("/customers/42/").is_none());
        assert!(routes.find("/customers").is_none());
        assert!(routes.find("/customers/%FF").is_none(), "not UTF-8");
    }

    /// The patterns mounted, each for a page of its own type name.
    fn routes(patterns: &[&str]) -> Routes {
        Routes {
            routes: patterns.iter().map(|pattern| route(pattern)).collect(),
            ..Routes::default()
        }
    }

    #[test]
    fn a_path_may_end_before_its_optional_segments() {
        let routes = routes(&["/search/{term?}/{page?}", "/search/all", "/search/{term}/{page}/print"]);
        let found = |path: &str| {
            let (route, params) = routes.find(path)?;
            let params: Vec<String> = params.iter().map(|(name, value)| format!("{name}={value}")).collect();
            Some(format!("{} {}", route.pattern(), params.join(" ")))
        };

        assert_eq!(found("/search").unwrap(), "/search/{term?}/{page?} ");
        assert_eq!(found("/search/a%20b").unwrap(), "/search/{term?}/{page?} term=a b");
        assert_eq!(found("/search/a/2").unwrap(), "/search/{term?}/{page?} term=a page=2");
        assert_eq!(found("/search/all").unwrap(), "/search/all ");
        assert_eq!(
            found("/search/a/2/print").unwrap(),
            "/search/{term}/{page}/print term=a page=2"
        );
        for path in ["/search/", "/search//2", "/search/a/", "/search/a/2/3", "/"] {
            assert!(found(path).is_none(), "{path}");
        }
    }

    #[test]
    fn a_rest_segment_takes_what_is_left_of_the_path() {
        let routes = routes(&["/docs/{path*}", "/docs/{page}", "/docs/new", "/docs", "/{all*}"]);
        let found = |path: &str| {
            let (route, params) = routes.find(path)?;
            Some((
                route.pattern().to_owned(),
                params.into_iter().next().map(|(_, value)| value),
            ))
        };
        let of = |pattern: &str, value: Option<&str>| Some((pattern.to_owned(), value.map(str::to_owned)));

        assert_eq!(found("/docs"), of("/docs", None));
        assert_eq!(found("/docs/new"), of("/docs/new", None));
        assert_eq!(found("/docs/a"), of("/docs/{page}", Some("a")));
        assert_eq!(found("/docs/a%20b/c"), of("/docs/{path*}", Some("a b/c")));
        assert_eq!(found("/other/x"), of("/{all*}", Some("other/x")));
        assert_eq!(found("/"), of("/{all*}", None));
        assert_eq!(found("/_bails/x"), None);
    }

    #[test]
    fn a_rest_segment_never_names_another_path() {
        let routes = routes(&["/files/{path*}"]);
        for path in [
            "/files/../secret",
            "/files/a/%2e%2E/secret",
            "/files/./a",
            "/files/a%2Fb",
            "/files/..%2Fsecret",
            "/files/..%5Csecret",
            "/files/a%00b",
            "/files//etc/passwd",
            "/files/a/",
        ] {
            assert!(routes.find(path).is_none(), "{path}");
        }
        for value in ["../secret", "a//b", "/a", "a/", "a/./b", "a\\b", "a\0"] {
            let error = route("/files/{path*}").url(&[("path", value)]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Internal, "{value}");
        }
    }

    #[test]
    fn optional_and_rest_segments_are_written_when_they_have_a_value() {
        let search = route("/search/{term?}/{page?}");
        assert_eq!(search.url(&()).unwrap(), "/search");
        assert_eq!(search.url(&[("term", "")]).unwrap(), "/search");
        assert_eq!(
            search.url(&[("term", "a/b"), ("sort", "up")]).unwrap(),
            "/search/a%2Fb?sort=up"
        );
        assert_eq!(search.url(&[("page", "2"), ("term", "a")]).unwrap(), "/search/a/2");
        let error = search.url(&[("page", "2")]).unwrap_err();
        assert!(error.message().contains("comes after `term`"), "{error}");

        let docs = route("/docs/{path*}");
        assert_eq!(docs.url(&()).unwrap(), "/docs");
        assert_eq!(docs.url(&[("path", "guide/a b?")]).unwrap(), "/docs/guide/a%20b%3F");
        assert_eq!(route("/{path*}").url(&()).unwrap(), "/");
    }

    #[test]
    #[should_panic(expected = "a page is mounted at `/docs/{path*}` already")]
    fn two_rest_segments_at_one_place_are_refused() {
        struct One;
        struct Two;
        let mut routes = Routes::default();
        routes.mount::<One>("/docs/{path*}", Target::Page(Box::new(())));
        routes.mount::<Two>("/docs/{rest*}", Target::Page(Box::new(())));
    }

    #[test]
    fn no_page_answers_under_bails_own_path() {
        let routes = Routes {
            seal: None,
            has_more_paths: false,
            routes: vec![route("/{page}"), route("/{kind}/{name}")],
            by_type: HashMap::new(),
            by_mount: HashMap::new(),
            by_name: BTreeMap::new(),
            url_listeners: Vec::new(),
            home: None,
            base: None,
            sites: Arc::default(),
        };

        assert!(routes.find("/_bails").is_none());
        assert!(routes.find("/_bails/client.js").is_none());
        assert_eq!(routes.find("/_bailsx").unwrap().0.pattern(), "/{page}");
    }

    #[test]
    fn parameters_convert_from_the_path_and_the_query() {
        let customers = route("/customers/{id}");
        let query = [
            ("tab".to_owned(), "orders".to_owned()),
            ("s".to_owned(), "1.2".to_owned()),
        ];

        let params: Customer = customers.params(vec![("id".into(), "42".into())], &query).unwrap();
        assert_eq!(
            params,
            Customer {
                id: 42,
                tab: Some("orders".into())
            }
        );

        let path_wins = [("id".to_owned(), "7".to_owned())];
        let params: Customer = customers.params(vec![("id".into(), "42".into())], &path_wins).unwrap();
        assert_eq!(params.id, 42);

        let error = customers
            .params::<Customer>(vec![("id".into(), "x".into())], &[])
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BadRequest);
    }

    #[test]
    fn a_list_goes_through_the_query_and_never_the_path() {
        #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        struct Tags {
            tag: Vec<String>,
        }
        let tags = Tags {
            tag: vec!["a b".into(), "c&d".into()],
        };
        let products = route("/products");
        assert_eq!(products.url(&tags).unwrap(), "/products?tag=a+b&tag=c%26d");
        let encoded = Written::of(&tags).unwrap().encoded();
        assert_eq!(products.encoded_params::<Tags>(&encoded).unwrap(), tags);

        for pattern in ["/tags/{tag}", "/tags/{tag?}", "/tags/{tag*}"] {
            let by_path = route(pattern);
            for tag in [vec![], vec!["a".to_owned()]] {
                let error = by_path.url(&Tags { tag }).unwrap_err();
                assert!(error.message().contains("`tag`"), "{}", error.message());
                assert!(error.message().contains("is a list"), "{}", error.message());
            }
            let error = by_path
                .params::<Tags>(vec![("tag".into(), "a".into())], &[])
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::BadRequest);
            assert!(error.message().contains("`tag` is a list"), "{}", error.message());
        }
        assert!(route("/tags/{tag?}").params::<Tags>(Vec::new(), &[]).is_err());
    }

    #[test]
    fn a_page_without_parameters_takes_any_query() {
        let page = route("/");
        let query = [("utm_source".to_owned(), "mail".to_owned())];

        page.params::<()>(Vec::new(), &query).unwrap();
        assert_eq!(page.params::<Nothing>(Vec::new(), &query).unwrap(), Nothing);
    }

    #[test]
    fn a_url_is_written_from_the_parameters() {
        let customers = route("/customers/{id}");

        assert_eq!(customers.url(&Customer { id: 42, tab: None }).unwrap(), "/customers/42");
        assert_eq!(
            customers
                .url(&Customer {
                    id: 42,
                    tab: Some("a b&c".into())
                })
                .unwrap(),
            "/customers/42?tab=a+b%26c"
        );
        assert_eq!(route("/").url(&()).unwrap(), "/");
        assert_eq!(
            route("/shops/{name}").url(&[("name", "a/b c")]).unwrap(),
            "/shops/a%2Fb%20c"
        );

        assert!(
            route("/shops/{name}")
                .url(&())
                .unwrap_err()
                .message()
                .contains("have no `name`")
        );
        assert!(
            route("/shops")
                .url(&[("s", "1")])
                .unwrap_err()
                .message()
                .contains("Bails' own")
        );
    }

    #[test]
    fn bails_own_parameters_come_and_go() {
        let uri: Uri = "/search?q=shoes&s=1.2&e=form:save.submit&page=2&r=list.rows"
            .parse()
            .unwrap();

        let base = base_url(&uri);

        assert_eq!(base, "/search?q=shoes&page=2");
        assert_eq!(with_param(&base, STATE_PARAM, "9.3"), "/search?q=shoes&page=2&s=9.3");
        assert_eq!(
            with_param("/counter", EVENT_PARAM, "form:save.submit"),
            "/counter?e=form:save.submit"
        );
        assert_eq!(base_url(&"/counter?s=1.0".parse().unwrap()), "/counter");
    }

    #[test]
    fn a_request_s_path_comes_back_on_the_host() {
        for (path, written) in [
            ("/\\evil.example", "/%5Cevil.example"),
            ("/\\evil.example?tab=2&s=1.0", "/%5Cevil.example?tab=2"),
            ("/orders/\\x\\y", "/orders/%5Cx%5Cy"),
            ("//evil.example/x", "/evil.example/x"),
            ("///\\evil.example", "/%5Cevil.example"),
            ("/%2Fevil.example", "/%2Fevil.example"),
            ("/%5Cevil.example", "/%5Cevil.example"),
            ("/orders//x", "/orders//x"),
            ("/", "/"),
        ] {
            let url = base_url(&path.parse().unwrap());
            assert_eq!(url, written, "{path}");
            assert!(!crate::app::base::is_protocol_relative(&url), "{path}");
        }
        // The same page, with the same parameters: the routes read `%5C` as the `\\` it stands for.
        struct Post;
        let mut routes = Routes::default();
        routes.mount::<Post>("/{slug}", Target::Page(Box::new(())));
        let (_, params) = routes.find("/%5Cevil.example").unwrap();
        assert_eq!(params, [("slug".to_owned(), "\\evil.example".to_owned())]);
    }

    #[test]
    fn a_parameter_added_in_parts_reads_as_the_whole_one() {
        for url in ["/counter", "/search?q=shoes", "/a%20b?c=d%26e"] {
            for parts in [
                &["form:save", ".", "submit"][..],
                &["rows:7:name", ".", "click", "~", "Ab-_09"],
                &["a b", "&", "c=d", "#", "%", "+", "<>\"`", "año", "\u{7f}\n"],
                &[],
                &[""],
            ] {
                // As `with_param` wrote it before #168.
                let separator = if url.contains('?') { '&' } else { '?' };
                let whole = format!(
                    "{url}{separator}e={}",
                    utf8_percent_encode(&parts.concat(), QUERY_VALUE)
                );
                let mut added = url.to_owned();
                push_param(&mut added, EVENT_PARAM, parts);
                assert_eq!(added, whole, "{url} {parts:?}");
                assert_eq!(with_param(url, EVENT_PARAM, &parts.concat()), whole, "{url} {parts:?}");
            }
        }
    }
}
