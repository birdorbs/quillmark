//! Which of Typst's page counters a glyph prints, read from the expression
//! its span names: `counter(page).display()`, `here().page()` and the like
//! print the page's number, and `counter(page).final()` the page count. The
//! span is Typst's own record of where the glyph's text was made, so the
//! number is found where the source reads the counter, not where text
//! that happens to match it stands.

use typst::World;
use typst::syntax::ast::{Arg, Expr, LetBinding, LetBindingKind, Pattern};
use typst::syntax::{Span, SyntaxKind, SyntaxNode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Count {
    Page,
    Total,
}

/// What the expression `span` names prints, when it reads the page counter.
pub(super) fn count(world: &dyn World, span: Span) -> Option<Count> {
    let source = world.source(span.id()?).ok()?;
    let node = source.find(span)?;
    let expr = node.get().cast::<Expr>()?;
    reads(source.root(), expr, 0)
}

/// The binding a name, or with `call` a function, takes from a `let` in the
/// same file, when exactly one `let` binds it.
fn bound<'a>(root: &'a SyntaxNode, name: &str, call: bool) -> Option<Expr<'a>> {
    let mut found = None;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        stack.extend(node.children());
        if node.kind() != SyntaxKind::LetBinding {
            continue;
        }
        let Some(binding) = node.cast::<LetBinding>() else {
            continue;
        };
        let init = match binding.kind() {
            LetBindingKind::Closure(ident) if call && ident.as_str() == name => {
                match binding.init()? {
                    Expr::Closure(c) => Some(c.body()),
                    _ => None,
                }
            }
            LetBindingKind::Normal(Pattern::Normal(Expr::Ident(ident)))
                if !call && ident.as_str() == name =>
            {
                binding.init()
            }
            _ => continue,
        };
        if found.is_some() {
            return None;
        }
        found = Some(init?);
    }
    found
}

fn reads(root: &SyntaxNode, expr: Expr, depth: u8) -> Option<Count> {
    if depth > 4 {
        return None;
    }
    let on = |e: Expr| reads(root, e, depth + 1);
    match expr {
        Expr::Contextual(c) => on(c.body()),
        Expr::Parenthesized(p) => on(p.expr()),
        Expr::CodeBlock(b) => on(b.body().exprs().last()?),
        Expr::Ident(name) => on(bound(root, name.as_str(), false)?),
        Expr::FieldAccess(f) if f.field().as_str() == "page" && position(f.target()) => {
            Some(Count::Page)
        }
        Expr::FuncCall(call) => match call.callee() {
            Expr::FieldAccess(f) => {
                let target = f.target();
                match f.field().as_str() {
                    "display" | "get" if page_counter(root, target, depth) => Some(Count::Page),
                    "final" if page_counter(root, target, depth) => Some(Count::Total),
                    "at" if page_counter(root, target, depth) => Some(Count::Page),
                    "at" | "first" | "last" => on(target),
                    "page" => Some(Count::Page),
                    _ => None,
                }
            }
            Expr::Ident(name) => match name.as_str() {
                "str" | "numbering" => call.args().items().find_map(|a| match a {
                    Arg::Pos(e) => on(e),
                    Arg::Spread(s) => on(s.expr()),
                    Arg::Named(_) => None,
                }),
                name => on(bound(root, name, true)?),
            },
            _ => None,
        },
        _ => None,
    }
}

/// Whether `expr` is a location's `position()`, whose `page` is the page's
/// number.
fn position(expr: Expr) -> bool {
    matches!(expr, Expr::FuncCall(call)
        if matches!(call.callee(), Expr::FieldAccess(f) if f.field().as_str() == "position"))
}

/// Whether `expr` is `counter(page)`, or a name bound to it.
fn page_counter(root: &SyntaxNode, expr: Expr, depth: u8) -> bool {
    match expr {
        Expr::FuncCall(call) => {
            matches!(call.callee(), Expr::Ident(c) if c.as_str() == "counter")
                && matches!(
                    call.args().items().collect::<Vec<_>>().as_slice(),
                    [Arg::Pos(Expr::Ident(p))] if p.as_str() == "page"
                )
        }
        Expr::Parenthesized(p) => page_counter(root, p.expr(), depth),
        Expr::Ident(name) if depth < 4 => {
            bound(root, name.as_str(), false).is_some_and(|e| page_counter(root, e, depth + 1))
        }
        _ => false,
    }
}
