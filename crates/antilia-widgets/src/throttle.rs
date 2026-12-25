//! The throttle (#419), as Advanced Widgets' `ThrottlePanel` and `ThrottleButton`: the user chooses how the server
//! slows their session down, [`bails::slowdown`], to watch the veils and the progress bars on a fast network.

use std::fmt;
use std::sync::Arc;

use bails::ajax::AjaxAttributes;
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::ChoiceRenderer;
use bails::markup::ElementKind;
use bails::push::Timer;
use bails::slowdown::{AnswerDelay, Slowdown, UploadSpeed};
use bails::{
    Announcement, Args, Child, Children, Component, ComponentExt, ComponentPath, Container, Error, ErrorKind,
    EventContext, Head, Lens, Markup, RenderContext, Result, Template, current,
};
use serde::{Deserialize, Serialize};

use crate::shared::Shared;
use crate::{
    Button, ButtonOptions, ButtonSize, ButtonVariant, Dropdown, Popover, PopoverOptions, PopoverPlacement,
    PopoverState, assets,
};

#[cfg(feature = "font-awesome")]
use crate::font_awesome::GAUGE;

#[cfg(not(feature = "font-awesome"))]
const GAUGE: crate::Icon = crate::Icon::svg(
    "<svg aria-hidden=\"true\" focusable=\"false\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" \
     stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M4 18a9 9 0 1 1 16 0 \
     M12 14l4-5\"></path></svg>",
);

/// The style sheet of the throttle, Advanced Widgets' `antilia-throttle.css`.
pub(crate) static THROTTLE_CSS: Asset = Asset::new(
    "widgets/throttle.css",
    "text/css; charset=utf-8",
    include_bytes!("throttle.css"),
);

#[bails::template("throttle.html")]
struct ThrottleView;

fn view(id: &str) -> &'static Markup {
    ThrottleView::<(), ()>::markup()
        .find(id)
        .expect("throttle.html has the panel and the button")
}

/// What a [`ThrottlePanel`] announces to the page once the user changed the session's slowdown, which the other
/// throttles of the page show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlowdownChanged {
    /// The session's slowdown now.
    pub slowdown: Slowdown,
    from: ComponentPath,
}

/// The session's slowdown in the two drop-downs of Advanced Widgets' `ThrottlePanel`: the delay before each Ajax
/// answer and the speed uploads are read at. A change keeps the slowdown in the session at once, its own events never
/// waiting, and is [announced](SlowdownChanged).
///
/// ```
/// use antilia_widgets::ThrottlePanel;
/// use bails::lens;
/// use bails::slowdown::Slowdown;
///
/// struct Upload {
///     slowdown: Slowdown,
/// }
///
/// let throttle = ThrottlePanel::new(lens!(Upload => slowdown));
/// # fn of<C: bails::Component<Upload>>(_: C) {}
/// # of(throttle);
/// ```
pub struct ThrottlePanel<S, L> {
    lens: Shared<L>,
    children: Box<dyn Children<S>>,
}

impl<S, L> ThrottlePanel<S, L>
where
    S: Send + Sync + 'static,
    L: Lens<S, Target = Slowdown> + 'static,
{
    /// A panel of the slowdown `lens` points at, which the page reads from the session as it starts:
    /// [`PageContext::slowdown`](bails::PageContext::slowdown).
    pub fn new(lens: L) -> Self {
        let lens = Shared(Arc::new(lens));
        let exempt = AjaxAttributes::default().unslowed();
        let delay = Dropdown::new(lens.clone().then(DelayOf), |_: &S| AnswerDelay::ALL.to_vec())
            .renderer(Named)
            .required()
            .on_update("change", changed(lens.clone()))
            .ajax_attributes("change", exempt.clone());
        let upload = Dropdown::new(lens.clone().then(UploadOf), |_: &S| UploadSpeed::ALL.to_vec())
            .renderer(Named)
            .required()
            .on_update("change", changed(lens.clone()))
            .ajax_attributes("change", exempt);
        let timerless = Container::empty().visible_when(|_: &S| current::extension::<Timer>().is_none());
        Self {
            lens,
            children: Box::new(throttle_view::Panel {
                delay,
                upload,
                timerless,
            }),
        }
    }
}

/// Keeps the slowdown `lens` points at in the session, and announces it.
fn changed<S, L>(lens: L) -> impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static
where
    L: Lens<S, Target = Slowdown> + 'static,
{
    move |state: &mut S, cx: &mut EventContext<'_>| {
        let Some(slowdown) = lens.get(state).copied() else {
            return;
        };
        cx.set_slowdown(slowdown);
        let from = cx.path().parent().unwrap_or_else(ComponentPath::root);
        cx.announce(SlowdownChanged { slowdown, from });
    }
}

/// An error unless `markup` is an element with a body, which the component of `name` writes its own into.
fn needs_element(markup: &Markup, name: &str) -> Result<()> {
    match markup.element() {
        Some(element) if element.kind() == ElementKind::Normal && markup.has_tag() => Ok(()),
        _ => Err(Error::new(
            ErrorKind::Internal,
            format!("{}: a {name} needs an element of its own", markup.location()),
        )),
    }
}

impl<S, L> Component<S> for ThrottlePanel<S, L>
where
    S: Send + Sync,
    L: Lens<S, Target = Slowdown>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_element(markup, "ThrottlePanel")?;
        cx.append_attribute("class", "antilia-throttle", " ");
        cx.open_tag(markup);
        cx.render_body(view("panel"), &*self.children, state)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// A change of another throttle renders it again.
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(view("panel"), &*self.children, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(view("panel"), &*self.children, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(view("panel"))
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        announcement.hear(|changed: &SlowdownChanged, state: &mut S, cx: &mut EventContext<'_>| {
            self.lens.set(state, changed.slowdown);
            if *cx.path() != changed.from {
                let path = cx.path().clone();
                cx.add(&path);
            }
            Ok(())
        });
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }
}

impl<S, L> fmt::Debug for ThrottlePanel<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ThrottlePanel").finish_non_exhaustive()
    }
}

fn styles(head: &mut Head<'_>) {
    for style in [&assets::THEMES_CSS, &assets::LOOK_CSS, &THROTTLE_CSS] {
        head.style(style.url());
    }
}

/// What the page state keeps of a [`ThrottleButton`]: the session's slowdown, and its popover.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThrottleState {
    /// The session's slowdown, as the page last read it.
    pub slowdown: Slowdown,
    /// The popover of the panel.
    pub settings: PopoverState,
}

impl ThrottleState {
    /// The state of a button of the session's `slowdown`, its popover closed:
    /// `ThrottleState::new(cx.slowdown())` as the page starts.
    pub fn new(slowdown: Slowdown) -> Self {
        Self {
            slowdown,
            settings: PopoverState::default(),
        }
    }
}

/// Advanced Widgets' `ThrottleButton`: a gauge that opens a [`ThrottlePanel`] in a popover, and a dot on it while
/// the session slows down, which says how.
///
/// ```
/// use antilia_widgets::{ThrottleButton, ThrottleState};
/// use bails::lens;
///
/// struct Frame {
///     throttle: ThrottleState,
/// }
///
/// let throttle = ThrottleButton::new(lens!(Frame => throttle));
/// # fn of<C: bails::Component<Frame>>(_: C) {}
/// # of(throttle);
/// ```
pub struct ThrottleButton<S, L> {
    lens: Shared<L>,
    children: Box<dyn Children<S>>,
}

impl<S, L> ThrottleButton<S, L>
where
    S: Send + Sync + 'static,
    L: Lens<S, Target = ThrottleState> + 'static,
{
    /// A button of the [`ThrottleState`] `lens` points at.
    pub fn new(lens: L) -> Self {
        let lens = Shared(Arc::new(lens));
        let open = {
            let lens = lens.clone();
            move |state: &mut S, cx: &mut EventContext<'_>| {
                let slowdown = cx.slowdown();
                let (Some(throttle), Some(button)) = (lens.get_mut(state), cx.path().parent()) else {
                    return;
                };
                throttle.slowdown = slowdown;
                let trigger = cx.path().markup_id();
                if let (Ok(settings), Ok(dot)) = (button.child("settings"), button.child("state")) {
                    throttle.settings.open(cx, &settings, trigger);
                    cx.add(&dot);
                }
            }
        };
        let open = Button::new(|_: &S| {
            ButtonOptions::new(text("antilia-throttle-button", "Slow down Ajax and uploads"))
                .icon(GAUGE)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Small)
                .icon_only()
        })
        .with_markup_id()
        .on("click", open)
        .ajax_attributes("click", AjaxAttributes::default().unslowed());
        let settings = Popover::new(lens.clone().then(SettingsOf), |_: &S| {
            PopoverOptions::new()
                .title(text("antilia-throttle-title", "Slow down"))
                .placement(PopoverPlacement::BottomRight)
                .max_width("22rem")
        })
        .with_children(throttle_view::button::Settings {
            throttle: ThrottlePanel::new(lens.clone().then(SlowdownOf)),
        })
        .ajax_attributes(crate::popover::CLOSE_EVENT, AjaxAttributes::default().unslowed());
        Self {
            children: Box::new(throttle_view::Button {
                open,
                state: Dot(lens.clone().then(SlowdownOf)),
                settings,
            }),
            lens,
        }
    }
}

/// The application's text `key` in the request's language, or `english` without it.
fn text(key: &str, english: &str) -> String {
    current::request()
        .and_then(|request| request.text(key).ok())
        .unwrap_or_else(|| english.to_owned())
}

impl<S, L> Component<S> for ThrottleButton<S, L>
where
    S: Send + Sync,
    L: Lens<S, Target = ThrottleState>,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        needs_element(markup, "ThrottleButton")?;
        cx.open_tag(markup);
        cx.render_body(view("button"), &*self.children, state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(view("button"), &*self.children, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(view("button"), &*self.children, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(view("button"))
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        announcement.hear(|changed: &SlowdownChanged, state: &mut S, cx: &mut EventContext<'_>| {
            if let Some(throttle) = self.lens.get_mut(state) {
                throttle.slowdown = changed.slowdown;
            }
            if let Ok(dot) = cx.path().child("state") {
                cx.add(&dot);
            }
            Ok(())
        });
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }
}

impl<S, L> fmt::Debug for ThrottleButton<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ThrottleButton").finish_non_exhaustive()
    }
}

/// The dot on the button: hidden while nothing slows down, else what does, in its text and its title.
struct Dot<L>(L);

impl<S, L: Lens<S, Target = Slowdown>> Component<S> for Dot<L> {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let slowdown = self.0.get(state).copied().unwrap_or_default();
        let mut parts = Vec::new();
        if slowdown.delay != AnswerDelay::None {
            let delay = cx.text(&format!("antilia-throttle-delay-{}", slowdown.delay.name()))?;
            parts.push(cx.text_with("antilia-throttle-state-delay", &Args::new().with("delay", delay))?);
        }
        if slowdown.upload != UploadSpeed::Full {
            let speed = cx.text(&format!("antilia-throttle-upload-{}", slowdown.upload.name()))?;
            parts.push(cx.text_with("antilia-throttle-state-upload", &Args::new().with("speed", speed))?);
        }
        let described = parts.join(" · ");
        if slowdown.is_slowing() {
            cx.set_attribute("title", &described);
        } else {
            cx.set_attribute("hidden", "hidden");
        }
        cx.open_tag(markup);
        cx.out().text(&described);
        cx.close_tag(markup);
        Ok(())
    }

    /// A change renders it again.
    fn has_markup_id(&self) -> bool {
        true
    }
}

/// Shows a delay or a speed by its name, labelled by the widget's text of it.
#[derive(Clone, Copy)]
struct Named;

impl ChoiceRenderer<AnswerDelay> for Named {
    fn value(&self, delay: &AnswerDelay) -> String {
        delay.name().to_owned()
    }

    fn label(&self, delay: &AnswerDelay, cx: &RenderContext<'_>) -> String {
        cx.text(&format!("antilia-throttle-delay-{}", delay.name()))
            .unwrap_or_else(|_| delay.name().to_owned())
    }
}

impl ChoiceRenderer<UploadSpeed> for Named {
    fn value(&self, speed: &UploadSpeed) -> String {
        speed.name().to_owned()
    }

    fn label(&self, speed: &UploadSpeed, cx: &RenderContext<'_>) -> String {
        cx.text(&format!("antilia-throttle-upload-{}", speed.name()))
            .unwrap_or_else(|_| speed.name().to_owned())
    }
}

macro_rules! field_lens {
    ($name:ident: $from:ty => $field:ident: $to:ty) => {
        #[derive(Clone, Copy)]
        struct $name;

        impl Lens<$from> for $name {
            type Target = $to;

            fn get<'s>(&self, state: &'s $from) -> Option<&'s $to> {
                Some(&state.$field)
            }

            fn get_mut<'s>(&self, state: &'s mut $from) -> Option<&'s mut $to> {
                Some(&mut state.$field)
            }
        }
    };
}

field_lens!(DelayOf: Slowdown => delay: AnswerDelay);
field_lens!(UploadOf: Slowdown => upload: UploadSpeed);
field_lens!(SlowdownOf: ThrottleState => slowdown: Slowdown);
field_lens!(SettingsOf: ThrottleState => settings: PopoverState);
