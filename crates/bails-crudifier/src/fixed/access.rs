//! Who may do what: the roles of `admin.toml`, each one's rights on each table, and the users of the environment
//! variable `BAILS_ADMIN_USERS`, each with a role.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use antilia_widgets::crud::{Facet, Write};
use bails::PageContext;
use bails::access::{Access, AccessContext, AccessRule};
use bails::sign_in::SignInLimit;

/// The variable of the environment that names the users: `name:role:password`, several separated by commas.
pub const USERS: &str = "BAILS_ADMIN_USERS";

/// The name of the audit log among the tables of `admin.toml`; `*` does not give it.
pub const AUDIT: &str = "audit";

/// The failed attempts to sign in as a user from an address before both wait, and how long the count lasts.
const FAILURES: u32 = 5;
const WINDOW: Duration = Duration::from_secs(15 * 60);

/// What a role may do with a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    Read,
    Create,
    Edit,
    Delete,
}

impl From<Write> for Right {
    fn from(write: Write) -> Self {
        match write {
            Write::Create => Self::Create,
            Write::Edit => Self::Edit,
            Write::Delete => Self::Delete,
        }
    }
}

/// The roles of `admin.toml`: per role, per table by `schema.table`, or `*` for every table, its rights.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roles {
    roles: BTreeMap<String, BTreeMap<String, BTreeSet<Right>>>,
}

impl Roles {
    /// The roles `text` writes, as `admin.toml` does.
    ///
    /// # Errors
    ///
    /// When `text` is not TOML, or not of roles.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error| format!("admin.toml: {error}"))
    }

    /// Whether `role` has `right` on `table`: the table's own rights if the role names it, else those of `*`.
    pub fn allows(&self, role: &str, table: &str, right: Right) -> bool {
        let Some(tables) = self.roles.get(role) else {
            return false;
        };
        let rights = match tables.get(table) {
            Some(rights) => Some(rights),
            None if table != AUDIT => tables.get("*"),
            None => None,
        };
        rights.is_some_and(|rights| rights.contains(&right))
    }

    fn has(&self, role: &str) -> bool {
        self.roles.contains_key(role)
    }
}

/// A user who may sign in, and their role.
#[derive(Debug)]
struct User {
    name: String,
    role: String,
    password: String,
}

/// The roles, and the users who may sign in; the application keeps them in its extensions.
#[derive(Clone, Debug)]
pub struct Rights {
    roles: Arc<Roles>,
    users: Arc<[User]>,
    /// The attempts to sign in, counted on this server.
    limit: SignInLimit,
}

impl Rights {
    /// The roles of `roles`, as `admin.toml` writes them, and the users of `users`, as `BAILS_ADMIN_USERS` names them.
    ///
    /// # Errors
    ///
    /// When `roles` do not read, or a user is not `name:role:password` of a role of theirs.
    pub fn new(roles: &str, users: &str) -> Result<Self, String> {
        let roles = Roles::parse(roles)?;
        let mut read = Vec::new();
        for user in users.split(',').map(str::trim).filter(|user| !user.is_empty()) {
            let mut parts = user.splitn(3, ':');
            let (Some(name), Some(role), Some(password)) = (parts.next(), parts.next(), parts.next()) else {
                return Err(format!("{USERS}: a user is not name:role:password"));
            };
            if name.is_empty() || password.is_empty() {
                return Err(format!("{USERS}: a user has no name or no password"));
            }
            if !roles.has(role) {
                return Err(format!("{USERS}: the role {role} of {name} is not in admin.toml"));
            }
            read.push(User {
                name: name.to_owned(),
                role: role.to_owned(),
                password: password.to_owned(),
            });
        }
        Ok(Self {
            roles: Arc::new(roles),
            users: read.into(),
            limit: SignInLimit::new(FAILURES, WINDOW),
        })
    }

    /// The roles of `roles`, the text of the project's `admin.toml`, and the users of `BAILS_ADMIN_USERS`.
    ///
    /// # Errors
    ///
    /// As [`new`](Self::new).
    pub fn from_env(roles: &str) -> Result<Self, String> {
        Self::new(roles, &std::env::var(USERS).unwrap_or_default())
    }

    /// The limit on the failed attempts to sign in.
    pub fn limit(&self) -> &SignInLimit {
        &self.limit
    }

    /// The role of the user `name`, if `password` is theirs.
    pub fn sign_in(&self, name: &str, password: &str) -> Option<&str> {
        let mut found = None;
        for user in self.users.iter() {
            // Every user compared, each password as long as it is, so the time does not tell which matched.
            if same(user.name.as_bytes(), name.as_bytes()) & same(user.password.as_bytes(), password.as_bytes()) {
                found = Some(user.role.as_str());
            }
        }
        found
    }

    /// Whether the role `role` is in `admin.toml`.
    pub fn has_role(&self, role: &str) -> bool {
        self.roles.has(role)
    }

    /// Whether the role `role` has `right` on `table`.
    pub fn role_allows(&self, role: &str, table: &str, right: Right) -> bool {
        self.roles.allows(role, table, right)
    }

    /// Whether the user signed in to the request has `right` on `table`.
    fn allows(&self, visit: Option<&crate::Visit>, table: &str, right: Right) -> bool {
        visit
            .and_then(|visit| visit.role.as_deref())
            .is_some_and(|role| self.roles.allows(role, table, right))
    }
}

/// Whether `a` and `b` are the same, in a time that does not depend on where they differ.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    let differ = a.iter().zip(b).fold(0u8, |differ, (a, b)| differ | (a ^ b));
    (differ == 0) & (a.len() == b.len())
}

/// Whether the user of the request being answered may make `write` on `table`: what the tables' panels ask.
pub fn permits(table: &str, write: Write) -> bool {
    let Some(request) = bails::current::request() else {
        return false;
    };
    let Some(rights) = request.extension::<Rights>() else {
        return false;
    };
    let visit = request.session::<crate::Visit>().ok();
    rights.allows(visit.as_deref(), table, write.into())
}

/// Whether the user of the request being answered may read the page at `route`: what the menu and the home page ask.
pub fn reads(route: &str) -> bool {
    let table = match route {
        "/audit" => Some(AUDIT),
        _ => crate::TABLES
            .iter()
            .find(|(at, _)| *at == route)
            .map(|(_, table)| *table),
    };
    table.is_some_and(may_read)
}

/// Whether the user of the request being answered may read `table`, which did not change since the project was
/// written.
pub fn may_read(table: &str) -> bool {
    let Some(request) = bails::current::request() else {
        return false;
    };
    let changed = request
        .extension::<Changed>()
        .is_some_and(|changed| changed.0.iter().any(|at| at == table));
    let visit = request.session::<crate::Visit>().ok();
    !changed
        && request
            .extension::<Rights>()
            .is_some_and(|rights| rights.allows(visit.as_deref(), table, Right::Read))
}

/// `facet`, its values chosen in the panel that picks as `picker`, which lists the rows of the page at `route`: only if
/// the user of the request being answered may read that page, else among the values it counts.
pub fn picked(facet: Facet, picker: &'static str, route: &str) -> Facet {
    if reads(route) { facet.picker(picker) } else { facet }
}

/// Who changes a record, as the audit log writes it: the user signed in to the request.
///
/// # Errors
///
/// When the session does not read.
pub fn who(cx: &PageContext<'_>) -> bails::Result<Option<String>> {
    Ok(cx.session::<crate::Visit>()?.user.clone())
}

/// The tables changed since the project was written, or gone, by `schema.table`: their pages are refused.
#[derive(Clone, Debug, Default)]
pub struct Changed(pub Vec<String>);

/// The application's rule: a table's pages need its right to read, the audit log's too, and are refused when the
/// table changed since the project was written; the other pages need a user signed in, but the sign-in page.
pub struct Rule {
    /// The route of each table's pages, and the table by `schema.table`.
    pub tables: &'static [(&'static str, &'static str)],
}

impl AccessRule for Rule {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        if cx.is_sign_in_page() {
            return Access::Allow;
        }
        let Ok(visit) = cx.session::<crate::Visit>() else {
            return Access::Deny;
        };
        let table = match cx.route() {
            "/audit" => Some(AUDIT),
            route => self.tables.iter().find(|(at, _)| *at == route).map(|(_, table)| *table),
        };
        if let (Some(table), Some(changed)) = (table, cx.extension::<Changed>())
            && changed.0.iter().any(|at| at == table)
        {
            return Access::Deny;
        }
        let rights = cx.extension::<Rights>();
        Access::for_user(visit.user.is_some(), || match (table, rights) {
            (None, _) => true,
            (Some(table), Some(rights)) => rights.allows(Some(&*visit), table, Right::Read),
            (Some(_), None) => false,
        })
    }
}
