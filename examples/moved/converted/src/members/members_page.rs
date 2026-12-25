//! `MembersPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/members/MembersPage.java`: each `todo!()` names the Java it stands for.

use bails::access::{Access, AccessContext};
use bails::{Component, DataPage, Label, ListView, Loaded, PageContext, Result, template};

#[template("members.html")]
pub struct MembersView;

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct MembersData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<(), MembersData>;

/// The page `MembersPage`, mounted at `/members`:
/// `.mount::<MembersPage>("/members")`.
pub struct MembersPage;

impl DataPage for MembersPage {
    type Params = ();
    type State = ();
    type Data = MembersData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), _cx: &PageContext<'_>) -> Result<MembersData> {
        todo!("what `MembersPage` shows: MembersPage.java:17: the ListView `rows`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(MembersView {
            layout: super::super::base::base_page(),
            rows: ListView::new(
                |_: &Shown| -> Vec<u64> {
                    todo!("MembersPage.java:17: the key of each row of the ListView `rows`, as the id of its item, made in MembersPage")
                },
                |_key: u64| members_view::Rows {
                    name: Label::new(|_: &Shown| -> String {
                        todo!("MembersPage.java:21: the text of the Label `name`, made in populateItem")
                    }),
                    email: Label::new(|_: &Shown| -> String {
                        todo!("MembersPage.java:22: the text of the Label `email`, made in populateItem")
                    }),
                    branch: Label::new(|_: &Shown| -> String {
                        todo!("MembersPage.java:23: the text of the Label `branch`, made in populateItem")
                    }),
                },
            ),
        })
    }

    fn access(_params: Option<&()>, _cx: &AccessContext<'_>) -> Access {
        todo!("MembersPage.java:14: `@AuthorizeInstantiation` of `MembersPage`")
    }
}
