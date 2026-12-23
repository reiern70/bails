//! The colors, the types of images and the formats of files of an application's own in a rich text editor (#1225).

use std::io::{self, Read};

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::rich_text::{
    RichTextAttachmentFormat, RichTextAttachmentStore, RichTextBackground, RichTextColor, RichTextEditor,
    RichTextEditorOptions, RichTextFeature, RichTextFileFormat, RichTextFiles, RichTextFilesExt,
    RichTextImageDimensions, RichTextImageFormat, RichTextImageStore, RichTextImageType, RichTextOwnColor,
    RichTextServedFile, RichTextState, RichTextUploadOptions,
};
use bails::text::Texts;
use bails::{App, Component, Mode, Page, PageContext, Result, UploadedFile, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const NAVY: RichTextColor = RichTextColor::Own(RichTextOwnColor::new("brand-navy", "navy"));
const SAND: RichTextBackground = RichTextBackground::Own(RichTextOwnColor::new("brand-sand", "sand"));

struct Bmp;

impl RichTextImageFormat for Bmp {
    fn mime(&self) -> &'static str {
        "image/bmp"
    }

    fn extension(&self) -> &'static str {
        "bmp"
    }

    fn name(&self) -> &'static str {
        "BMP"
    }

    fn matches(&self, head: &[u8]) -> bool {
        head.starts_with(b"BM")
    }

    fn dimensions(&self, head: &[u8]) -> Option<RichTextImageDimensions> {
        let side = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
        Some(RichTextImageDimensions::new(side(18)?, side(22)?))
    }
}

/// A format of its own by the start of its bytes, or by the whole file.
struct Plan;

impl RichTextFileFormat for Plan {
    fn mime(&self) -> &'static str {
        "application/vnd.acme.plan"
    }

    fn extension(&self) -> &'static str {
        "plan"
    }

    fn name(&self) -> &'static str {
        "Plan"
    }

    fn matches(&self, head: &[u8], file: &UploadedFile) -> io::Result<bool> {
        if !head.starts_with(b"%PDF-") {
            return Ok(false);
        }
        let mut whole = Vec::new();
        file.reader()?.read_to_end(&mut whole)?;
        Ok(whole.ends_with(b"%acme"))
    }
}

/// A text of its own, without a signature.
struct Log;

impl RichTextFileFormat for Log {
    fn mime(&self) -> &'static str {
        "text/x-log"
    }

    fn extension(&self) -> &'static str {
        "log"
    }

    fn name(&self) -> &'static str {
        "LOG"
    }

    fn matches(&self, head: &[u8], _file: &UploadedFile) -> io::Result<bool> {
        Ok(std::str::from_utf8(head).is_ok())
    }

    fn has_signature(&self) -> bool {
        false
    }

    fn is_inline(&self) -> bool {
        true
    }
}

struct Images;

impl RichTextImageStore for Images {
    fn store(&self, _image: &UploadedFile, kind: RichTextImageType) -> io::Result<String> {
        Ok(format!("/files/a.{}", kind.extension()))
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        Ok((name == "a.bmp").then(|| RichTextServedFile::image(b"BM".to_vec(), RichTextImageType::own(&Bmp))))
    }
}

struct Attachments;

impl RichTextAttachmentStore for Attachments {
    fn store(&self, _file: &UploadedFile, format: RichTextAttachmentFormat) -> io::Result<String> {
        Ok(format!("/files/b.{}", format.extension()))
    }

    fn open(&self, name: &str) -> io::Result<Option<RichTextServedFile>> {
        let format = match name {
            "b.plan" => RichTextAttachmentFormat::own(&Plan),
            "b.log" => RichTextAttachmentFormat::own(&Log),
            _ => return Ok(None),
        };
        Ok(Some(RichTextServedFile::attachment(b"b".to_vec(), format, "b.plan")))
    }
}

fn files() -> RichTextFiles {
    RichTextFiles::new("/files").images(Images).attachments(Attachments)
}

fn options() -> RichTextEditorOptions {
    let mut options = RichTextEditorOptions {
        colors: vec![NAVY, RichTextColor::Red],
        backgrounds: vec![SAND],
        uploads: RichTextUploadOptions {
            image_types: vec![RichTextImageType::Png, RichTextImageType::own(&Bmp)],
            image_max_dimensions: Some(RichTextImageDimensions::new(800, 600)),
            attachment_formats: vec![
                RichTextAttachmentFormat::Pdf,
                RichTextAttachmentFormat::Txt,
                RichTextAttachmentFormat::own(&Plan),
                RichTextAttachmentFormat::own(&Log),
            ],
            ..RichTextUploadOptions::default()
        },
        ..RichTextEditorOptions::default()
    };
    options.features.extend([RichTextFeature::Attachment]);
    options
}

#[template("templates/rich_text_own.html")]
struct OwnView;

#[derive(Default, Serialize, Deserialize)]
struct Written {
    text: String,
    state: RichTextState,
}

struct OwnPage;

impl Page for OwnPage {
    type Params = ();
    type State = Written;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Written> {
        Ok(Written::default())
    }

    fn build(_state: &Written) -> Box<dyn Component<Written>> {
        Box::new(OwnView {
            text: RichTextEditor::new(lens!(Written => text), lens!(Written => state))
                .options(options())
                .files(files()),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder()
        .add("en", "navy = Our navy\nsand = Our sand")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<OwnPage>("/own")
        .rich_text_files(files())
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<OwnPage>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn upload(tester: &mut Tester, resource: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let fetched = tester
        .post_component_resource("text", resource)
        .attach("file", name, "application/octet-stream", bytes)
        .send()
        .await;
    let json = serde_json::from_slice(fetched.bytes()).unwrap_or(Value::Null);
    (fetched.status(), json)
}

fn bmp(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    bytes.extend([0; 16]);
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes
}

#[tokio::test]
async fn the_menus_offer_the_colors_of_the_application_s_own_and_the_module_hears_of_them() {
    let tester = page().await;
    let html = tester.html();
    for part in [
        r#"data-color="brand-navy" title="Our navy" aria-label="Our navy"><span class="antilia-rich-text-swatch antilia-rich-text-swatch-text brand-navy""#,
        r#"data-color="antilia-color-red" title="Red""#,
        r#"data-color="brand-sand" title="Our sand" aria-label="Our sand"><span class="antilia-rich-text-swatch brand-sand""#,
        r#"&quot;colors&quot;:[&quot;brand-navy&quot;,&quot;antilia-color-red&quot;],&quot;backgrounds&quot;:[&quot;brand-sand&quot;]"#,
        r#"&quot;types&quot;:[&quot;image/png&quot;,&quot;image/bmp&quot;],&quot;own&quot;:[&quot;bmp&quot;],&quot;names&quot;:&quot;PNG, BMP&quot;"#,
        r#"accept="image/png,image/bmp,.bmp""#,
        r#"accept=".pdf,.txt,.plan,.log""#,
    ] {
        assert!(html.contains(part), "no {part} in {html}");
    }
}

#[test]
fn the_cleaning_keeps_the_classes_of_the_palettes_alone() {
    let cleaned = options().policy().clean(
        r#"<p><span class="brand-navy">a</span><span class="brand-sand">b</span><mark class="brand-sand">c</mark><span class="brand-navy evil">d</span><span class="antilia-color-blue">e</span></p>"#,
    );
    assert_eq!(
        cleaned.html.as_str(),
        r#"<p><span class="brand-navy">a</span><span>b</span><mark class="brand-sand">c</mark><span>d</span><span>e</span></p>"#
    );
}

#[tokio::test]
async fn an_image_of_a_type_of_its_own_is_told_by_its_bytes_and_measured() {
    let mut tester = page().await;
    let (status, json) = upload(&mut tester, "image", "sea.png", &bmp(640, 480)).await;
    assert_eq!((status, json["url"].as_str()), (StatusCode::OK, Some("/files/a.bmp")));
    for bytes in [bmp(801, 10), bmp(0, 10), b"BM".to_vec()] {
        let (status, _) = upload(&mut tester, "image", "sea.bmp", &bytes).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }
    let (status, _) = upload(&mut tester, "image", "sea.bmp", b"<svg onload=alert(1)>").await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let file = tester.fetch_url("/files/a.bmp").await;
    assert_eq!(file.header("content-type"), Some("image/bmp"));
    assert_eq!(file.header("content-security-policy"), Some("sandbox"));
}

#[tokio::test]
async fn a_file_is_of_the_format_its_bytes_say_and_a_text_of_that_its_extension_says() {
    let mut tester = page().await;
    for (name, bytes, kind) in [
        ("a.pdf", &b"%PDF-1.4\n%acme"[..], "plan"),
        ("a.plan", b"%PDF-1.4\n", "pdf"),
        ("a.LOG", b"started", "log"),
        ("a.txt", b"started", "txt"),
        ("a.csv", b"a,b", "log"),
    ] {
        let (status, json) = upload(&mut tester, "attachment", name, bytes).await;
        assert_eq!((status, json["kind"].as_str()), (StatusCode::OK, Some(kind)), "{name}");
    }
    let (status, json) = upload(&mut tester, "attachment", "a.log", b"PK\x03\x04\xff\xfe\0\0").await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(json["error"].as_str().unwrap().contains("PDF, TXT, Plan, LOG"));

    let plan = tester.fetch_url("/files/b.plan").await;
    assert_eq!(plan.header("content-type"), Some("application/vnd.acme.plan"));
    assert!(plan.header("content-disposition").unwrap().starts_with("attachment"));
    let log = tester.fetch_url("/files/b.log").await;
    assert_eq!(log.header("content-type"), Some("text/plain; charset=utf-8"));
    assert_eq!(log.header("content-disposition"), None);
}

#[test]
fn the_built_in_kinds_are_written_and_those_of_its_own_are_not() {
    assert_eq!(serde_json::to_string(&RichTextColor::Red).unwrap(), r#""red""#);
    assert!(serde_json::to_string(&NAVY).is_err());
    assert_eq!(serde_json::to_string(&RichTextImageType::Png).unwrap(), r#""Png""#);
    assert!(serde_json::to_string(&RichTextImageType::own(&Bmp)).is_err());
    assert_eq!(RichTextImageType::own(&Bmp), RichTextImageType::own(&Bmp));
}

struct Wrong(&'static str, &'static str);

impl RichTextImageFormat for Wrong {
    fn mime(&self) -> &'static str {
        self.0
    }

    fn extension(&self) -> &'static str {
        self.1
    }

    fn name(&self) -> &'static str {
        "Wrong"
    }

    fn matches(&self, _head: &[u8]) -> bool {
        true
    }
}

#[test]
#[should_panic(expected = "the media type of a type of images")]
fn a_type_of_images_that_is_no_image_is_refused() {
    RichTextImageType::own(&Wrong("text/html", "html"));
}

#[test]
#[should_panic(expected = "the extension of a format")]
fn an_extension_that_is_no_plain_one_is_refused() {
    RichTextImageType::own(&Wrong("image/bmp", "b mp"));
}
