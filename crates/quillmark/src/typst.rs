//! What only the Typst backend offers, as free functions over an [`Engine`], so
//! `Engine` carries only what every backend does.

use crate::{Attachments, CalendarDate, Document, Engine, Quill, RenderError};

/// The files Typst's own tooling needs to compile `quill`'s plate against
/// `doc`'s data on `today`, drawing `attachments` as a render does, with
/// `engine`'s font library in `fonts/`
/// ([`quillmark_typst::workspace::workspace`]). Under `standalone` the quill's
/// own files are laid beside them, so the directory compiles with Typst alone
/// ([`quillmark_typst::workspace::standalone`]).
pub fn workspace(
    engine: &Engine,
    quill: &Quill,
    doc: &Document,
    today: CalendarDate,
    attachments: &Attachments,
    standalone: bool,
) -> Result<quillmark_typst::workspace::Workspace, RenderError> {
    let plate = quill.plate_checked(doc, today)?;
    let library = engine.font_library();
    if standalone {
        quillmark_typst::workspace::standalone(quill, &plate, library, attachments)
    } else {
        quillmark_typst::workspace::workspace(quill, &plate, library, attachments)
    }
}
