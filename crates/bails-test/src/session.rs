//! The session of the tester's browser, read and changed between its requests (#1610).

use bails::SessionRenewal;
use bails::session::SessionData;
use http::{Method, Request};

use crate::Tester;

#[doc(inline)]
pub use bails::inspect::SessionChange;

impl Tester {
    /// A copy of the session's data (#1610), as the application's store keeps it now; the default when the tester has no
    /// session, or its session keeps no data, as a handler would find it. The data tells whether a user is signed in,
    /// as Bails does not know: `tester.session::<Visit>().await.user.is_some()`. Reading does not renew the session.
    ///
    /// # Panics
    ///
    /// When the application's [session data](bails::AppBuilder::session) is not an `S`, or its store fails.
    pub async fn session<S: SessionData>(&self) -> S {
        let request = self.session_request();
        match self
            .app
            .read_session::<S>(request.headers(), SessionRenewal::Leave)
            .await
        {
            Ok(session) => session.map(|session| session.into_data()).unwrap_or_default(),
            Err(error) => panic!("cannot read the session: {error}"),
        }
    }

    /// Changes the session as a handler does (#1610), with no page and no sign-in page, and gives what `change` gives:
    /// before a page is started, to sign a user in, or to set a preference or the language.
    ///
    /// ```
    /// # use bails::App;
    /// # use bails_test::Tester;
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { user: Option<String> }
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// # let app = App::builder().session::<Visit>().build();
    /// let mut tester = Tester::new(app);
    /// tester
    ///     .change_session(|session| {
    ///         session.renew();
    ///         session.data::<Visit>().user = Some("ana".to_owned());
    ///     })
    ///     .await;
    /// assert_eq!(tester.session::<Visit>().await.user.as_deref(), Some("ana"));
    /// # }
    /// ```
    ///
    /// It starts a session when the tester has none, and is kept through the application, in the store it has, as at the
    /// end of a request: the tester gets the cookies, the session listeners hear it, and a session
    /// [renewed](SessionChange::renew) or [ended](SessionChange::end) gets a new id, under which the pages of the old
    /// one are gone, the current page too. The request listeners hear nothing.
    ///
    /// # Panics
    ///
    /// When the application cannot read or keep the session, or `change` panics: nothing is kept then.
    pub async fn change_session<R>(&mut self, change: impl FnOnce(&mut SessionChange<'_>) -> R) -> R {
        let mut request = self.session_request();
        for extend in &self.extensions {
            extend(request.extensions_mut());
        }
        match self.app.change_session(request, change).await {
            Ok((given, headers)) => {
                self.keep_cookies(&headers);
                given
            }
            Err(error) => panic!("cannot change the session: {error}"),
        }
    }

    /// What tells the application the tester's session: its cookies, and the headers the test set.
    fn session_request(&self) -> Request<()> {
        self.request(Method::GET, "/")
            .body(())
            .expect("the tester's headers make a request")
    }
}
