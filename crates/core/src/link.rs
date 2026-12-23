//! The links of a compiled [`LiveSession`](crate::session::LiveSession),
//! queried via [`links`](crate::session::LiveSession::links).

/// One box a link covers on a page. A link broken over lines or pages covers
/// one per piece.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageLink {
    /// 0-based page index.
    pub page: usize,
    /// `[x0, y0, x1, y1]`, PDF points, bottom-left origin of the page as drawn,
    /// as [`RenderedRegion::rect`](crate::region::RenderedRegion).
    pub rect: [f32; 4],
    pub target: LinkTarget,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LinkTarget {
    /// An address as the document or the plate spells it: absolute, relative or
    /// a bare fragment.
    Url { url: String },
    /// A point of this compile, in the coordinates of [`PageLink::rect`].
    Place { page: usize, x: f32, y: f32 },
}
