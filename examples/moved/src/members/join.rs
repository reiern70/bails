//! `JoinPage`, from the skeleton of `library/members/JoinPage.java`.

use bails::form::{Email, Length, Level, Range};
use bails::{
    Args, Button, CheckBox, Component, DropDownChoice, EventContext, Form, Page, PageContext, RadioChoice, Result,
    TextArea, TextField, lens, template,
};

use super::store::{BRANCHES, Branch, CARDS, Card, Member, Members};
use crate::{HomePage, service};

#[template("join.html")]
pub struct JoinView;

/// The form to become a member, with a field of each kind, at `/join`.
pub struct JoinPage;

impl Page for JoinPage {
    type Params = ();
    type State = Member;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Member> {
        Ok(Member::default())
    }

    fn build(_state: &Member) -> Box<dyn Component<Member>> {
        Box::new(JoinView {
            layout: super::super::base::base_page(),
            form: Form::new(join_view::Form {
                name: TextField::new(lens!(Member => name))
                    .required()
                    .validator(Length::max(60)),
                email: TextField::new(lens!(Member => email)).required().validator(Email),
                age: TextField::new(lens!(Member => age))
                    .required()
                    .validator(Range::between(6, 120)),
                start: TextField::new(lens!(Member => start)).required(),
                branch: DropDownChoice::optional(lens!(Member => branch), |_: &Member| {
                    vec![Branch::Centre, Branch::Harbour, Branch::Station]
                })
                .renderer(BRANCHES)
                .required(),
                card: RadioChoice::new(lens!(Member => card), |_: &Member| vec![Card::Small, Card::Large])
                    .renderer(CARDS),
                newsletter: CheckBox::new(lens!(Member => newsletter)),
                about: TextArea::new(lens!(Member => about)).validator(Length::max(300)),
                join: Button::new(|member: &mut Member, cx: &mut EventContext<'_>| {
                    if let Err(error) = join(member, cx) {
                        cx.fail(error);
                    }
                }),
            }),
        })
    }
}

fn join(member: &Member, cx: &mut EventContext<'_>) -> Result<()> {
    service::<Members>(cx.extension())?.add(member.clone());
    let joined = cx.text_with("joined", &Args::new().with("name", member.name.clone()))?;
    cx.message_on_next_page(Level::Success, joined);
    cx.redirect::<HomePage>(())
}
