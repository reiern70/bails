//! HTML a user wrote, parsed as a browser parses it, in time and memory that grow with its length and no faster
//! (#1662).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{EndTag, StartTag, Tag, TagToken, Token, TokenSink, TokenSinkResult};
use html5ever::tokenizer::{ParseError, Tokenizer, TokenizerOpts};
use html5ever::tree_builder::{Tracer, TreeBuilder, TreeBuilderOpts, create_element};
use html5ever::{LocalName, QualName, TokenizerResult, local_name, ns};
use scraper::node::Node;
use scraper::{Html, HtmlTreeSink};

use super::CleaningReport;
use super::clean::VOID;

/// How many elements the parser holds, open or to be opened again in the next paragraph, before it opens no other. For
/// each tag the parser may look through them all. A cleaning keeps far fewer inside one another.
const MOST_OPEN: usize = 512;

/// What each element counts for besides its attributes, in [`Bounded::spent`].
const ELEMENT_WEIGHT: usize = 8;

/// How much the elements of any HTML may weigh, besides four times its length.
const FREE_WEIGHT: usize = 256 * 1024;

/// How many bytes the tokenizer takes at once.
const PIECE: usize = 4096;

/// How many blanks, slashes and quotes one tag holds at most, which set its attributes apart: the tokenizer looks for
/// each attribute among those before it.
const MOST_SEPARATORS: usize = 16 * 1024;

/// How many `<html>` tags the builder takes: each adds its attributes to those of the first, which ammonia's looks
/// through each time.
const MOST_ROOTS: usize = 8;

/// Elements whose content is text, so that none opens inside them.
const RAW: &[&str] = &[
    "iframe", "noembed", "noframes", "script", "style", "textarea", "title", "xmp",
];

/// A fragment parsed.
pub(super) struct Parsed {
    /// Its tree.
    pub(super) html: Html,
    /// The elements left out as past what the parser takes, their text kept.
    pub(super) report: CleaningReport,
    /// Whether anything was left out, which ammonia, parsing on its own, is to know.
    #[cfg_attr(not(any(feature = "ammonia", test)), allow(dead_code))]
    pub(super) cut: bool,
}

/// Parses `html`, a fragment of a body, as [`Html::parse_fragment`] does, whose time and memory grow with the square
/// of its length when its elements nest without end, or when each paragraph opens again the elements of formatting not
/// closed before it. What is past [`MOST_OPEN`] elements open, or past the weight HTML of its length may have, is
/// left out but its text.
pub(super) fn parse(html: &str) -> Parsed {
    let sink = HtmlTreeSink::new(Html::new_fragment());
    let body = create_element(&sink, QualName::new(None, ns!(html), local_name!("body")), Vec::new());
    let builder = TreeBuilder::new_for_fragment(sink, body, None, TreeBuilderOpts::default());
    let options = TokenizerOpts {
        initial_state: Some(builder.tokenizer_state_for_context_elem(false)),
        ..TokenizerOpts::default()
    };
    let bounded = Bounded {
        builder,
        most_weight: html.len().saturating_mul(4).saturating_add(FREE_WEIGHT),
        weight: Cell::new(0),
        weighed: Cell::new(0),
        unchecked: Cell::new(0),
        left_out: RefCell::default(),
        report: RefCell::default(),
        tokens: Cell::new(0),
        roots: Cell::new(0),
    };
    let tokenizer = Tokenizer::new(bounded, options);
    let input = BufferQueue::default();
    let feed = |piece: &str| {
        input.push_back(StrTendril::from_slice(piece));
        while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
    };
    let mut cut = false;
    let mut rest = html;
    let mut separators = 0;
    while !rest.is_empty() {
        let mut end = rest.len().min(PIECE);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (piece, after) = rest.split_at(end);
        rest = after;
        let tokens = tokenizer.sink.tokens.get();
        feed(piece);
        if tokenizer.sink.tokens.get() != tokens {
            separators = 0;
        }
        separators += piece
            .bytes()
            .filter(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'"' | b'\''))
            .count();
        if separators > MOST_SEPARATORS {
            // ends a tag wherever in it the piece ended, and is nothing in a comment
            feed("\"'>");
            separators = 0;
            cut = true;
        }
    }
    tokenizer.end();
    let Bounded { builder, report, .. } = tokenizer.sink;
    let report = report.into_inner();
    Parsed {
        html: builder.sink.0.into_inner(),
        cut: cut || !report.is_empty(),
        report,
    }
}

type Handle = <HtmlTreeSink as html5ever::tree_builder::TreeSink>::Handle;

/// What stands between the tokenizer and the builder of the tree, and keeps from it the tags past the bounds.
struct Bounded {
    builder: TreeBuilder<Handle, HtmlTreeSink>,
    most_weight: usize,
    /// The weight of the elements made so far.
    weight: Cell<usize>,
    /// How many nodes of the tree are in the weight.
    weighed: Cell<usize>,
    /// How many more tags may open before the elements held are counted again.
    unchecked: Cell<usize>,
    /// The elements left out whose end tags are to come, which must close no other.
    left_out: RefCell<HashMap<LocalName, usize>>,
    report: RefCell<CleaningReport>,
    /// How many tokens came, but errors, which come within a tag.
    tokens: Cell<u64>,
    /// How many `<html>` tags came.
    roots: Cell<usize>,
}

/// Counts the elements the builder holds.
struct Held(Cell<usize>);

impl Tracer for Held {
    type Handle = Handle;

    fn trace_handle(&self, _node: &Handle) {
        self.0.set(self.0.get() + 1);
    }
}

impl Bounded {
    /// Whether the elements made weigh more than any HTML of its length does unless it has them made over and over.
    fn spent(&self) -> bool {
        self.weight.get() > self.most_weight
    }

    /// Whether the builder holds as many elements as it may. Counting them all, it counts them again only once as many
    /// tags opened as half of what was left.
    fn full(&self) -> bool {
        if let Some(left) = self.unchecked.get().checked_sub(1) {
            self.unchecked.set(left);
            return false;
        }
        let held = Held(Cell::new(0));
        self.builder.trace_handles(&held);
        let left = MOST_OPEN.saturating_sub(held.0.get());
        self.unchecked.set(left / 2);
        left == 0
    }

    /// Whether `tag` opens an element others may open inside.
    fn nests(&self, tag: &Tag) -> bool {
        let name: &str = &tag.name;
        !(VOID.contains(&name) || RAW.contains(&name))
            || self.builder.adjusted_current_node_present_but_not_in_html_namespace()
    }

    /// Whether `tag` goes to the builder; one that does not is told.
    fn takes(&self, tag: &Tag) -> bool {
        let mut left_out = self.left_out.borrow_mut();
        match tag.kind {
            StartTag => {
                let root = tag.name == local_name!("html");
                if root {
                    self.roots.set(self.roots.get() + 1);
                }
                let spent = self.spent() || (root && self.roots.get() > MOST_ROOTS);
                if spent || (self.nests(tag) && self.full()) {
                    self.report.borrow_mut().add_element(&tag.name);
                    if !spent {
                        *left_out.entry(tag.name.clone()).or_default() += 1;
                    }
                    return false;
                }
                left_out.remove(&tag.name);
                true
            }
            EndTag if self.spent() => false,
            EndTag => match left_out.get_mut(&tag.name) {
                Some(count) => {
                    *count -= 1;
                    if *count == 0 {
                        left_out.remove(&tag.name);
                    }
                    false
                }
                None => {
                    // what it closes held all those left out
                    left_out.clear();
                    true
                }
            },
        }
    }

    /// Adds the elements the last token made to the weight.
    fn weigh(&self) {
        let html = self.builder.sink.0.borrow();
        let mut nodes = html.tree.nodes();
        let made = nodes.len();
        let new = made - self.weighed.replace(made);
        let weight = (0..new)
            .filter_map(|_| nodes.next_back())
            .map(|node| match node.value() {
                Node::Element(element) => element.attrs().fold(ELEMENT_WEIGHT, |weight, (name, value)| {
                    weight + name.len() + value.len()
                }),
                _ => 0,
            });
        self.weight.set(self.weight.get().saturating_add(weight.sum()));
    }
}

impl TokenSink for Bounded {
    type Handle = Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Handle> {
        if !matches!(token, ParseError(_)) {
            self.tokens.set(self.tokens.get() + 1);
        }
        if let TagToken(tag) = &token
            && !self.takes(tag)
        {
            return TokenSinkResult::Continue;
        }
        let result = self.builder.process_token(token, line);
        self.weigh();
        result
    }

    fn end(&self) {
        self.builder.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.builder.adjusted_current_node_present_but_not_in_html_namespace()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many nodes the tree of `html` has, and how deep it goes.
    fn size(html: &str) -> (usize, usize) {
        let parsed = parse(html);
        let deepest = parsed.html.tree.nodes().map(|node| node.ancestors().count()).max();
        (parsed.html.tree.nodes().len(), deepest.unwrap_or_default())
    }

    /// The text of the tree of `html`.
    fn text(html: &str) -> String {
        parse(html).html.root_element().text().collect()
    }

    #[test]
    fn parses_as_the_browser_does_within_its_bounds() {
        let long = format!(
            "<p title=\"{}\">{}</p>",
            "é <b> ".repeat(3000),
            "ñ &amp; o ".repeat(3000)
        );
        let nested = format!("{}x{}", "<div>".repeat(200), "</div>".repeat(200));
        for html in [
            "",
            "plain",
            "<p>One<p>Two <b>bold <i>both</b> italic</i><br>x</p></p>after</br>",
            "<b><p>a</b>b</p><a href=/x>1<a href=/y>2</a>",
            "<table>out<td>in<tr><th>x</table><ul><li>1<li>2<ul><li>3</ul></ul>",
            "<svg><g><title>t</title></g><p>out</svg><math><mi>x</math>",
            "<script>if (a < b) { '</p>' }</script><style>p{}</style><textarea>\n<b></textarea><pre>\n\nx</pre>",
            "<template><p>t</template><select><option>1<option>2</select><!-- c --><?php x ?><![CDATA[x]]>",
            "<p a=1 a=2 b='x' c=\"y\" d>&lt;&notit;&#x41;\r\n\u{0}</p><plaintext><b>",
            &long,
            &nested,
        ] {
            let parsed = parse(html);
            assert!(!parsed.cut && parsed.report.is_empty(), "{html:.80}");
            assert_eq!(parsed.html.html(), Html::parse_fragment(html).html(), "{html:.80}");
        }
    }

    #[test]
    fn elements_nested_without_end_stop_nesting_and_keep_their_text() {
        for tag in ["div", "b", "span", "font", "ul><li"] {
            let html = format!("{}x", format!("<{tag}>").repeat(20_000));
            let (_, deepest) = size(&html);
            assert!(deepest < 2 * MOST_OPEN, "{tag}: {deepest}");
            assert_eq!(text(&html), "x");
            assert!(parse(&html).cut, "{tag}");
        }
        // in an SVG, where every element nests
        let (_, deepest) = size(&format!("<svg>{}", "<input><style>".repeat(20_000)));
        assert!(deepest < 2 * MOST_OPEN, "{deepest}");
    }

    #[test]
    fn what_is_left_out_closes_nothing_it_did_not_open() {
        let deep = 3000;
        let html = format!(
            "<section>{}in{}</section><p>after</p>",
            "<div>".repeat(deep),
            "</div>".repeat(deep)
        );
        let parsed = parse(&html);
        assert_eq!(parsed.report.names(), ["<div>"]);
        let root = parsed.html.root_element();
        let last = root.child_elements().last().expect("the paragraph");
        assert_eq!(last.html(), "<p>after</p>");
        assert_eq!(root.child_elements().count(), 2);
    }

    #[test]
    fn formatting_opened_again_in_each_paragraph_weighs_no_more_than_the_text_may() {
        let open: String = (0..400).map(|n| format!("<b a{n}>")).collect();
        let html = format!("<p>{open}{}", "</p><p>x".repeat(20_000));
        let (nodes, _) = size(&html);
        // without the bound, eight million
        assert!(nodes < 150_000, "{nodes}");
        assert_eq!(text(&html).len(), 20_000);

        let html = format!("<p><a href=\"{}\">{}", "y".repeat(100_000), "</p><p>x".repeat(10_000));
        let links: usize = parse(&html)
            .html
            .root_element()
            .descendent_elements()
            .filter_map(|element| element.attr("href"))
            .map(str::len)
            .sum();
        // without the bound, a gigabyte
        assert!(links < 5 * html.len() + FREE_WEIGHT, "{links}");
    }

    #[test]
    fn the_tags_of_the_root_do_not_add_their_attributes_without_end() {
        let html = (0..5000).map(|n| format!("<html a{n}>")).collect::<String>() + "<p>x</p>";
        let parsed = parse(&html);
        assert_eq!(parsed.html.root_element().value().attrs().count(), MOST_ROOTS);
        assert!(parsed.cut);
        assert_eq!(parsed.html.root_element().inner_html(), "<p>x</p>");
    }

    #[test]
    fn a_tag_of_countless_attributes_ends_and_one_of_many_does_not() {
        let attributes = |count: usize| (0..count).map(|n| format!(" a{n}")).collect::<String>();
        let most = |html: &str| {
            let parsed = parse(html);
            let most = parsed
                .html
                .root_element()
                .descendent_elements()
                .map(|each| each.value().attrs().count())
                .max();
            (most.unwrap_or_default(), parsed.cut)
        };
        assert_eq!(most(&format!("<p{}>x</p>", attributes(5000))), (5000, false));
        for quoted in ["", " b=\"", " b='", " b=", " b"] {
            let (most, cut) = most(&format!("<p{}{quoted}", attributes(60_000)));
            assert!(cut && most <= MOST_SEPARATORS + PIECE, "{quoted}: {most}");
        }
        let comment = format!("<!-- {} --><p>x</p>", "a ".repeat(60_000));
        assert_eq!(text(&comment), "x");
    }
}
