//! `MembersPage`, from the skeleton of `library/members/MembersPage.java`.

use bails::access::{Access, AccessContext};
use bails::form::ChoiceKey;
use bails::{Component, DataPage, Label, ListView, Loaded, PageContext, Result, Text, template};

use super::store::{Member, Members};
use crate::{service, session};

#[template("members.html")]
pub struct MembersView;

type Shown = Loaded<(), Vec<Member>>;

/// Who joined, for the librarian alone, at `/members`.
pub struct MembersPage;

impl DataPage for MembersPage {
    type Params = ();
    type State = ();
    type Data = Vec<Member>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Vec<Member>> {
        Ok(service::<Members>(cx.extension())?.all())
    }

    fn build(_page: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(MembersView {
            layout: super::super::base::base_page(),
            // Nobody leaves the library, so the place of a member is their key.
            rows: ListView::new(
                |page: &Shown| (0..page.data().len()).collect::<Vec<_>>(),
                |at: usize| members_view::Rows {
                    name: Label::new(move |page: &Shown| page.data()[at].name.clone()),
                    email: Label::new(move |page: &Shown| page.data()[at].email.clone()),
                    branch: Label::new(move |page: &Shown| {
                        let branch = &page.data()[at].branch;
                        let key = branch.as_ref().map(ChoiceKey::key).unwrap_or_default();
                        Text::new(format!("Branch-{key}"))
                    }),
                },
            ),
        })
    }

    /// `@AuthorizeInstantiation("LIBRARIAN")`.
    fn access(_params: Option<&()>, cx: &AccessContext<'_>) -> Access {
        session::librarian(cx)
    }
}
