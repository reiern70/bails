//! LanguageTool as the rich text editor's proofreader (#570): the form posted, the answer read back into the issues of
//! several texts by their offsets, the kinds of its rules, a failed answer, and, with the feature `languagetool`, the
//! crate's own client of plain HTTP.

use std::io;
use std::sync::Mutex;
use std::time::Duration;

use antilia_widgets::rich_text::{
    LanguageTool, LanguageToolClient, LanguageToolProofreader, RichTextIssue, RichTextIssueKind, RichTextProofreader,
};
use bails::BoxFuture;

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

#[test]
fn the_form_joins_the_texts_by_blank_lines_after_the_parameters() {
    let tool = LanguageTool::new("http://localhost:8081/v2/check")
        .parameter("motherTongue", "de-DE")
        .parameter("level", "default")
        .parameter("level", "picky")
        .timeout(Duration::from_secs(3));
    assert_eq!(tool.url(), "http://localhost:8081/v2/check");
    assert_eq!(tool.wait(), Duration::from_secs(3));
    let form = tool.form(&texts(&["A b&c=d+e", "ß 😀/?"]), Some("de-DE"));
    assert_eq!(
        form.body(),
        "motherTongue=de-DE&level=picky&text=A+b%26c%3Dd%2Be%0A%0A%C3%9F+%F0%9F%98%80%2F%3F&language=de-DE"
    );
    let auto = LanguageTool::new("http://lt/v2/check").form(&texts(&["x"]), None);
    assert_eq!(auto.body(), "text=x&language=auto");
    assert_eq!(
        LanguageTool::new("http://lt/v2/check")
            .form(&texts(&["x"]), Some(""))
            .body(),
        "text=x&language=auto"
    );
}

#[test]
#[should_panic(expected = "sets text itself")]
fn the_form_sets_the_text_itself() {
    let _ = LanguageTool::new("http://lt/v2/check").parameter("text", "x");
}

/// An answer of LanguageTool's of `matches`.
fn answer(matches: &str) -> Vec<u8> {
    format!(r#"{{"software": {{"name": "LanguageTool"}}, "matches": [{matches}]}}"#).into_bytes()
}

/// An issue as the test compares it: its rule, its range and its kind.
type Found<'a> = (Option<&'a str>, std::ops::Range<usize>, RichTextIssueKind);

#[test]
fn the_answer_is_read_back_into_the_issues_of_each_text_by_their_offsets() {
    // In UTF-16 units: "Its a tset." 0..11, then "\n\n", "😀 Ünder hear." 13..27, "\n\n", "Ok" 29..31.
    let form = LanguageTool::new("http://lt/v2/check").form(&texts(&["Its a tset.", "😀 Ünder hear.", "Ok"]), None);
    let issues = form
        .read(
            200,
            &answer(
                r#"
        {"offset": 0, "length": 3, "message": "Did you mean it's?", "replacements": [{"value": "It's"}, {"value": "Its'"}, {}],
         "rule": {"id": "IT_S", "issueType": "grammar"}},
        {"offset": 6, "length": 4, "replacements": [{"value": "test"}], "rule": {"id": "SPELL", "issueType": "misspelling"}},
        {"offset": 22, "length": 4, "rule": {"id": "HEAR", "issueType": "typographical"}},
        {"offset": 16, "length": 5, "rule": {"id": "UNDER", "issueType": "uncategorized"}},
        {"offset": 29, "length": 2, "message": "Fine.", "rule": {"id": "OK", "issueType": "register"}},
        {"offset": 9, "length": 6, "rule": {"id": "ACROSS"}},
        {"offset": 30, "length": 5, "rule": {"id": "PAST"}},
        {"offset": 14, "length": 2, "rule": {"id": "IN_A_CHARACTER"}},
        {"offset": 3, "length": 0, "rule": {"id": "EMPTY"}},
        {"length": 1},
        {"offset": -1, "length": 1}
    "#,
            ),
        )
        .expect("the answer reads");
    let rules: Vec<Vec<Found<'_>>> = issues
        .iter()
        .map(|each| {
            each.iter()
                .map(|issue| (issue.rule.as_deref(), issue.range.clone(), issue.kind))
                .collect()
        })
        .collect();
    assert_eq!(
        rules,
        [
            vec![
                (Some("IT_S"), 0..3, RichTextIssueKind::Grammar),
                (Some("SPELL"), 6..10, RichTextIssueKind::Spelling),
            ],
            vec![
                (Some("HEAR"), 12..16, RichTextIssueKind::Style),
                (Some("UNDER"), 5..11, RichTextIssueKind::Grammar),
            ],
            vec![(Some("OK"), 0..2, RichTextIssueKind::Style)],
        ]
    );
    let first: &RichTextIssue = &issues[0][0];
    assert_eq!(first.message.as_deref(), Some("Did you mean it's?"));
    assert_eq!(first.replacements, ["It's", "Its'"]);
    assert_eq!(&"😀 Ünder hear."[issues[1][0].range.clone()], "hear");
    assert_eq!(&"😀 Ünder hear."[issues[1][1].range.clone()], "Ünder");
    assert_eq!(issues[1][0].message, None);
    assert!(issues[1][0].replacements.is_empty());
}

#[test]
fn a_failed_answer_is_an_error_and_one_without_matches_finds_nothing() {
    let form = LanguageTool::new("http://lt/v2/check").form(&texts(&["a", "b"]), Some("en"));
    assert!(form.read(500, &answer("")).is_err());
    assert!(form.read(429, b"Too many requests").is_err());
    assert!(form.read(200, b"<html>busy</html>").is_err());
    assert_eq!(form.read(200, b"{}").expect("no matches"), [vec![], vec![]]);
}

/// A client answering as told, keeping what it was asked.
struct Told {
    answer: io::Result<(u16, Vec<u8>)>,
    asked: Mutex<Vec<(String, String, Duration)>>,
}

impl LanguageToolClient for Told {
    fn post<'a>(&'a self, url: &'a str, body: &'a str, timeout: Duration) -> BoxFuture<'a, io::Result<(u16, Vec<u8>)>> {
        self.asked
            .lock()
            .expect("the requests")
            .push((url.to_owned(), body.to_owned(), timeout));
        let answer = match &self.answer {
            Ok(answer) => Ok(answer.clone()),
            Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
        };
        Box::pin(std::future::ready(answer))
    }
}

#[tokio::test]
async fn the_proofreader_posts_the_form_through_its_client() {
    let tool = LanguageTool::new("https://lt.example/v2/check").timeout(Duration::from_secs(2));
    let client = Told {
        answer: Ok((
            200,
            answer(r#"{"offset": 3, "length": 1, "rule": {"id": "B", "issueType": "misspelling"}}"#),
        )),
        asked: Mutex::new(Vec::new()),
    };
    let proofreader = LanguageToolProofreader::new(tool.clone(), client);
    let found = proofreader
        .check(&texts(&["a", "b"]), Some("en-GB"))
        .await
        .expect("checked");
    assert_eq!(found[0], []);
    assert_eq!(found[1][0].range, 0..1);
    assert!(proofreader.check(&[], None).await.expect("nothing").is_empty());

    let failing = LanguageToolProofreader::new(
        tool,
        Told {
            answer: Err(io::Error::new(io::ErrorKind::TimedOut, "late")),
            asked: Mutex::new(Vec::new()),
        },
    );
    assert!(failing.check(&texts(&["a"]), None).await.is_err());
}

#[cfg(feature = "languagetool")]
mod over_http {
    use antilia_widgets::rich_text::LanguageToolHttp;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// A server answering one request with `status` and `body`: its address, and the request it read.
    async fn server(status: &'static str, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("its address");
        let served = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("a request");
            let mut read = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = stream.read(&mut buffer).await.expect("the request reads");
                read.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&read).into_owned();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(str::to_owned)
                        })
                        .and_then(|length| length.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if rest.len() >= length || n == 0 {
                        break;
                    }
                }
            }
            let answer = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(answer.as_bytes()).await.expect("the answer writes");
            String::from_utf8_lossy(&read).into_owned()
        });
        (format!("http://{address}/v2/check"), served)
    }

    #[tokio::test]
    async fn the_client_posts_the_form_over_plain_http() {
        let (url, served) = server(
            "200 OK",
            r#"{"matches": [{"offset": 0, "length": 3, "rule": {"id": "IT_S", "issueType": "grammar"}}]}"#,
        )
        .await;
        let proofreader =
            LanguageToolProofreader::new(LanguageTool::new(&url).parameter("level", "picky"), LanguageToolHttp);
        let found = proofreader
            .check(&texts(&["Its ok"]), Some("en-GB"))
            .await
            .expect("checked");
        assert_eq!(found[0][0].range, 0..3);
        let request = served.await.expect("served");
        let lower = request.to_ascii_lowercase();
        assert!(request.starts_with("POST /v2/check HTTP/1.1\r\n"), "{request}");
        assert!(
            lower.contains("content-type: application/x-www-form-urlencoded; charset=utf-8")
                && lower.contains("accept: application/json")
                && lower.contains("host: 127.0.0.1:"),
            "{request}"
        );
        assert!(
            request.ends_with("\r\n\r\nlevel=picky&text=Its+ok&language=en-GB"),
            "{request}"
        );
    }

    #[tokio::test]
    async fn a_failed_answer_an_address_of_https_and_no_answer_in_time_are_errors() {
        let (url, served) = server("503 Service Unavailable", "busy").await;
        let proofreader = LanguageToolProofreader::new(LanguageTool::new(&url), LanguageToolHttp);
        assert!(proofreader.check(&texts(&["a"]), None).await.is_err());
        served.await.expect("served");
        let https = LanguageToolProofreader::new(
            LanguageTool::new("https://api.languagetool.org/v2/check"),
            LanguageToolHttp,
        );
        assert!(https.check(&texts(&["a"]), None).await.is_err());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let silent = format!("http://{}/v2/check", listener.local_addr().expect("its address"));
        let late = LanguageToolProofreader::new(
            LanguageTool::new(silent).timeout(Duration::from_millis(200)),
            LanguageToolHttp,
        );
        assert!(late.check(&texts(&["a"]), None).await.is_err());
        drop(listener);
    }
}
