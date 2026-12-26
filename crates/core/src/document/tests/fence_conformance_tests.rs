//! Cross-checks the hand-rolled scanner (`super::super::fences`) against
//! pulldown-cmark, the CommonMark parser bodies are read with: a card opens
//! exactly where CommonMark reads a heading.

use proptest::prelude::*;
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag};

use crate::document::Document;

/// One body line around list items, block quotes, fences and HTML.
fn arb_body_line() -> impl Strategy<Value = String> {
    let indent = prop::sample::select(vec!["", " ", "  ", "   ", "    ", "     ", "\t"]);
    let lead = prop::sample::select(vec!["", "- ", "* ", "1. ", "2) ", "- - ", "> ", "-", "#"]);
    let rest = prop::sample::select(vec![
        "```",
        "````",
        "~~~",
        "```rust",
        "code",
        "text",
        "* * *",
        "",
        "<!--",
        "-->",
        "<!-- x -->",
        "<div>",
        "</div>",
        "<pre>",
        "</pre>",
        "<b>",
        "<b>x</b>",
        "<?x",
    ]);
    (indent, lead, rest).prop_map(|(indent, lead, rest)| format!("{indent}{lead}{rest}"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// A `# x ::` line opens a card exactly when CommonMark reads a heading
    /// there, whatever list items, fences and HTML precede it, and the document's
    /// cards survive the markdown loop.
    #[test]
    fn a_card_registers_as_commonmark_reads_it(
        body in prop::collection::vec(arb_body_line(), 0..12)
    ) {
        let head = "~~~yaml\n$quill: q\n~~~\n\n";
        let text = format!("{}\n# x ::\n\nafter\n", body.join("\n"));
        let at = text.rfind("# x ::").unwrap();
        let commonmark = Parser::new(&text).into_offset_iter().any(|(event, range)| {
            let h1 = matches!(event, Event::Start(Tag::Heading { level: HeadingLevel::H1, .. }));
            h1 && range.start == at
        });

        let doc = Document::parse(&format!("{head}{text}")).unwrap().document;
        prop_assert_eq!(doc.cards().len() == 1, commonmark, "\n{}", text);

        let once = doc.to_markdown();
        let reparsed = Document::parse(&once).unwrap().document;
        prop_assert_eq!(doc.cards().len(), reparsed.cards().len(), "card count moved\n{}", once);
        prop_assert_eq!(&once, &reparsed.to_markdown(), "the loop did not settle");
    }
}
