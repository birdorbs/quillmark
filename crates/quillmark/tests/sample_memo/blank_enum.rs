//! `frontmatter` and `indorsement` assert the styles they take, so a plate that
//! passes an authored blank through to either fails its compile.

use quillmark::RenderOptions;

use crate::common;

#[test]
fn every_enum_authored_blank_still_renders() {
    let markdown = "\
~~~card-yaml
$quill: sample_memo@0.2.0
$kind: main
letterhead_seal: \"\"
classification: \"\"
memo_style: \"\"
~~~

Body prose.

~~~card-yaml
$kind: indorsement
format: \"\"
action: \"\"
~~~
Indorsement prose.
";
    let (engine, quill) = common::memo();
    let doc = quillmark::Document::parse(markdown)
        .expect("parses")
        .document;
    let blocking = quill.validate(&doc);
    assert!(blocking.is_empty(), "a blank is in-domain: {blocking:?}");
    engine
        .render(quill, &doc, common::test_date(), &RenderOptions::default())
        .expect("a memo with every enum blank renders");
}
