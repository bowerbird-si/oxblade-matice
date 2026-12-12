//! A browser's HTML parser sees one script element that holds exactly this crate's script, and the
//! page around it intact, whatever the translations, the locale or the generated file hold. The
//! parser is html5ever's, with scripting enabled, so its tokenizer runs in the script data states
//! that `<!--` and `<script` inside a script element change.
//!
//! The same pages built from PHP's bytes break, which is why those bytes differ here.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::*;
use dom_query::Document;
use dom_query::NodeId;
use html5ever::buffer_queue::BufferQueue;
use html5ever::tokenizer::{EndTag, StartTag, Token, TokenSink, TokenSinkResult, Tokenizer};
use html5ever::tree_builder::TreeBuilder;
use oxblade_matice::{GenerateOptions, Matice, MaticeConfig, Restrictions};

/// A parsed page and the tags its tokenizer produced, in order: `+p`, `-p`, `+script`, …
struct Parsed {
    document: Document,
    trace: Vec<String>,
}

impl Parsed {
    fn count(&self, tag: &str) -> usize {
        self.trace.iter().filter(|entry| entry.as_str() == tag).count()
    }

    /// The paragraph after the element is a child of `body`, outside every script.
    fn after_is_outside(&self) -> bool {
        let after = self.document.select("#after");
        after.nodes().first().is_some_and(|node| {
            node.parent()
                .and_then(|parent| parent.node_name())
                .is_some_and(|name| &*name == "body")
        })
    }
}

/// Parses the way a browser does: the tree builder drives the tokenizer.
fn parse(html: &str) -> Parsed {
    struct Recorder {
        tree: TreeBuilder<NodeId, Document>,
        trace: Rc<RefCell<Vec<String>>>,
    }

    impl TokenSink for Recorder {
        type Handle = NodeId;

        fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<NodeId> {
            if let Token::TagToken(tag) = &token {
                let sign = match tag.kind {
                    StartTag => "+",
                    EndTag => "-",
                };
                self.trace.borrow_mut().push(format!("{sign}{}", &*tag.name));
            }
            self.tree.process_token(token, line)
        }

        fn end(&self) {
            self.tree.end();
        }

        fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
            self.tree
                .adjusted_current_node_present_but_not_in_html_namespace()
        }
    }

    let input = BufferQueue::default();
    input.push_back(html.into());
    let tokenizer = Tokenizer::new(
        Recorder {
            tree: TreeBuilder::new(
                Document::default(),
                html5ever::tree_builder::TreeBuilderOpts {
                    scripting_enabled: true,
                    ..Default::default()
                },
            ),
            trace: Rc::new(RefCell::new(Vec::new())),
        },
        Default::default(),
    );
    while !input.is_empty() {
        let _ = tokenizer.feed(&input);
    }
    tokenizer.end();
    let Recorder { tree, trace } = tokenizer.sink;
    Parsed {
        document: tree.sink,
        trace: trace.take(),
    }
}

fn page(element: &str) -> String {
    format!("<!DOCTYPE html><html><body><p id=\"before\">a</p>{element}<p id=\"after\">b</p></body></html>")
}

fn generator(tree: &str, locale: &str, fallback: &str) -> (tempfile::TempDir, Matice) {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant(tree, base.path(), false);
    let settings = MaticeConfig {
        generate_translations_path: base.path().join("out/matice_translations.js"),
        ..MaticeConfig::new(base.path())
    };
    (
        base,
        Matice::new(settings)
            .with_locale(locale)
            .with_fallback_locale(fallback),
    )
}

fn holds_one_intact_element(html: &str, parsed: &Parsed) {
    let scripts = parsed.document.select("script");
    assert_eq!(scripts.length(), 1, "one script element\n{html}");
    assert_eq!(scripts.attr("id").as_deref(), Some("matice-translations"));
    assert!(
        parsed.document.select("script script").is_empty(),
        "no script inside the script\n{html}"
    );
    assert!(parsed.document.select("script p#after").is_empty());
    assert!(
        parsed.after_is_outside(),
        "the paragraph after is outside\n{html}"
    );
    assert_eq!(parsed.count("+script"), 1, "{:?}\n{html}", parsed.trace);
    assert_eq!(parsed.count("-script"), 1, "{:?}\n{html}", parsed.trace);
    assert_eq!(parsed.trace.first().map(String::as_str), Some("+html"));
    assert_eq!(parsed.trace.last().map(String::as_str), Some("-html"));
    // The element's text is the script this crate wrote, and nothing else.
    let written = html
        .split("<script id=\"matice-translations\">")
        .nth(1)
        .and_then(|rest| rest.split("</script>").next())
        .expect("the element");
    assert!(
        scripts.text().contains(written.trim()),
        "{}\n{html}",
        scripts.text()
    );
}

#[test]
fn hostile_translations_stay_inside_the_element() {
    for tree in ["openers", "unicode", "marker", "quirks", "shapes", "shop"] {
        let (_base, matice) = generator(tree, "en", "en");
        let html = matice.generate("", &GenerateOptions::new()).expect("generated");
        let parsed = parse(&page(&html));
        holds_one_intact_element(&html, &parsed);
        let file = matice.generate_file(true).expect("written");
        let cached = matice
            .generate("", &GenerateOptions::new().use_cache(true))
            .expect("generated");
        assert!(cached.contains("Using cached translations"), "{tree}");
        let _ = file;
        let parsed = parse(&page(&cached));
        holds_one_intact_element(&cached, &parsed);
    }
}

#[test]
fn hostile_locales_and_restrictions_stay_strings() {
    let locale = "</script><script>alert(1)</script>x'; alert(2); '<!--<script>\u{2028}\n\\";
    let fallback = "o'clock</SCRIPT><!--<script";
    let (_base, matice) = generator("shop", locale, fallback);
    let html = matice
        .generate(
            "",
            &GenerateOptions::new().restrictions(Restrictions::new().only(["auth"])),
        )
        .expect("generated");
    assert!(html.contains(r"locale: '\u003C/script>\u003Cscript>alert(1)\u003C/script>x\'; alert(2); \'\u003C!--\u003Cscript>\u2028\n\\',"));
    assert!(html.contains(r"fallbackLocale: 'o\'clock\u003C/SCRIPT>\u003C!--\u003Cscript',"));
    let parsed = parse(&page(&html));
    holds_one_intact_element(&html, &parsed);
    assert!(parsed.document.select("script").text().contains("alert(1)"));
}

#[test]
fn a_foreign_generated_file_is_never_inlined() {
    let (_base, matice) = generator("shop", "en", "en");
    let path = matice.config().generate_translations_path.clone();
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
    std::fs::write(
        &path,
        "const Matice = {}</script><script>alert(1)</script><!--<script>",
    )
    .expect("a foreign file");
    let html = matice
        .generate("", &GenerateOptions::new().use_cache(true))
        .expect("generated");
    assert!(!html.contains("Using cached translations"));
    assert!(!html.contains("alert(1)"));
    let parsed = parse(&page(&html));
    holds_one_intact_element(&html, &parsed);
}

/// Where a script element is not allowed, the browser takes the directive's output for text and
/// prints the translations: the documented limit of the placement, shown with a browser's parser.
#[cfg(feature = "blade")]
#[test]
fn inside_an_attribute_or_a_textarea_the_directive_is_text_not_a_script() {
    use oxblade::engine::Environment;
    use oxblade::loader::MemoryLoader;

    let (_base, matice) = generator("shop", "en", "en");
    let matice = std::sync::Arc::new(matice);
    for (template, selector) in [
        ("<div title=\"@translations\">page</div>", "div"),
        ("<textarea>@translations</textarea>", "textarea"),
    ] {
        let environment = oxblade_matice::blade::register(
            Environment::builder(MemoryLoader::new().view("probe", template)),
            std::sync::Arc::clone(&matice),
        )
        .expect("registered")
        .build();
        let html = environment.render("probe", Default::default()).expect("rendered");
        let parsed = parse(&page(&html));
        assert_eq!(parsed.document.select("script").length(), 0, "{html}");
        let text = parsed.document.select(selector).text();
        assert!(text.contains("const Matice = {"), "{text}");
    }
}

#[test]
fn the_same_pages_from_php_s_bytes_break() {
    // PHP's own output for the openers tree, from the fixture.
    let generate = fixtures("generate");
    let php = generate
        .iter()
        .find(|fixture| fixture["id"] == "diff-script-openers-html")
        .expect("the case")["out"]
        .as_str()
        .expect("a string");
    assert!(php.contains(r#""comment_open":"<!--""#));
    let parsed = parse(&page(php));
    // `<!--` then `<script` puts the tokenizer in its double-escaped state, where the element's
    // own closing tag no longer ends it: the script is never closed and the rest of the page,
    // the paragraph after included, becomes script text.
    assert_eq!(parsed.count("-script"), 0, "{:?}", parsed.trace);
    assert!(parsed.document.select("#after").is_empty());
    assert!(
        parsed
            .document
            .select("script")
            .text()
            .contains("<p id=\"after\">b</p>")
    );

    // PHP writes the locale as it is.
    let generate = fixtures("generate");
    let quote = generate
        .iter()
        .find(|fixture| fixture["id"] == "diff-locale-with-quote")
        .expect("the case")["out"]
        .as_str()
        .expect("a string");
    assert!(quote.contains("locale: 'en'x',"));
    let (_base, matice) = generator("shop", "en'x", "en");
    let ours = matice.generate("", &GenerateOptions::new()).expect("generated");
    assert!(ours.contains(r"locale: 'en\'x',"));
    let php_style = ours.replace(r"locale: 'en\'x',", "locale: 'en'x',");
    assert_eq!(php_style, quote.replace(PHP_HEADER_LINE, RUST_HEADER_LINE));

    // A locale holding a closing tag: what PHP would print, built from the port's output.
    let (_base, matice) = generator("shop", "</script><script>alert(1)</script>", "en");
    let ours = matice.generate("", &GenerateOptions::new()).expect("generated");
    let php_style = ours.replace(
        r"locale: '\u003C/script>\u003Cscript>alert(1)\u003C/script>',",
        "locale: '</script><script>alert(1)</script>',",
    );
    assert_ne!(php_style, ours);
    let parsed = parse(&page(&php_style));
    // The element ends at the locale's closing tag, and the locale's script runs on the page.
    assert_ne!(parsed.document.select("script").length(), 1, "{:?}", parsed.trace);
    assert!(parsed.document.select("script").text().contains("alert(1)"));
}
