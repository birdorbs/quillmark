use quillmark_content::change::{Change, IslandStep, Step, apply};
use quillmark_content::diff::revise;
use quillmark_content::markdown::{from_markdown, to_markdown, to_markdown_annotated};
use quillmark_content::model::{Anchor, Content, Island, IslandType};
use serde_json::json;

fn md(s: &str) -> Content {
    from_markdown(s).unwrap().content
}

#[test]
fn programmatic() {
    let src = "Intro cites [@fig-a].\n\n![alt](a.png)\n\n: Site plan with $x$ and [@tbl-b]. {#fig-a}\n\nAfter.\n";
    let mut c = md(src);
    // A comment anchored inside the caption.
    let fig = c.islands.iter().position(|i| i.island_type == IslandType::Image).unwrap();
    let fig_id = c.islands[fig].id.clone();
    c.islands[fig].slots.get_mut("caption").unwrap().anchors.push(Anchor::new("cm-1", 0, 4));
    c.normalize();
    c.validate().unwrap();

    // 1. A model rewrites the caption's wording through a markdown revise.
    let r = revise(&c, "Intro cites [@fig-a].\n\n![alt](a.png)\n\n: Site map with $x$ and [@tbl-b]. {#fig-a}\n\nAfter.\n").unwrap();
    let img = r.content.islands.iter().find(|i| i.island_type == IslandType::Image).unwrap();
    println!("revise caption wording: image id kept {} ({} -> {}); caption {:?}; caption anchors {:?}",
        img.id == fig_id, fig_id, img.id, img.slots.get("caption").map(|s| &s.text),
        img.slots.get("caption").map(|s| &s.anchors));

    // 2. A model renames the label through a revise.
    let r2 = revise(&c, "Intro cites [@fig-site].\n\n![alt](a.png)\n\n: Site plan with $x$ and [@tbl-b]. {#fig-site}\n\nAfter.\n").unwrap();
    let img2 = r2.content.islands.iter().find(|i| i.island_type == IslandType::Image).unwrap();
    println!("revise label rename: image id kept {}; label {:?}; caption anchors {:?}", img2.id == fig_id, img2.label(), img2.slots.get("caption").map(|s| &s.anchors));

    // 3. The annotated read a model is handed, and revising with it unchanged.
    let ann = to_markdown_annotated(&c);
    println!("annotated read:\n{}", ann.markdown);
    let r3 = revise(&c, &ann.markdown).unwrap();
    println!("revise with the annotated read unchanged: equal {}", r3.content == c);

    // 4. A typed step: set the label through props, then write into the caption slot.
    let mut props = c.islands[fig].props.clone();
    props["label"] = json!("fig-renamed");
    let step = Change::new(vec![Step::Island(IslandStep::Props { id: fig_id.clone(), props, slots: Default::default() })]);
    let done = apply(&c, &step).unwrap();
    println!("props step relabel: label {:?}, caption kept {}", done.content.islands[fig].label(), done.content.islands[fig].slots.contains_key("caption"));

    // 5. Insert a reference island into prose by a step.
    let ref_isl = Island::new("isl-new", IslandType::Ref).with_props(json!({"to": "fig-a", "supplement": "left"}));
    let ins = Change::new(vec![Step::Island(IslandStep::Insert { at: 6, island: ref_isl, block: None })]);
    match apply(&c, &ins) {
        Ok(d) => println!("insert ref step: {}", to_markdown(&d.content).lines().next().unwrap()),
        Err(e) => println!("insert ref step refused: {e:?}"),
    }
    // 6. Insert a ref into the caption slot through a nested step.
    let ref2 = Island::new("isl-new2", IslandType::Ref).with_props(json!({"to": "eq-1"}));
    let nested = Change::new(vec![Step::Nested { island: fig_id.clone(), slot: "caption".into(),
        change: Change::new(vec![Step::Island(IslandStep::Insert { at: 0, island: ref2, block: None })]) }]);
    match apply(&c, &nested) {
        Ok(d) => println!("nested insert into caption: {}", to_markdown(&d.content).lines().nth(4).unwrap_or("")),
        Err(e) => println!("nested insert into caption refused: {e:?}"),
    }
    // 7. Insert a display equation into a caption: should be refused.
    let m = Island::new("isl-m", IslandType::Math).with_props(json!({"tex": "y", "display": true}));
    let bad = Change::new(vec![Step::Nested { island: fig_id.clone(), slot: "caption".into(),
        change: Change::new(vec![Step::Island(IslandStep::Insert { at: 0, island: m, block: None })]) }]);
    println!("display equation into caption: {:?}", apply(&c, &bad).err());
}
