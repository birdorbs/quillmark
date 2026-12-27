//! The export compile's probes: show and set rules in the library's base
//! styles that record, as labelled metadata, what Typst lays out without
//! tagging it. Each rule returns its element unchanged, or for a `\n` the
//! line break Typst lays it out as, so the probed document's ink is the live
//! one's, which [`export`](super::export) checks.

use std::sync::LazyLock;

use typst::Library;
use typst::comemo::{Track, Tracked};
use typst::diag::At;
use typst::engine::{Engine, Sink};
use typst::foundations::{
    Args, CastInfo, Content, Context, Dict, Element, Func, IntoValue, NativeElement,
    NativeFuncData, NativeFuncPtr, Property, Recipe, Regex, Scope, Selector, StyleChain,
    Transformation,
};
use typst::introspection::EmptyIntrospector;
use typst::layout::{
    AlignElem, BlockElem, BoxElem, ColumnsElem, GridCell, MoveElem, PadElem, PageElem,
    PagebreakElem, RepeatElem, RotateElem, ScaleElem, Sides, VElem,
};
use typst::model::{ParElem, TableCell};
use typst::routines::SpanMode;
use typst::syntax::{Span, SyntaxMode};
use typst::text::{LinebreakElem, SmallcapsElem};
use typst::utils::LazyHash;
use typst::visualize::RectElem;

/// One rule per element key, `newline` for a line break a string spells as
/// `\n`, and `page`, the foreground and the background every page carries,
/// so a document that sets one of them keeps the other. Values pass typed,
/// never as `repr` strings. A regex rule also matches every `linebreak` as a
/// `\n` and hands it over as text, before which a space no longer collapses;
/// `newline` returns a `linebreak` again, which the `linebreak` rule marks.
const PRELUDE: &str = r#"{
  let h(..d) = [#metadata((kind: "__qm_hint__", ..d.named()))<__qm_hint__>]
  (
    pagebreak: it => { it; h(hint: "break", weak: it.weak, to: it.to) },
    linebreak: it => { h(hint: "br"); it },
    newline: it => linebreak(),
    align: it => {
      let own = bare(it)
      if own != none { return own }
      context h(hint: "align", edge: "open", a: it.alignment, dir: text.dir, lang: text.lang)
      it
      h(hint: "align", edge: "close")
    },
    columns: it => { h(hint: "columns", edge: "open", count: it.count, gutter: it.gutter); it; h(hint: "columns", edge: "close") },
    block: it => {
      let own = bare(it)
      if own != none { return own }
      context h(hint: "block", edge: "open", a: align.alignment, size: text.size,
        sticky: it.at("sticky", default: false), breakable: it.at("breakable", default: true),
        above: it.at("above", default: auto), below: it.at("below", default: auto),
        leading: par.leading, spacing: par.spacing, top: text.top-edge, bottom: text.bottom-edge,
        dir: text.dir, lang: text.lang,
        fill: it.at("fill", default: none), stroke: it.at("stroke", default: none),
        inset: it.at("inset", default: none), outset: it.at("outset", default: none),
        height: it.at("height", default: auto),
        width: it.at("width", default: auto), body: it.at("body", default: none))
      it
      h(hint: "block", edge: "close")
    },
    rect: it => {
      if it.at("body", default: none) != none {
        context h(hint: "paint", fill: it.at("fill", default: rect.fill),
          stroke: it.at("stroke", default: rect.stroke), inset: it.at("inset", default: rect.inset),
          outset: it.at("outset", default: rect.outset))
      }
      it
    },
    box: it => {
      h(hint: "box", edge: "open", fill: it.at("fill", default: none), stroke: it.at("stroke", default: none),
        inset: it.at("inset", default: none), outset: it.at("outset", default: none))
      it
      h(hint: "box", edge: "close")
    },
    pad: it => {
      let own = bare(it)
      if own != none { return own }
      h(hint: "pad", edge: "open", left: it.at("left", default: 0pt), right: it.at("right", default: 0pt))
      it
      h(hint: "pad", edge: "close")
    },
    repeat: it => { h(hint: "repeat", edge: "open"); it; h(hint: "repeat", edge: "close") },
    scale: it => { h(hint: "transform", edge: "open", reflow: it.at("reflow", default: false)); it; h(hint: "transform", edge: "close") },
    rotate: it => { h(hint: "transform", edge: "open", reflow: it.at("reflow", default: false)); it; h(hint: "transform", edge: "close") },
    move: it => { h(hint: "transform", edge: "open", dx: it.at("dx", default: 0pt), dy: it.at("dy", default: 0pt)); it; h(hint: "transform", edge: "close") },
    smallcaps: it => { h(hint: "smallcaps", edge: "open"); it; h(hint: "smallcaps", edge: "close") },
    v: it => {
      if type(it.amount) == fraction { h(hint: "fr") } else if type(it.amount) == length {
        context {
          let by = it.amount.to-absolute()
          if by < 0pt { h(hint: "pull", by: by) } else if not it.at("weak", default: false) { h(hint: "space", by: by) }
        }
      }
      it
    },
    par: it => {
      context h(hint: "par", a: align.alignment, size: text.size,
        leading: par.leading, spacing: par.spacing, top: text.top-edge, bottom: text.bottom-edge,
        dir: text.dir, lang: text.lang)
      it
    },
    page: context {
      h(hint: "page", margin: page.margin, columns: page.columns, w: page.width, h: page.height,
        flipped: page.flipped, n: counter(page).get().first(), size: text.size,
        ascent: page.header-ascent, descent: page.footer-descent, gutter: columns.gutter,
        lines: par.line.numbering-scope)
      {
        show text: it => h(hint: "pnum", s: it.text)
        counter(page).display()
      }
    },
  )
}"#;

/// The probes a compile carries, each set fewer than the last, for a document
/// whose ink the last moved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Probes {
    All,
    /// All but the ones on either side of a block. Typst gives a `pad` or
    /// `columns` the height of its container only where it is the container's
    /// one child, and a probe is a child.
    Unwrapped,
    /// The page's alone, which stands apart from the document's flow.
    Page,
}

impl Probes {
    fn holds(self, elem: Element) -> bool {
        match self {
            Probes::All => true,
            Probes::Unwrapped => ![
                BlockElem::ELEM,
                PadElem::ELEM,
                ColumnsElem::ELEM,
                RepeatElem::ELEM,
                ScaleElem::ELEM,
                RotateElem::ELEM,
                MoveElem::ELEM,
            ]
            .contains(&elem),
            Probes::Page => false,
        }
    }
}

fn rules() -> [(&'static str, Element); 15] {
    [
        ("pagebreak", PagebreakElem::ELEM),
        ("linebreak", LinebreakElem::ELEM),
        ("align", AlignElem::ELEM),
        ("columns", ColumnsElem::ELEM),
        ("block", BlockElem::ELEM),
        ("box", BoxElem::ELEM),
        ("rect", RectElem::ELEM),
        ("pad", PadElem::ELEM),
        ("repeat", RepeatElem::ELEM),
        ("scale", ScaleElem::ELEM),
        ("rotate", RotateElem::ELEM),
        ("move", MoveElem::ELEM),
        ("smallcaps", SmallcapsElem::ELEM),
        ("par", ParElem::ELEM),
        ("v", VElem::ELEM),
    ]
}

/// A function of the prelude, over one element and the styles it is shown in.
macro_rules! native {
    ($name:literal, $f:expr) => {
        NativeFuncData {
            function: NativeFuncPtr(&|_: &mut Engine,
                                      context: Tracked<Context>,
                                      args: &mut Args| {
                let elem: Content = args.expect("element")?;
                let span = args.span;
                let styles = context.styles().at(span)?;
                Ok($f(elem, styles).into_value())
            }),
            name: $name,
            title: $name,
            docs: "",
            def_site: None,
            keywords: &[],
            contextual: true,
            scope: LazyLock::new(&Scope::new),
            params: LazyLock::new(&Vec::new),
            returns: LazyLock::new(&|| CastInfo::Any),
        }
    };
}

/// The two marks ride on fields Typst sets on every cell itself, so a style
/// of one reaches nothing but `bare`.
fn in_cell(on: bool) -> Property {
    Property::new(TableCell::is_repeated, on)
}

fn in_pad(on: bool) -> Property {
    Property::new(GridCell::is_repeated, on)
}

/// Marks what a cell lays its inset out with, so that `bare` finds it.
static CELL: NativeFuncData = native!("cell", |cell: Content, _: StyleChain| {
    let inset = match (cell.to_packed::<TableCell>(), cell.to_packed::<GridCell>()) {
        (Some(c), _) => c.inset.get(StyleChain::default()),
        (_, Some(c)) => c.inset.get(StyleChain::default()),
        _ => return cell,
    };
    let inset = inset.unwrap_or_default().map(Option::unwrap_or_default);
    match inset == Sides::default() {
        true => cell,
        false => cell.styled(in_cell(true)),
    }
});

/// The element without a probe where it is the pad a cell lays its inset out
/// with, the alignment around that pad or the block it is laid out as, and
/// `none` where it is the document's own. The reader takes a cell's inset and
/// alignment from the cell, and a probe there would take the cell's height
/// from what the cell holds.
static BARE: NativeFuncData = native!("bare", |elem: Content, styles: StyleChain| {
    if styles.get(TableCell::is_repeated) && elem.is::<AlignElem>() {
        Some(elem)
    } else if styles.get(TableCell::is_repeated) && elem.is::<PadElem>() {
        Some(elem.styled(in_cell(false)).styled(in_pad(true)))
    } else if styles.get(GridCell::is_repeated) && elem.is::<BlockElem>() {
        Some(elem.styled(in_pad(false)))
    } else {
        None
    }
});

/// `library` with `probes` as its outermost styles, or `None` when the
/// prelude fails to evaluate.
pub fn with_probes(
    world: &dyn typst::World,
    library: &LazyHash<Library>,
    probes: Probes,
) -> Option<Library> {
    let mut scope = Scope::new();
    scope.define_func_with_data(&BARE);
    let mut sink = Sink::new();
    let dict = (library.routines.eval_string)(
        world.track(),
        library,
        sink.track_mut(),
        EmptyIntrospector.track(),
        Context::none().track(),
        PRELUDE,
        SpanMode::Uniform(Span::detached()),
        SyntaxMode::Code,
        scope,
    )
    .ok()?
    .cast::<Dict>()
    .ok()?;
    let mut out = (**library).clone();
    for (key, elem) in rules().into_iter().filter(|(_, elem)| probes.holds(*elem)) {
        let func = dict.get(key).ok()?.clone().cast::<Func>().ok()?;
        out.styles.apply_one(
            Recipe::new(
                Some(Selector::Elem(elem, None)),
                Transformation::Func(func),
                Span::detached(),
            )
            .into(),
        );
    }
    if probes == Probes::All {
        for elem in [TableCell::ELEM, GridCell::ELEM] {
            out.styles.apply_one(
                Recipe::new(
                    Some(Selector::Elem(elem, None)),
                    Transformation::Func(Func::from(&CELL)),
                    Span::detached(),
                )
                .into(),
            );
        }
    }
    if probes.holds(LinebreakElem::ELEM) {
        let newline = dict.get("newline").ok()?.clone().cast::<Func>().ok()?;
        out.styles.apply_one(
            Recipe::new(
                Some(Selector::Regex(Regex::new("\n").ok()?)),
                Transformation::Func(newline),
                Span::detached(),
            )
            .into(),
        );
    }
    let page = dict.get("page").ok()?.clone().cast::<Content>().ok()?;
    out.styles
        .apply_one(Property::new(PageElem::foreground, Some(page.clone())).into());
    out.styles
        .apply_one(Property::new(PageElem::background, Some(page)).into());
    Some(out)
}
