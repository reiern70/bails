//! The downloads, `/downloads`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use antilia_widgets::{
    ButtonExt, ButtonOptions, ButtonVariant, Dropdown, Icon, Notification, NotifyExt, Tabs, font_awesome,
};
use bails::form::{Level, Range};
use bails::{
    Answer, Args, Button, Component, ComponentExt, Container, Download, DownloadMode, Error, ErrorKind, EventContext,
    Form, Link, Markup, Page, PageContext, Params, RenderContext, Resource, ResourceContext, Result, TextField,
    template,
};
use http::HeaderValue;
use http::header::CONTENT_DISPOSITION;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};
use crate::names::COUNTRIES;
use crate::report::{Kind, Report, file_name};

#[template("downloads.html")]
struct DownloadsView;

/// How the server answers the downloads via Ajax.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reply {
    #[default]
    AtOnce,
    Slowly,
    Fails,
}

impl Reply {
    const ALL: [Reply; 3] = [Reply::AtOnce, Reply::Slowly, Reply::Fails];

    fn name(self) -> &'static str {
        match self {
            Reply::AtOnce => "at-once",
            Reply::Slowly => "slowly",
            Reply::Fails => "fails",
        }
    }
}

/// Where a download goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Blob,
    Frame,
    NewWindow,
    SameWindow,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Place::Blob => "blob",
            Place::Frame => "iframe",
            Place::NewWindow => "newwindow",
            Place::SameWindow => "samewindow",
        }
    }

    fn mode(self) -> DownloadMode {
        match self {
            Place::Blob => DownloadMode::Blob,
            Place::Frame => DownloadMode::Frame,
            Place::NewWindow => DownloadMode::NewWindow,
            Place::SameWindow => DownloadMode::SameWindow,
        }
    }

    fn icon(self) -> Icon {
        match self {
            Place::Blob => font_awesome::DOWNLOAD,
            Place::Frame => font_awesome::FILE_ARROW_DOWN,
            Place::NewWindow => font_awesome::ARROW_UP_RIGHT_FROM_SQUARE,
            Place::SameWindow => font_awesome::WINDOW_MAXIMIZE,
        }
    }

    /// The main button of a case downloads into the browser.
    fn button(self) -> ButtonOptions {
        drawn(
            self.icon(),
            if self == Place::Blob {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Secondary
            },
        )
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DownloadsDemo {
    pub frame: Frame,
    pub case: String,
    pub file: Kind,
    pub reply: Reply,
    pub title: String,
    pub format: Kind,
    pub rows: Option<u32>,
    /// The path of the buttons whose download runs.
    #[serde(default)]
    pub busy: Vec<String>,
}

impl Framed for DownloadsDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl DownloadsDemo {
    fn is_busy(&self, button: &str) -> bool {
        self.busy.iter().any(|busy| busy == button)
    }

    fn done(&mut self, button: &str, cx: &mut EventContext<'_>) {
        self.busy.retain(|busy| busy != button);
        cx.add(button);
    }

    fn report_file(&self) -> String {
        format!("{}.{}", file_name(&self.title), self.format.extension())
    }
}

/// The downloads' page.
pub struct DownloadsPage;

impl Page for DownloadsPage {
    type Params = ();
    type State = DownloadsDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<DownloadsDemo> {
        Ok(DownloadsDemo {
            frame: Frame::of(cx),
            title: text("file-title"),
            format: Kind::Pdf,
            rows: Some(25),
            ..DownloadsDemo::default()
        })
    }

    fn build(state: &DownloadsDemo) -> Box<dyn Component<DownloadsDemo>> {
        Box::new(DownloadsView {
            layout: demo(state.frame.notifications, Demo::shown_by("downloads.rs")),
            cases: Tabs::new("case", bails::lens!(DownloadsDemo => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(downloads_view::Cases {
                    ajax_case: Container::new(downloads_view::cases::AjaxCase {
                        file: Dropdown::new(bails::lens!(DownloadsDemo => file), |_: &DownloadsDemo| {
                            Kind::ALL.to_vec()
                        })
                        .renderer((
                            |kind: &Kind| kind.name().to_owned(),
                            |kind: &Kind| text(&format!("downloads-kind-{}", kind.name())),
                        ))
                        .required()
                        .on_update("change", |_: &mut DownloadsDemo, cx| cx.keep_page()),
                        answer: Dropdown::new(bails::lens!(DownloadsDemo => reply), |_: &DownloadsDemo| {
                            Reply::ALL.to_vec()
                        })
                        .renderer((
                            |reply: &Reply| reply.name().to_owned(),
                            |reply: &Reply| text(&format!("downloads-reply-{}", reply.name())),
                        ))
                        .required()
                        .on_update("change", |_: &mut DownloadsDemo, cx| {
                            cx.add("cases:ajax_case:locations")
                        }),
                        locations: Container::new(downloads_view::cases::ajax_case::Locations {
                            blob: located(Place::Blob),
                            iframe: located(Place::Frame),
                            newwindow: located(Place::NewWindow),
                            samewindow: located(Place::SameWindow)
                                .enabled_when(|state: &DownloadsDemo| state.reply != Reply::Fails),
                            blocked: Container::empty()
                                .visible_when(|state: &DownloadsDemo| state.reply == Reply::Fails),
                        })
                        .with_markup_id(),
                    })
                    .with_resource("file", |params: &Params, state: &mut DownloadsDemo, _cx| {
                        match state.reply {
                            Reply::AtOnce => {}
                            Reply::Slowly => thread::sleep(Duration::from_secs(3)),
                            Reply::Fails => {
                                thread::sleep(Duration::from_secs(1));
                                return Err(Error::new(
                                    ErrorKind::Internal,
                                    "The server of the demo fails on purpose",
                                ));
                            }
                        }
                        Ok(answer(
                            state.file,
                            &Report::all(),
                            "countries",
                            params.get("inline").is_some(),
                        ))
                    }),
                    links_case: Container::new(downloads_view::cases::LinksCase {
                        file_link: Link::new(|_: &mut DownloadsDemo, cx: &mut EventContext<'_>| {
                            if cx.download(Download::resource("cases:links_case", "text")).is_err() {
                                cx.keep_page();
                            }
                        })
                        .drawn_as_button(|_: &DownloadsDemo| drawn(font_awesome::FILE_LINES, ButtonVariant::Primary)),
                        resource_link: Href(|cx: &mut RenderContext<'_>| Ok(cx.resource_url("csv")))
                            .with_resource("csv", |_: &Params, _: &mut DownloadsDemo, _cx| {
                                Ok(answer(Kind::Csv, &Report::all(), "countries", false))
                            })
                            .drawn_as_button(|_: &DownloadsDemo| {
                                drawn(font_awesome::FILE_CSV, ButtonVariant::Secondary)
                            }),
                        mounted_link: Href(|cx: &mut RenderContext<'_>| {
                            cx.url_of_resource::<CountriesFile>(&FileParams::named(Kind::Json, false))
                        })
                        .drawn_as_button(|_: &DownloadsDemo| drawn(font_awesome::FILE_CODE, ButtonVariant::Secondary)),
                        // The full URL, with the scheme, the host and the port the browser came to (#475).
                        mounted_url: Shown(|cx: &mut RenderContext<'_>| {
                            let path = cx.url_of_resource::<CountriesFile>(&FileParams::named(Kind::Json, false))?;
                            Ok(cx.full_url(&path))
                        }),
                        open_link: Href(|cx: &mut RenderContext<'_>| {
                            cx.url_of_resource::<CountriesFile>(&FileParams::named(Kind::Pdf, true))
                        })
                        .drawn_as_button(|_: &DownloadsDemo| {
                            drawn(font_awesome::ARROW_UP_RIGHT_FROM_SQUARE, ButtonVariant::Secondary)
                        }),
                        static_link: Href(|_: &mut RenderContext<'_>| Ok(crate::style::DOWNLOADS_PNG.url().to_owned()))
                            .drawn_as_button(|_: &DownloadsDemo| {
                                drawn(font_awesome::FILE_IMAGE, ButtonVariant::Secondary)
                            }),
                    })
                    // Written to a temporary file when asked for, sent from it and deleted once sent (#470), as
                    // Wicket's `DownloadLink` does.
                    .with_resource("text", |_: &Params, _: &mut DownloadsDemo, _cx| {
                        temporary(Kind::Text, &Report::all(), "countries")
                    }),
                    form_case: Container::new(downloads_view::cases::FormCase {
                        report: Form::new(downloads_view::cases::form_case::Report {
                            title: TextField::new(bails::lens!(DownloadsDemo => title))
                                .max_length(60)
                                .required(),
                            format: Dropdown::new(bails::lens!(DownloadsDemo => format), |_: &DownloadsDemo| {
                                Kind::ALL.to_vec()
                            })
                            .renderer((
                                |kind: &Kind| kind.name().to_owned(),
                                |kind: &Kind| text(&format!("downloads-kind-{}", kind.name())),
                            ))
                            .required(),
                            rows: TextField::new(bails::lens!(DownloadsDemo => rows))
                                .required()
                                .validator(Range::between(1, u32::try_from(COUNTRIES.len()).unwrap_or(u32::MAX))),
                            download: reported("download", Place::Blob),
                            open: reported("open", Place::NewWindow),
                        })
                        .on_error(|_: &mut DownloadsDemo, cx| {
                            cx.add("cases:form_case:report");
                            cx.add("notifications");
                        }),
                    })
                    .with_resource("file", |params: &Params, state: &mut DownloadsDemo, _cx| {
                        let rows = state
                            .rows
                            .and_then(|rows| usize::try_from(rows).ok())
                            .unwrap_or(COUNTRIES.len());
                        let report = Report::new(state.title.trim().to_owned(), rows);
                        Ok(answer(
                            state.format,
                            &report,
                            &file_name(&state.title),
                            params.get("inline").is_some(),
                        ))
                    }),
                }),
        })
    }
}

/// A button of `icon` before the text of the template.
fn drawn(icon: Icon, variant: ButtonVariant) -> ButtonOptions {
    ButtonOptions::default().icon(icon).variant(variant)
}

/// Orders the download of the resource `file` of `component` into `place`, the button at `button` busy until it ends.
fn order(state: &mut DownloadsDemo, cx: &mut EventContext<'_>, component: &str, place: Place, button: &str) {
    let mut download = Download::resource(component, "file").mode(place.mode());
    if place == Place::NewWindow {
        download = download.param("inline", "1");
    }
    if cx.download(download).is_err() {
        cx.keep_page();
    } else {
        state.busy.push(button.to_owned());
        cx.add(button);
    }
}

/// The button that downloads the file chosen into `place`, and tells how it went.
fn located(place: Place) -> impl Component<DownloadsDemo> {
    let button: Arc<str> = format!("cases:ajax_case:locations:{}", place.name()).into();
    let (ordered, came, failed, shown) = (button.clone(), button.clone(), button.clone(), button);
    Link::new(move |state: &mut DownloadsDemo, cx: &mut EventContext<'_>| {
        order(state, cx, "cases:ajax_case", place, &ordered);
    })
    .drawn_as_button(move |state: &DownloadsDemo| place.button().busy(state.is_busy(&shown)))
    .with_markup_id()
    .on_downloaded(move |state: &mut DownloadsDemo, cx| {
        let file = format!("countries.{}", state.file.extension());
        state.done(&came, cx);
        told(cx, Level::Success, "downloaded", file, place);
    })
    .on_download_failed(move |state: &mut DownloadsDemo, cx, _| {
        let file = format!("countries.{}", state.file.extension());
        state.done(&failed, cx);
        told(cx, Level::Error, "failed", file, place);
    })
}

/// The button `id` that downloads the form's report into `place`, and tells how it went.
fn reported(id: &str, place: Place) -> impl Component<DownloadsDemo> {
    let button: Arc<str> = format!("cases:form_case:report:{id}").into();
    let (ordered, came, failed, shown) = (button.clone(), button.clone(), button.clone(), button);
    Button::new(move |state: &mut DownloadsDemo, cx: &mut EventContext<'_>| {
        cx.add("cases:form_case:report");
        order(state, cx, "cases:form_case", place, &ordered);
    })
    .drawn_as_button(move |state: &DownloadsDemo| place.button().busy(state.is_busy(&shown)))
    .with_markup_id()
    .on_downloaded(move |state: &mut DownloadsDemo, cx| {
        state.done(&came, cx);
        told(cx, Level::Success, "downloaded", state.report_file(), place);
    })
    .on_download_failed(move |state: &mut DownloadsDemo, cx, _| {
        state.done(&failed, cx);
        told(cx, Level::Error, "failed", state.report_file(), place);
    })
}

/// Tells in a notification how the download of `file` into `place` ended.
fn told(cx: &mut EventContext<'_>, level: Level, key: &str, file: String, place: Place) {
    let place = cx.text(&format!("location-{}", place.name())).unwrap_or_default();
    let body = cx
        .text_with(key, &Args::new().with("file", file).with("where", place))
        .unwrap_or_default();
    let title = cx.text(&format!("{key}-title")).unwrap_or_default();
    cx.notify_with(Notification::new(level, body).title(title));
}

/// The file of `report` as `kind`, named `name`, as an attachment or `inline`.
fn answer(kind: Kind, report: &Report, name: &str, inline: bool) -> Answer {
    let file = format!("{name}.{}", kind.extension());
    let answer = Answer::bytes(kind.content_type(), report.write(kind, name));
    match HeaderValue::from_str(&format!("inline; filename=\"{file}\"")) {
        Ok(value) if inline => answer.header(CONTENT_DISPOSITION, value),
        _ => answer.download(&file),
    }
}

/// The report of `kind` written to a temporary file, the answer that sends it and deletes it once sent (#470).
fn temporary(kind: Kind, report: &Report, name: &str) -> Result<Answer> {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    let number = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("showcase-{}-{number}.{}", std::process::id(), kind.extension()));
    std::fs::write(&path, report.write(kind, name))
        .map_err(|error| bails::Error::internal("cannot write the report's temporary file", error))?;
    Ok(Answer::temporary_file(kind.content_type(), path).download(&format!("{name}.{}", kind.extension())))
}

/// An `<a>` whose `href` the render gives.
struct Href<F>(F);

impl<S, F> Component<S> for Href<F>
where
    F: Fn(&mut RenderContext<'_>) -> Result<String> + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let href = (self.0)(cx)?;
        cx.set_attribute("href", &href);
        cx.render_element(markup, &(), state)
    }
}

/// An element showing a text the render gives.
struct Shown<F>(F);

impl<S, F> Component<S> for Shown<F>
where
    F: Fn(&mut RenderContext<'_>) -> Result<String> + Send + Sync,
{
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let shown = (self.0)(cx)?;
        cx.open_tag(markup);
        cx.out().text(&shown);
        cx.close_tag(markup);
        Ok(())
    }
}

/// The parameters of [`CountriesFile`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileParams {
    /// The file's name, `countries.<extension>`.
    pub file: String,
    /// Whether it is sent inline, to be shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

impl FileParams {
    fn named(kind: Kind, open: bool) -> Self {
        Self {
            file: format!("countries.{}", kind.extension()),
            open,
        }
    }
}

/// The countries' report the application mounts at `/files/{file}`.
pub struct CountriesFile;

impl Resource for CountriesFile {
    type Params = FileParams;

    async fn respond(params: FileParams, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let kind = Kind::of_file_name(&params.file)
            .filter(|kind| params.file == format!("countries.{}", kind.extension()))
            .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("no file {}", params.file)))?;
        Ok(answer(kind, &Report::all(), "countries", params.open))
    }
}
