//! LanguageTool as a proofreader of the rich text editor (#570): the form of its `POST /v2/check`, the texts joined by
//! blank lines, and its answer read back into the issues of each text; posted by a client of the application's, or,
//! with the feature `languagetool`, by the crate's own over plain HTTP to a server of the application's.

use std::fmt::Write as _;
use std::io;
use std::time::Duration;

use bails::{BoxFuture, Error, ErrorKind, Result};
use serde::Deserialize;

use super::{RichTextIssue, RichTextIssueKind, RichTextProofreader};

/// The address of LanguageTool's public server, which takes a few requests a minute from anyone.
pub const LANGUAGETOOL_PUBLIC_API: &str = "https://api.languagetool.org/v2/check";

/// The types of LanguageTool's rules whose issues are of style; `misspelling` is spelling, any other grammar.
const STYLE: [&str; 7] = [
    "style",
    "register",
    "locale-violation",
    "terminology",
    "typographical",
    "whitespace",
    "inconsistency",
];

/// What joins the texts into the one LanguageTool checks, so that no issue runs from one to the next.
const JOINT: &str = "\n\n";

/// The parameters the form sets itself.
const OWN_PARAMETERS: [&str; 3] = ["text", "language", "data"];

/// LanguageTool's `POST /v2/check` at an address: its server, the public one or one of the application's, with the
/// parameters of the application's, such as `motherTongue`, `level`, `username` and `apiKey`, and a timeout.
///
/// ```
/// use antilia_widgets::rich_text::LanguageTool;
///
/// let tool = LanguageTool::new("http://localhost:8081/v2/check").parameter("level", "picky");
/// let form = tool.form(&["Its a test.".to_owned(), "Ünder hear.".to_owned()], Some("en-GB"));
/// assert_eq!(form.body(), "level=picky&text=Its+a+test.%0A%0A%C3%9Cnder+hear.&language=en-GB");
/// let answer = br#"{"matches": [
///     {"offset": 0, "length": 3, "message": "Did you mean it's?", "replacements": [{"value": "It's"}],
///      "rule": {"id": "IT_S", "issueType": "grammar"}},
///     {"offset": 19, "length": 4, "rule": {"id": "HEAR", "issueType": "misspelling"}}]}"#;
/// let issues = form.read(200, answer).expect("the answer reads");
/// assert_eq!(issues[0][0].range, 0..3);
/// assert_eq!(issues[1][0].range, 7..11);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTool {
    url: String,
    parameters: Vec<(String, String)>,
    timeout: Duration,
}

impl LanguageTool {
    /// LanguageTool at `url`, the address of its `/v2/check`; a timeout of 10 seconds.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            parameters: Vec::new(),
            timeout: Duration::from_secs(10),
        }
    }

    /// The same, sending the parameter `name` with `value`, in place of one of that name.
    ///
    /// # Panics
    ///
    /// For `text`, `language` and `data`, which the form sets itself.
    pub fn parameter(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name = name.into();
        assert!(
            !OWN_PARAMETERS.contains(&name.as_str()),
            "the form of LanguageTool sets {name} itself"
        );
        self.parameters.retain(|(each, _)| *each != name);
        self.parameters.push((name, value.into()));
        self
    }

    /// The same, waiting `timeout` at most for LanguageTool to answer.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The address of its `/v2/check`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// How long it waits for LanguageTool to answer.
    pub fn wait(&self) -> Duration {
        self.timeout
    }

    /// The form checking `texts`, joined by blank lines, in `language`, a tag of BCP 47, or `auto` for none.
    pub fn form(&self, texts: &[String], language: Option<&str>) -> LanguageToolForm {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(texts.len());
        let mut at = 0;
        for (index, each) in texts.iter().enumerate() {
            if index > 0 {
                text.push_str(JOINT);
                at += JOINT.len();
            }
            starts.push(at);
            text.push_str(each);
            at += each.encode_utf16().count();
        }
        let language = language.filter(|language| !language.is_empty()).unwrap_or("auto");
        let mut body = String::new();
        let fields = self
            .parameters
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .chain([("text", text.as_str()), ("language", language)]);
        for (index, (name, value)) in fields.enumerate() {
            if index > 0 {
                body.push('&');
            }
            encode(name, &mut body);
            body.push('=');
            encode(value, &mut body);
        }
        LanguageToolForm {
            body,
            texts: texts.to_vec(),
            starts,
        }
    }
}

/// The form of a check: the body posted, `application/x-www-form-urlencoded`, and how to read the answer back into
/// the issues of each text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageToolForm {
    body: String,
    texts: Vec<String>,
    starts: Vec<usize>,
}

/// LanguageTool's answer, what the form reads of it.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    matches: Vec<serde_json::Value>,
}

impl LanguageToolForm {
    /// The body posted.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The issues of each text in LanguageTool's answer, of `status` and `body`: those within a text, their offsets,
    /// in UTF-16 units, made those of its bytes; an error for an answer that is not 200 or not its JSON.
    pub fn read(&self, status: u16, body: &[u8]) -> Result<Vec<Vec<RichTextIssue>>> {
        if status != 200 {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("LanguageTool answered {status}"),
            ));
        }
        let answer: Answer = serde_json::from_slice(body)
            .map_err(|error| Error::internal("LanguageTool answered no JSON of its own", error))?;
        let mut found: Vec<Vec<RichTextIssue>> = vec![Vec::new(); self.texts.len()];
        for found_match in &answer.matches {
            if let Some((index, issue)) = self.issue(found_match) {
                found[index].push(issue);
            }
        }
        Ok(found)
    }

    /// A match of the answer as the issue of a text, and the text's index; none for one across texts or off them.
    fn issue(&self, found: &serde_json::Value) -> Option<(usize, RichTextIssue)> {
        let offset = usize::try_from(found.get("offset")?.as_u64()?).ok()?;
        let length = usize::try_from(found.get("length")?.as_u64()?).ok()?;
        let index = self.starts.iter().rposition(|start| *start <= offset)?;
        let text = &self.texts[index];
        let from = offset - self.starts[index];
        let range = byte_of(text, from)?..byte_of(text, from.checked_add(length)?)?;
        if range.is_empty() {
            return None;
        }
        let rule = found.get("rule");
        let text_of = |value: Option<&serde_json::Value>| value.and_then(serde_json::Value::as_str).map(str::to_owned);
        let kind = match rule
            .and_then(|rule| rule.get("issueType"))
            .and_then(serde_json::Value::as_str)
        {
            Some("misspelling") => RichTextIssueKind::Spelling,
            Some(kind) if STYLE.contains(&kind) => RichTextIssueKind::Style,
            _ => RichTextIssueKind::Grammar,
        };
        let replacements = found
            .get("replacements")
            .and_then(serde_json::Value::as_array)
            .map(|values| values.iter().filter_map(|value| text_of(value.get("value"))).collect())
            .unwrap_or_default();
        Some((
            index,
            RichTextIssue {
                range,
                kind,
                message: text_of(found.get("message")),
                replacements,
                rule: text_of(rule.and_then(|rule| rule.get("id"))),
            },
        ))
    }
}

/// The byte of `text` at its UTF-16 unit `unit`; none past its end or inside a character.
fn byte_of(text: &str, unit: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, char) in text.char_indices() {
        if units == unit {
            return Some(byte);
        }
        if units > unit {
            return None;
        }
        units += char.len_utf16();
    }
    (units == unit).then_some(text.len())
}

/// `value` encoded as a form encodes it: a space `+`, the letters, digits and `*-._` as they are, the rest by bytes.
fn encode(value: &str, out: &mut String) {
    for byte in value.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
}

/// What posts the form of LanguageTool: the application's own client, of HTTPS for its public server, or, with the
/// feature `languagetool`, [`LanguageToolHttp`].
pub trait LanguageToolClient: Send + Sync + 'static {
    /// Posts `body`, `application/x-www-form-urlencoded; charset=UTF-8`, to `url`, accepting JSON, waiting `timeout`
    /// at most: the status and the body of the answer.
    fn post<'a>(&'a self, url: &'a str, body: &'a str, timeout: Duration) -> BoxFuture<'a, io::Result<(u16, Vec<u8>)>>;
}

/// The proofreader of the rich text editor that asks [LanguageTool](LanguageTool) through a client.
///
/// ```no_run
/// # #[cfg(feature = "languagetool")]
/// # {
/// use antilia_widgets::rich_text::{LanguageTool, LanguageToolHttp, LanguageToolProofreader};
///
/// let proofreader = LanguageToolProofreader::new(LanguageTool::new("http://localhost:8081/v2/check"), LanguageToolHttp);
/// # let _ = proofreader;
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct LanguageToolProofreader<C> {
    tool: LanguageTool,
    client: C,
}

impl<C: LanguageToolClient> LanguageToolProofreader<C> {
    /// The proofreader asking `tool` through `client`.
    pub fn new(tool: LanguageTool, client: C) -> Self {
        Self { tool, client }
    }
}

impl<C: LanguageToolClient> RichTextProofreader for LanguageToolProofreader<C> {
    fn check<'a>(
        &'a self,
        texts: &'a [String],
        language: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Vec<Vec<RichTextIssue>>>> {
        Box::pin(async move {
            if texts.is_empty() {
                return Ok(Vec::new());
            }
            let form = self.tool.form(texts, language);
            let (status, body) = self
                .client
                .post(self.tool.url(), form.body(), self.tool.wait())
                .await
                .map_err(|error| Error::internal("LanguageTool could not be asked", error))?;
            form.read(status, &body)
        })
    }
}

#[cfg(feature = "languagetool")]
pub use client::LanguageToolHttp;

#[cfg(feature = "languagetool")]
mod client {
    use std::io;
    use std::time::Duration;

    use bails::BoxFuture;
    use bytes::Bytes;
    use http_body_util::{BodyExt, Full, Limited};
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpStream;

    use super::LanguageToolClient;

    /// The most bytes of an answer of LanguageTool's read.
    const MOST_ANSWER: usize = 4 * 1024 * 1024;

    /// A client of plain HTTP/1.1, for a server of LanguageTool's of the application's own, `http://host:port/v2/check`
    /// on its network; a server of HTTPS, such as the public one, takes a client of the application's.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct LanguageToolHttp;

    impl LanguageToolClient for LanguageToolHttp {
        fn post<'a>(
            &'a self,
            url: &'a str,
            body: &'a str,
            timeout: Duration,
        ) -> BoxFuture<'a, io::Result<(u16, Vec<u8>)>> {
            Box::pin(async move {
                tokio::time::timeout(timeout, post(url, body.to_owned()))
                    .await
                    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "LanguageTool did not answer in time"))?
            })
        }
    }

    async fn post(url: &str, body: String) -> io::Result<(u16, Vec<u8>)> {
        let uri: http::Uri = url.parse().map_err(io::Error::other)?;
        if uri.scheme_str() != Some("http") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "LanguageToolHttp speaks plain HTTP alone",
            ));
        }
        let host = uri
            .host()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "an address of LanguageTool has a host"))?;
        let port = uri.port_u16().unwrap_or(80);
        let stream = TcpStream::connect((host, port)).await?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(io::Error::other)?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!("the connection to LanguageTool ended: {error}");
            }
        });
        let authority = uri.authority().map_or(host, http::uri::Authority::as_str).to_owned();
        let request = http::Request::post(uri.path_and_query().map_or("/", http::uri::PathAndQuery::as_str))
            .header(http::header::HOST, authority)
            .header(
                http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded; charset=UTF-8",
            )
            .header(http::header::ACCEPT, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(io::Error::other)?;
        let answer = sender.send_request(request).await.map_err(io::Error::other)?;
        let status = answer.status().as_u16();
        let bytes = Limited::new(answer.into_body(), MOST_ANSWER)
            .collect()
            .await
            .map_err(io::Error::other)?
            .to_bytes();
        Ok((status, bytes.to_vec()))
    }
}
