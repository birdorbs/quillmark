// The canonical consumer API, and the package's sole export: `@quillmark/wasm`
// resolves here.
//
// The `Quill`/`Document` `init` resolves to ARE the core build's classes, never
// wrappers. Two copies of this package are two WASM linear memories and two
// `Quill`/`Document` classes, so every method taking a handle refuses one
// belonging to another copy, with a `QuillmarkError` naming
// `npm ls @quillmark/wasm`. Errors are the exception: `isQuillmarkError` is
// structural.

// The instance types, so an annotation (`let q: Quill`) needs no await. Their
// values are `CoreSurface`'s.
export type { Quill, Document, QuillExclude } from '../core/wasm.js';

import type {
	InitInput,
	Quill as CoreQuill,
	Document as CoreDocument,
	QuillExclude as CoreQuillExclude,
	importMarkdown,
	exportMarkdown,
	normalize,
	invert,
	diff,
	diffRange,
	inheritedMarks,
	mapPos,
	repair,
	isInline,
	isLines,
	isPlain,
	isAttachmentKey,
	parseDocPath,
	formatDocPath,
	formatDiagnostic
} from '../core/wasm.js';

/**
 * The core build's surface, and therefore what `init` resolves to. Exported
 * nowhere statically, so awaiting is the only way to hold one.
 *
 * `Quill` and `Document` here are the classes, statics included, not the
 * instance types above.
 */
export interface CoreSurface {
	Quill: typeof CoreQuill;
	Document: typeof CoreDocument;
	QuillExclude: typeof CoreQuillExclude;
	importMarkdown: typeof importMarkdown;
	exportMarkdown: typeof exportMarkdown;
	normalize: typeof normalize;
	invert: typeof invert;
	diff: typeof diff;
	diffRange: typeof diffRange;
	inheritedMarks: typeof inheritedMarks;
	mapPos: typeof mapPos;
	repair: typeof repair;
	isInline: typeof isInline;
	isLines: typeof isLines;
	isPlain: typeof isPlain;
	isAttachmentKey: typeof isAttachmentKey;
	parseDocPath: typeof parseDocPath;
	formatDocPath: typeof formatDocPath;
	formatDiagnostic: typeof formatDiagnostic;
}

/**
 * Instantiate the core WASM build and resolve to its surface.
 *
 * ```ts
 * import { init } from '@quillmark/wasm';
 * const { Quill, Document } = await init();
 * ```
 *
 * The same line works everywhere: the binary streams from a URL in a browser
 * and is read off disk under Node.
 *
 * The only way in to `Quill`, `Document` and the free functions, so the pre-init
 * mistake is not expressible. Destructure at each entry point (route loader,
 * hydration path, worker) rather than threading one result around: the gate is
 * memoized and concurrency-safe, so every await after the first is free, and a
 * failed init clears the memo. Each realm initializes its own copy.
 *
 * Both failure codes reject, so one `catch` covers the gate. Backends are not
 * initialized here: `Engine` instantiates one on first render against it.
 *
 * @param source override the binary's source (bytes, a `Response`, a
 *   `WebAssembly.Module`, a URL) for hosts that route assets themselves or
 *   embed the binary. Pass it on the FIRST call; a later call passing a
 *   different source rejects with `runtime::init_conflict` rather than silently
 *   ignoring it. Passing the same value again is fine.
 */
export declare function init(source?: InitInput): Promise<CoreSurface>;

import type { CardAddr } from '../core/wasm.js';

/**
 * The main card's address: a named, {@link CardAddr}-typed alias for the empty
 * address `{}`, so a main-card write names its target. It *is* `{}` (frozen at
 * runtime), so `{}` and `undefined` stay equally valid. A card selector only,
 * never a field address.
 */
export declare const MAIN_CARD_ADDR: CardAddr;

/**
 * The key carrying the discriminant inside a variant-bearing enum's value. A
 * field declaring `variants:` is stored as `{value: <member>, …that member's
 * fields}`, so reading or writing one means naming this key; it crosses the
 * boundary inside untyped container data, with no type to read it off.
 * Reserved: no variant may declare a field under it, and
 * {@link QuillFieldSchema.variants}, keyed by member, never contains it.
 */
export declare const VARIANT_DISCRIMINANT_KEY: 'value';

/**
 * The id prefix of a transient anchor. One whose id opens with it moves with
 * its text through every write, rides the wire and every copy of a
 * `Document`, and is named in a receipt's `droppedAnchors` like any other;
 * `toStored`, the annotated `toMarkdown` and every hash leave it out, so it
 * lives as long as the value in memory holds it. Equality still sees it.
 * A suggestion the host keeps for one session anchors under it. A rewrite of
 * the anchored text leaves the anchor on what the diff kept, so a host that
 * depends on the exact text compares it with `anchorContext(id).quote`.
 */
export declare const TRANSIENT_ANCHOR_PREFIX: '~';

// Core-build types consumers read off `Quill`/`Document`.
export type {
	Card,
	PayloadItem,
	Diagnostic,
	Location,
	Severity,
	QuillSchema,
	QuillFieldSchema,
	QuillFieldType,
	QuillCardSchema,
	QuillCardBody,
	QuillFieldUi,
	QuillCardUi,
	QuillGroupUi,
	QuillMetadata,
	AuthoringDocument,
	AuthoringCard
} from '../core/wasm.js';

// The content model `Document`'s write primitive and readers speak
// (`apply(addr, change)`, `revise(addr, md)`, `replace(addr, content)`,
// `read(addr)`), offsets in UTF-16 code units. `ContentBlockKind` and `ContentMarkKind` are the shared halves of a
// read value and a step: destructure the kind off the envelope and spread it
// into the step.
export type {
	Content,
	ContentBlock,
	ContentBlockKind,
	ContentContainer,
	ContentMark,
	ContentMarkKind,
	ContentAnchor,
	ContentIsland,
	TableProps,
	Change,
	Step,
	Receipt,
	DroppedAnchor,
	WriteOptions,
	CardInput,
	PathStep,
	Addr,
	CardAddr,
	BaseOptions,
	DocumentBaseOptions,
	DocumentRevised,
	CardAdded,
	FieldsSet,
	AnnotatedMarkdown,
	AnnotatedExport,
	DocumentAnchor,
	AnchorContext,
	Reattached,
	Imported,
	DocPathSeg,
	Pos,
	MapResult,
	WrapKind,
	RawContent,
	Repair,
	Repaired
} from '../core/wasm.js';

// The schema-bound whole-document read on `quill.reader(doc)`: the resolved
// view (`reader.resolve()`, value + source per declared field, the body a
// `body` sibling on its card and never a row in `fields`).
export type {
	FieldSource,
	ResolvedField,
	ResolvedMain,
	ResolvedCard,
	Resolved
} from '../core/wasm.js';

/**
 * The error every fallible method in this package throws: parse
 * (`Document.parse`), document mutation, validation
 * (`Quill.fromTree`, `quill.validate`), and rendering (`engine.render`,
 * `engine.open`, `session.render`).
 *
 * This is a STRUCTURAL interface, not a class: the WASM layer throws a real
 * `Error` and attaches `diagnostics` to it, so there is no constructor to
 * `instanceof` against, narrow with {@link isQuillmarkError}. `diagnostics`
 * is always non-empty and opens with an error. A `severity: 'warning'` entry
 * after the errors is one raised before the failure that can explain it, such
 * as a package the quill's load skipped. `message` is the first diagnostic's
 * message (or an `"N error(s): …"` aggregate for multi-error failures), so
 * iterate `diagnostics` for per-error detail. The shape is identical to
 * `RenderResult.warnings` entries.
 */
export interface QuillmarkError extends Error {
	diagnostics: Diagnostic[];
}

/**
 * Narrow an unknown caught value to {@link QuillmarkError}. Structural
 * (`Error` carrying a `diagnostics` array), so it narrows errors from any build
 * or WASM instance in the page — unlike a handle, which is refused when it
 * comes from a second copy of this package.
 */
export declare function isQuillmarkError(e: unknown): e is QuillmarkError;

// `ContentIsland.type`, `ContentMark.type`, `ContentLine.kind` and
// `ContentContainer.container` are closed sets, so a bare discriminant check
// narrows the payload on its own:
// `line.kind === 'heading'` reaches `line.attrs.level`, with no guard to call.

// The backend-neutral render contract, defined here rather than re-exported from
// one private backend because no single backend owns the canonical API's types.
// The render build must satisfy these shapes; `runtime.types.test-d.ts` keeps
// them from diverging from the generated `pkg/render/wasm.d.ts`.

import type { Quill, Document, Card } from '../core/wasm.js';
import type { Diagnostic } from '../core/wasm.js';

/** One emitted output. */
export interface Artifact {
	format: OutputFormat;
	bytes: Uint8Array;
	mimeType: string;
}

/**
 * Options for one render, as a plain object. Any other key throws, `today`
 * included: the render
 * date is an argument of {@link Engine.render} and {@link Engine.open}, not an
 * option.
 */
export interface RenderOptions {
	format?: OutputFormat;
	/**
	 * Pixels per inch for raster formats (PNG); ignored by PDF, SVG and DOCX.
	 * Defaults to 144. Must be finite, above 0, and small enough to keep both
	 * sides of every rendered page within 16384 px — anything else throws
	 * `backend::invalid_raster_scale`, whose hint past the ceiling names a ppi
	 * that fits.
	 */
	ppi?: number;
	/**
	 * The pages to render, counted from 0; every page by default. PNG and SVG
	 * alone: PDF and DOCX throw `backend::page_selection_not_supported`.
	 */
	pages?: number[];
	/**
	 * Populate {@link RenderResult.regions} with schema-field geometry, for
	 * consumers without a live session. Defaults to `false`.
	 */
	regions?: boolean;
	/**
	 * The document title, over the plate's own `set document(title: ..)` and
	 * then the quill's `description`. A blank title counts as absent; read by
	 * PDF and DOCX, ignored by PNG and SVG.
	 */
	title?: string;
}

/**
 * How precisely a {@link ContentHit.pos} resolved: the marker a caret UI reads
 * to decide whether to trust the offset. Never sub-cluster: `'cluster'` is the
 * finest, `'segment'` the floor it degrades to on origin-less ink.
 *
 * - `'cluster'`: `pos` is the first content char of the cluster under the point.
 *   Place the caret there directly.
 * - `'segment'`: the point hit origin-less ink (list markers, numbering, code
 *   whose lines the plate hides), so `pos` is the containing segment's start, not a caret.
 */
export type HitGranularity = 'cluster' | 'segment';

/** A click resolved to a field and a UTF-16 offset into its Content. */
export interface ContentHit {
	/**
	 * The field's canonical `DocPath` address (`parseDocPath`-routable): the same
	 * address {@link LiveSession.fieldAt} returns for that point.
	 */
	field: string;
	pos: number;
	/**
	 * Whether {@link pos} is cluster-exact or floored to the segment start
	 * ({@link HitGranularity}). Absent when the backend does not report it.
	 */
	granularity?: HitGranularity;
}

/**
 * A rendered field region: the canonical `DocPath` field address (`field`) plus
 * its geometry (`rect`) on the page. Only fields with a schema address produce
 * one: a backend-only widget produces none, and the backend widget name never
 * appears.
 *
 * Use it to scroll to or highlight the focused field's rect; for the click
 * direction use {@link LiveSession.fieldAt}, which resolves a point on *any*
 * placement, not just the first one surfaced here.
 *
 * COORDINATE TRANSFORM. `rect` is in PDF points with a **bottom-left** origin
 * where a canvas or CSS overlay is top-left, so only the Y axis flips, off `y1`
 * — the rect's *upper* edge — and never off `y0`:
 *
 * ```js
 * const [x0, y0, x1, y1] = region.rect;
 * // Into a painted raster, at the scale it was painted at:
 * const scale = canvas.width / pageWidthPt;
 * const left = x0 * scale, top = (pageHeightPt - y1) * scale;
 * // Or, for an HTML overlay on a width:100% canvas, as % of the page, which
 * // tracks the displayed size across DPI and pane resize with no scale to thread:
 * const leftPct = (x0 / pageWidthPt) * 100, topPct = (1 - y1 / pageHeightPt) * 100;
 * ```
 */
export interface FieldRegion {
	/**
	 * The field's canonical `DocPath` address (`parseDocPath`-routable), not a
	 * backend widget name: `main.signature_block`,
	 * `cards.<kind>[<i>].signature_block`, an array element bracketed and a key
	 * dotted. The same spelling `Diagnostic.path` uses, so the two join on
	 * string equality.
	 */
	field: string;
	/** 0-based page index. */
	page: number;
	/** `[x0, y0, x1, y1]` in PDF points (1/72″), bottom-left origin. */
	rect: [number, number, number, number];
	/**
	 * The content slice this box covers: UTF-16 `[start, end)` into the field's
	 * `Content` for content ink (one segment), absent for a scalar's or a
	 * date's ink, a claim or a widget. Consumers key segment highlights on it;
	 * {@link LiveSession.fieldBoxes} unions same-page segments for the
	 * whole-field box.
	 */
	span?: [number, number];
}

/** A card slot a widget binds that no card of the document fills. */
export interface VacantSlot {
	/** The card kind the slot takes. */
	card: string;
	/** Which card of that kind, 0-based among its kind. */
	ordinal: number;
	/** The address inside the card, as a `DocPath` tail: `from`, `lines[0]`. */
	field: string;
}

/**
 * One box a link covers on a page. A link broken over lines or pages covers one
 * per piece.
 */
export interface PageLink {
	/** 0-based page index. */
	page: number;
	/** `[x0, y0, x1, y1]` in PDF points, bottom-left origin, as {@link FieldRegion.rect}. */
	rect: [number, number, number, number];
	/**
	 * Where it leads. A `url` is as the document or the quill spells it, so it can
	 * be relative or a bare fragment, which names nothing in this compile. A
	 * `place` is a point of this compile, in the coordinates of {@link rect}: what
	 * a reference, a citation, a footnote's mark or a contents entry leads to.
	 */
	target: { kind: 'url'; url: string } | { kind: 'place'; page: number; x: number; y: number };
}

/** The standard face a widget sets its value in. */
export type WidgetFace = 'helvetica' | 'times' | 'courier';

/**
 * One form widget of the current compile: a box a reader fills on the page.
 * Where a {@link FieldRegion} says where a schema field lands, a widget says
 * what kind of box stands there, and a box no schema field fills (a signature,
 * a signer's own field) is listed here and has no region.
 */
export type Widget = {
	/**
	 * The canonical `DocPath` address the widget binds, as
	 * {@link FieldRegion.field}. Absent on a widget no schema field fills, and
	 * on a {@link vacant} one.
	 */
	field?: string;
	/**
	 * The card slot the widget binds, where the document holds no card to fill
	 * it: an address that does not exist until that card does.
	 */
	vacant?: VacantSlot;
	/** 0-based page index. */
	page: number;
	/** `[x0, y0, x1, y1]` in PDF points, bottom-left origin, as {@link FieldRegion.rect}. */
	rect: [number, number, number, number];
	tooltip?: string;
} & (
	| {
			kind: 'text';
			multiline: boolean;
			/** The character cap a filler is held to, in UTF-16 units. */
			maxLen?: number;
			face: WidgetFace;
	  }
	| { kind: 'checkbox'; checked: boolean }
	| {
			kind: 'radio';
			/** The value the field holds when this box is the one set. */
			option: string;
			checked: boolean;
	  }
	| { kind: 'choice'; options: string[]; face: WidgetFace }
	| { kind: 'signature' }
);

/**
 * How a widget's drawn appearance sets a string. Lengths are PDF points in the
 * widget's own box, its lower-left corner at the origin.
 */
export interface TextFit {
	/** The size the text is drawn at, once any shrink to fit has run. */
	size: number;
	/** The left edge of every line. */
	x: number;
	/** The first line's baseline. */
	baseline: number;
	/** The step from one baseline down to the next. */
	leading: number;
	/**
	 * The lines as drawn: where the appearance breaks the string, a character
	 * outside the face's encoding as `?`, and a space a break falls on left out.
	 */
	lines: string[];
	/** Whether the box cuts some of the text off. */
	overflows: boolean;
}

/**
 * One address a compiled document fills, and the region address a click
 * reaches it through. A report, not a gate: a field a quill never prints is
 * legitimately unreachable.
 */
export interface FieldCoverage {
	/** The field's canonical `DocPath` address, as {@link FieldRegion.field}. */
	field: string;
	/**
	 * The `DocPath` of the region reaching `field`: `field` itself, or the
	 * nearest enclosing address a region carries (a row claim reaching its
	 * cells, a whole array its elements). Absent where no click reaches it.
	 */
	coveredBy?: string;
}

/** Result of one render. */
export interface RenderResult {
	/** One for PDF and DOCX, one per page for PNG and SVG. */
	artifacts: Artifact[];
	warnings: Diagnostic[];
	outputFormat: OutputFormat;
	/**
	 * Schema-field geometry, populated only when {@link RenderOptions.regions}
	 * asked for it. Page indices are document-space even under a `pages` subset.
	 */
	regions: FieldRegion[];
}

/** The emittable formats. */
export type OutputFormat = 'pdf' | 'svg' | 'png' | 'docx';

/** Page geometry, in points. */
export interface PageSize {
	widthPt: number;
	heightPt: number;
}

/** Bytes under attachment keys: what a document's image references name. */
export type Attachments = Map<string, Uint8Array> | Record<string, Uint8Array>;

/**
 * Output of {@link LiveSession.update}: `dirtyPages` lists the pages whose
 * content differs from the previous compile, including added pages; removed
 * pages are implied by `pageCount`. Repaint `dirty ∩ visible`.
 */
export interface ChangeSet {
	pageCount: number;
	dirtyPages: number[];
}

/**
 * {@link Engine.check}'s verdict on one quill: of `'empty'`, `'blank'` and
 * `'example'`, the canonical documents that rendered, and every diagnostic the
 * check drew, each once. Any error fails the quill; a strict gate fails a
 * warning too.
 */
export interface QuillCheck {
	covered: ('empty' | 'blank' | 'example')[];
	diagnostics: Diagnostic[];
}

/** {@link typstWorkspace}'s files, each by its path from the workspace directory. */
export interface TypstWorkspace {
	files: Record<string, Uint8Array>;
	/** The plate's path from the quill root. */
	plateFile: string;
	/** The quill's load warnings, the ones a render carries. */
	warnings: Diagnostic[];
}

/** Options for `new Engine(...)`, as a plain object. A key other than `fonts` throws. */
export interface EngineOptions {
	/**
	 * The host's font library: each a `.ttf`, `.otf`, `.ttc` or `.otc` file,
	 * whose faces set only text a `font_family` mark sets. The bytes are
	 * copied at construction, cross into the render build once, when it loads,
	 * and are parsed there once. A file it refuses rejects every verb that
	 * needs that build, the first and each later one, with the same error:
	 * `engine::font_unsupported` for another format, `engine::font_unreadable`
	 * for a file holding no readable face. A value that is not an array of
	 * `Uint8Array` throws at construction.
	 */
	fonts?: Uint8Array[];
}

/**
 * One face a session sets text in, with what an editor needs for an
 * `@font-face` rule: the family, the CSS weight and style, and the font file.
 * `index` is the face's place in `data` where the file is a collection.
 */
export interface FontFace {
	family: string;
	weight: number;
	style: 'normal' | 'italic' | 'oblique';
	index: number;
	data: Uint8Array;
}

/**
 * Render dispatcher over the canonical `Quill`/`Document`. Lazily
 * loads the render build, clones the quill and document into its WASM memory on
 * demand, renders, and frees the clones. The cross-memory crossing is invisible to callers.
 *
 * It runs the built-in backends, `typst` and `acroform`, which share that
 * build. Any other `quill.backendId` rejects with
 * `engine::backend_not_found`, the capability probes included. The diagnostic's
 * `hint` names the registered ids.
 */
export declare class Engine {
	constructor(options?: EngineOptions);

	/**
	 * Render `doc` against `quill` in one shot. Every argument is read
	 * synchronously before the first await, so the caller may `free()` both
	 * handles, and change `options` or `attachments`, as soon as this call
	 * returns. Rejects when `doc` names another quill
	 * (`quill::name_mismatch`) or a version this one does not satisfy
	 * (`quill::version_mismatch`), as `open` does.
	 *
	 * {@link RenderResult.warnings} carries every `quill.validate(doc)` warning
	 * but `backend::declined_construct`, then the compile's own, a decline among
	 * them. The load's (parse
	 * and `conform::*`) stay on `doc.warnings`, and a revise's on its receipt.
	 * A {@link LiveSession} carries the compile's alone: read
	 * `quill.validate(doc)` beside it.
	 *
	 * `today` reads as on {@link open}. An `options` key outside
	 * {@link RenderOptions} rejects, `today` among them.
	 *
	 * A compile that traps (out of memory, a panic) rejects as
	 * `runtime::backend_trapped`, the `WebAssembly.RuntimeError` on `cause`, as
	 * does a trap in any {@link LiveSession} member, and a
	 * `RangeError` or Firefox's `InternalError` for stack or memory exhaustion,
	 * which JavaScript engines raise for a stack overflow inside wasm. The build's state is then undefined, so every
	 * later call into it, from any `Engine` or session, rejects with the same trap without running: discard the
	 * realm.
	 */
	render(
		quill: Quill,
		doc: Document,
		options?: RenderOptions,
		today?: string,
		attachments?: Attachments
	): Promise<RenderResult>;

	/**
	 * Open a live render session (canvas preview / per-page paint / `update`).
	 * Every argument is read as {@link render} reads it, so the caller may
	 * `free()` both handles as soon as this call returns; the caller owns the
	 * returned session. It is freed when it is garbage collected;
	 * `.free()` gives its memory back at once.
	 *
	 * `today` (`YYYY-MM-DD`, default the local date) is the render date: a
	 * `today` date field renders as it, and so does a plate's
	 * `datetime.today()`. The session keeps it for every `update`.
	 *
	 * `attachments` holds the bytes under each key `quill.references(doc)`
	 * names, a writer-supplied image's. A PNG or JPEG that decodes within the
	 * engine's ceiling (200 MB an image, 800 MB a session) draws; any other reference draws nothing and warns on its field
	 * (`image::missing`, `image::unsupported`, `image::damaged`,
	 * `image::too_large`, `image::over_budget`). The session copies them and
	 * keeps them across `update`; {@link LiveSession.attach} adds or replaces
	 * one.
	 */
	open(quill: Quill, doc: Document, today?: string, attachments?: Attachments): Promise<LiveSession>;

	/**
	 * Load and instantiate `quill`'s backend build, reading no document and
	 * cloning no quill. It is the memoized load `render` and `open` await, so a
	 * host can start the fetch before it has a document to open. Only
	 * `quill.backendId` is read, before the first await. A failed load rejects
	 * (`runtime::backend_load_failed` for the built-ins) and the next call
	 * retries.
	 *
	 * `open` snapshots its document before awaiting this load: await `load`
	 * first, and the session's first compile is of the current document.
	 */
	load(quill: Quill): Promise<void>;

	/**
	 * Output formats `quill`'s backend can emit. An always-free pre-render probe:
	 * it answers from a static manifest without loading the
	 * backend binary or cloning the quill. Async for API stability.
	 */
	supportedFormats(quill: Quill): Promise<OutputFormat[]>;

	/**
	 * The text faces a `font_family` mark may set in a session of `quill`: the
	 * host library's, in the order of `fonts`. A quill's own fonts and the
	 * embedded fallback set its plate, never a mark. Loads the backend and
	 * clones the quill as `open` does; a backend that reads no fonts answers
	 * `[]`.
	 */
	fontFaces(quill: Quill): Promise<FontFace[]>;

	/**
	 * Check `quill` alone: its load warnings and backend files, then its empty
	 * document, blank form and example rendered in the backend's first format.
	 * Every diagnostic on the example is an error, a warning included. The
	 * judgment `quillmark check <quill>` makes. `today` reads
	 * as on {@link open}.
	 */
	check(quill: Quill, today?: string): Promise<QuillCheck>;
}

/**
 * The files Typst's own tooling needs to compile `quill`'s plate against
 * `doc`'s data, with `engine`'s font library under `fonts/`. Each of
 * `attachments` a render would draw lands in the helper package, and each
 * image it would not draw warns as a render warns. Under `standalone` the
 * quill's own files are laid beside them, so the directory compiles with
 * Typst alone. Rejects `typst::wrong_backend` for a quill of
 * another backend. `today` reads as on {@link Engine.open}. A free function
 * rather than an `Engine` method, since `Engine` carries only what every
 * backend does.
 */
export declare function typstWorkspace(
	engine: Engine,
	quill: Quill,
	doc: Document,
	options?: { standalone?: boolean; attachments?: Attachments },
	today?: string
): Promise<TypstWorkspace>;

/**
 * Iterative render session over a compiled snapshot. Garbage collection frees
 * it, as it does a `Quill` or `Document`; `free()` it sooner when a preview
 * closes, since it holds the whole compile.
 *
 * CANVAS PAINT IS COMPLETE: {@link LiveSession.paint} writes a whole page
 * raster, every piece of page content already visible in the painted pixels,
 * with no compositing required by the caller — acroform bakes each bound field
 * value into the widget's appearance stream to satisfy this. {@link LiveSession.regions}
 * carries schema-field geometry for overlays drawn on top; it is never needed to
 * complete the picture.
 *
 * A compile with no pages throws from {@link LiveSession.pageSize} and
 * {@link LiveSession.paint}, naming the page index and the `pageCount` that
 * excludes it. Every backend paints, so that is the only refusal either owes.
 */
export declare class LiveSession {
	private constructor();
	readonly pageCount: number;
	readonly warnings: Diagnostic[];
	/**
	 * Recompile the session against `doc`: the edit verb of a live preview.
	 * Transactional — on throw every read keeps serving the last-good compile and
	 * the session recovers on the next successful `update`. On success, repaint
	 * `dirtyPages ∩ visible`.
	 */
	update(doc: Document): ChangeSet;
	/**
	 * Supply `bytes` under `key` and recompile, transactionally as
	 * {@link update}: every reference to `key` draws them.
	 */
	attach(key: string, bytes: Uint8Array): ChangeSet;
	render(options?: RenderOptions): RenderResult;
	/**
	 * Schema-field geometry for this compiled session, keyed on the canonical
	 * `DocPath` address (`parseDocPath`-routable). A session-level query: no
	 * render, no byte artifact. Read it to scroll to / highlight the focused
	 * field over a `paint`-ed canvas; the click direction is {@link fieldAt}.
	 * Empty for backends that place no schema fields.
	 *
	 * `field` is **not** unique: a content field surfaces its **first placement**
	 * as one {@link FieldRegion} per page that placement touches, each claim on
	 * a field surfaces its own, and tracked content plus a `field:`-bound widget
	 * yields both, widget first. Group by `field`. Later placements of one value
	 * are not enumerated; {@link fieldAt} still resolves clicks on them.
	 */
	regions(): FieldRegion[];
	/**
	 * Every link the current compile draws, in page order, each page's in paint
	 * order. Read it again after each {@link update}: a {@link PageLink.target}
	 * in the document can move without its page being dirty. Empty for the
	 * AcroForm backend.
	 */
	links(): PageLink[];
	/**
	 * Every form widget of the current compile, bound or not, in an order that
	 * holds across this session's compiles and that {@link fit} indexes. Empty
	 * for a backend whose preview does not draw its widgets' values, which the
	 * Typst backend's does not.
	 */
	widgets(): Widget[];
	/**
	 * How widget `index` of {@link widgets} would set `text`, by the layout
	 * that draws its appearance, whatever value the document holds. A surface
	 * typing over the box draws `text` by it, so what is typed stands where it
	 * will rest. `undefined` for an index out of range and for a widget that
	 * draws no text.
	 */
	fit(index: number, text: string): TextFit | undefined;
	/**
	 * The whole-field highlight boxes for `field` (a canonical `DocPath` address,
	 * as {@link regions} keys): one union rect per page over the field's
	 * `span`-bearing content segments, the union {@link regions} leaves derived.
	 * **Content only**: a field placed solely as a scalar's ink, a claim or a
	 * bound widget carries no `span` and returns `[]`, its box being a single
	 * {@link regions} rect. Reflects the current compile.
	 */
	fieldBoxes(field: string): FieldRegion[];
	/**
	 * Every address the current compile fills that a reader could want to
	 * click — each non-blank declared leaf, every roster member held or not —
	 * with the region reaching it. Reflects the current compile.
	 */
	coverage(): FieldCoverage[];
	/**
	 * The schema field whose content is under a point on `page`: the canonical
	 * `DocPath` address to focus in the editor, or `undefined` off any field's
	 * ink. `x`/`y` are PDF points with a **bottom-left** origin, the same space as
	 * {@link FieldRegion.rect}. A pointer event reports CSS pixels, so divide by
	 * the CSS px per point the page is shown at,
	 * `k = canvas.clientWidth / pageWidthPt`, not by {@link paint}'s `scale`,
	 * which carries `devicePixelRatio`: `x = e.offsetX / k`,
	 * `y = pageHeightPt - e.offsetY / k`. Unlike {@link regions},
	 * *every* placement answers, not just the first.
	 *
	 * `tolPt` is how far off the ink a click still counts, in the same points,
	 * and defaults to `0` — exact. It is pointer slack, so derive it from the
	 * same `k` (`slackPx / k`) rather than fixing a value in points, which
	 * shrinks under the cursor as the page zooms out. The
	 * nearest placement answers and containment is distance zero, so raising
	 * `tolPt` only ever fills a miss.
	 */
	fieldAt(page: number, x: number, y: number, tolPt?: number): string | undefined;
	/**
	 * Fine-grained click → content position (caret placement). Same PDF-point
	 * space as {@link fieldAt}; `undefined` past `tolPt` from all content ink.
	 *
	 * `tolPt` buys the most here: the leading between two lines lies inside a
	 * paragraph and on no glyph, and under `tolPt` a point there takes the line
	 * it is nearer.
	 */
	positionAt(page: number, x: number, y: number, tolPt?: number): ContentHit | undefined;
	/**
	 * Content position → caret rect: reverse of {@link positionAt}. `field` is a
	 * canonical `DocPath` address (`parseDocPath`-routable), as {@link regions} keys;
	 * `pos` a UTF-16 offset into its `Content`, `undefined` inside a character.
	 */
	locate(field: string, pos: number): FieldRegion | undefined;
	/** Page geometry in points (1/72″). */
	pageSize(page: number): PageSize;
	/**
	 * Paint `page` into a 2D canvas context at `scale` backing-store pixels per
	 * point: `devicePixelRatio` times the CSS px per point the page is shown at.
	 * The painter owns `canvas.width`/`height`, reducing `scale` where it must so
	 * neither exceeds 16384 px, so `canvas.width / widthPt` is the scale painted
	 * at; the caller owns `canvas.style.*`, and a canvas styled `width: 100%`
	 * needs nothing back from the paint. Throws `backend::invalid_raster_scale`
	 * on a `scale` that is not finite and positive, or is under the least a
	 * 32-bit float holds at full precision (2⁻¹²⁶, about 1.2e-38).
	 *
	 * The write is a whole-backing-store `putImageData`, which bypasses the 2D
	 * context transform, `globalAlpha`, and clip, so give each visible page its
	 * own canvas: no compositing, sub-rect, or transform reaches through this
	 * call, and the raster is complete precisely so none is needed. Keep the
	 * per-page canvases alive while their pages stay near the viewport: each
	 * `paint` re-rasterizes from scratch, whereas an idle canvas retains its
	 * pixels for free.
	 */
	paint(
		ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
		page: number,
		scale: number
	): void;
	free(): void;
}

/** Options for `new WorkerEngine(...)`, as a plain object. Any other key throws. */
export interface WorkerEngineOptions {
	/** The host's font library, as {@link EngineOptions.fonts}. */
	fonts?: Uint8Array[];
	/**
	 * Start the Worker, for a host that serves its script itself: a bundler that
	 * does not follow `new Worker(new URL(..))`, or a page on another origin than
	 * the package. The script is the package's `runtime/worker.js`, a module,
	 * exported as `@quillmark/wasm/worker`.
	 * Called again whenever the last Worker has ended. A page with a
	 * Content-Security-Policy needs `worker-src 'self'` for the default one.
	 */
	worker?: () => Worker;
	/**
	 * Backends of other packages, each as its package exports it. A quill naming
	 * one of their ids runs in that backend's own Worker, which starts at the
	 * first call that needs it. Two of one id throw, the built-in ids included.
	 */
	backends?: WorkerBackend[];
}

/**
 * A backend in a package of its own, for {@link WorkerEngineOptions.backends}. Its
 * Worker runs `serve(self, build)` of `@quillmark/wasm/worker-host`, where
 * `build` is a build of this version's core with the backend registered.
 */
export interface WorkerBackend {
	/** What a quill names as `backend`. */
	id: string;
	formats: OutputFormat[];
	/** Start the backend's Worker. A function, since a bundler finds a Worker's script by its literal `new Worker(new URL(..))`. */
	worker: () => Worker;
	/** The address of the backend's binary. */
	wasm: string;
	/** The addresses of what else it loads, which its build's `default` takes. */
	assets?: Record<string, string>;
}

/**
 * {@link Engine} with the render build in a Web Worker, so no compile, paint or
 * render holds the page's thread: the page keeps the core build and its handles,
 * and each call posts the quill's files, once, and the document's stored form.
 * It runs the built-in backends and those of `backends`, in a browser alone.
 *
 * Every verb is {@link Engine}'s, save that `open` answers a
 * {@link WorkerSession}. The Worker starts at the first call that needs it and
 * runs calls one at a time, in the order made, for every session of the engine.
 *
 * A trap (`runtime::backend_trapped`) ends the Worker rather than the page: every
 * call in flight and every session of the engine rejects with it, and the next
 * call on the engine starts another Worker. So does one that fails to start, or
 * dies (`runtime::worker_failed`).
 */
export declare class WorkerEngine {
	constructor(options?: WorkerEngineOptions);
	/** {@link Engine.render}. */
	render(
		quill: Quill,
		doc: Document,
		options?: RenderOptions,
		today?: string,
		attachments?: Attachments
	): Promise<RenderResult>;
	/** {@link Engine.open}, answering a session that lives in the Worker. */
	open(
		quill: Quill,
		doc: Document,
		today?: string,
		attachments?: Attachments
	): Promise<WorkerSession>;
	/** {@link Engine.load}: starts the Worker and instantiates the build in it. */
	load(quill: Quill): Promise<void>;
	/** {@link Engine.supportedFormats}: starts no Worker. */
	supportedFormats(quill: Quill): Promise<OutputFormat[]>;
	/** {@link Engine.fontFaces}. */
	fontFaces(quill: Quill): Promise<FontFace[]>;
	/** {@link Engine.check}. */
	check(quill: Quill, today?: string): Promise<QuillCheck>;
	/**
	 * Stop the Worker now, whatever it is running, and give back its memory. Calls
	 * in flight and sessions reject with `runtime::worker_terminated`; a later call
	 * on the engine starts another Worker.
	 */
	terminate(): void;
}

/**
 * {@link LiveSession} in a {@link WorkerEngine}'s Worker. What a page reads of a
 * compile to lay it out (`pageCount`, `pageSize`, `warnings`, `regions`,
 * `fieldBoxes`, `links`, `widgets`) comes back with the compile and reads synchronously;
 * a call that asks about a point, a position or a string, or that runs the
 * backend, resolves once the Worker answers.
 *
 * The synchronous reads move to a compile as its `update` or `attach` resolves.
 * An asynchronous one is answered by the compile current when the Worker reaches
 * it, which with an update in flight is that update's.
 */
export declare class WorkerSession {
	private constructor();
	readonly pageCount: number;
	readonly warnings: Diagnostic[];
	/**
	 * {@link LiveSession.update}. `doc` is read before this returns. An update
	 * made while another compiles waits for it, and a later one takes its place, so
	 * edits made during a compile cost one compile: each settles as that one does,
	 * with one `ChangeSet`.
	 */
	update(doc: Document): Promise<ChangeSet>;
	/** {@link LiveSession.attach}, after the updates made before it. */
	attach(key: string, bytes: Uint8Array): Promise<ChangeSet>;
	/** {@link LiveSession.render}, of the last update made before it. */
	render(options?: RenderOptions): Promise<RenderResult>;
	regions(): FieldRegion[];
	links(): PageLink[];
	widgets(): Widget[];
	fieldBoxes(field: string): FieldRegion[];
	pageSize(page: number): PageSize;
	coverage(): Promise<FieldCoverage[]>;
	fit(index: number, text: string): Promise<TextFit | undefined>;
	fieldAt(page: number, x: number, y: number, tolPt?: number): Promise<string | undefined>;
	positionAt(page: number, x: number, y: number, tolPt?: number): Promise<ContentHit | undefined>;
	locate(field: string, pos: number): Promise<FieldRegion | undefined>;
	/**
	 * {@link LiveSession.paint}: the Worker rasterizes, and the canvas is sized and
	 * drawn in one step as this resolves, so it shows its last raster until then.
	 */
	paint(
		ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
		page: number,
		scale: number
	): Promise<void>;
	/** Free the session in the Worker. A later call, and an update still waiting, rejects with `runtime::session_freed`. */
	free(): void;
}

// `quill.writer(doc)` is patched onto the re-exported `Quill` prototype (the
// class is re-exported verbatim, so the method is declared by merging into the
// core module's `Quill` rather than redeclaring the class).
declare module '../core/wasm.js' {
	interface Quill {
		/**
		 * Bind this quill's schema to `doc` for typed writes. The returned writer
		 * holds both handles by reference and owns neither (nothing to `free()`);
		 * it is ephemeral by convention: bind, write, discard.
		 */
		writer(doc: Document): DocumentWriter;
		/**
		 * Bind this quill's schema to `doc` for schema-bound reads: the read twin of
		 * {@link Quill.writer}, mirroring core's `quill.reader(&doc)`. Each field is
		 * read in the values form (every content leaf as its codec's text, every
		 * other value as stored) with schema authority, so a name the schema does
		 * not declare throws rather than reading back `undefined`; the render
		 * view reads through `resolve()`. Holds both handles by reference and
		 * owns neither (nothing
		 * to `free()`); ephemeral by convention: bind, read, discard.
		 */
		reader(doc: Document): DocumentReader;
	}
	interface Document {
		/**
		 * The writes no quill schema checks, beside the typed ones of
		 * {@link Quill.writer}. Each holds every document invariant the typed
		 * writes do but the schema: names, the bounds, card ids, and each content
		 * value decoded as a body's is and stored in its canonical form, so
		 * `equals`, `toStored` and `toMarkdown` agree for a field as for a body.
		 */
		readonly unchecked: DocumentUnchecked;
	}
}

/** The schema-unchecked writes on a `Document`, from {@link Document.unchecked}. */
export interface DocumentUnchecked {
	/**
	 * Store a field at `addr` with no schema coercion, which a render applies
	 * later. A bare string is `Addr` shorthand for `{ field }`. Each content
	 * value in `value`, at any depth, decodes as a body write's does, throwing
	 * `edit::field_decode` where one does not. A body address throws, as do an
	 * out-of-range card and a malformed name.
	 */
	storeField(addr: Addr | string, value: unknown): void;
	/**
	 * Place a card whole and answer its `$id`: `at` omitted appends, a number
	 * inserts at that index (`0..=cards.length`). Accepts any `CardInput`,
	 * including a card read back out of a document. A card spelling no `id`
	 * mints one; a card spelling one keeps it, refused where it is no card id
	 * or another card holds it. Throws on an invalid kind, an out-of-range
	 * `at`, or a document holding 1,000 cards.
	 */
	insertCard(card: CardInput, at?: number): string;
}

import type { Addr, BaseOptions, CardAdded, DocumentBaseOptions, CardInput, Content, DocumentRevised, FieldsSet, PathStep, Receipt, Resolved } from '../core/wasm.js';

/**
 * A `Document` bound to its `Quill` for typed writes, from {@link Quill.writer}.
 * Speaks names, values, and markdown, so bare `set` / `setAll` / `revise` /
 * `addCard` / `card(i).set` replace threading the `quill` handle
 * through the underscored ABI. Holds both handles by reference and owns neither.
 *
 * Typed commit is the default whenever a quill is in hand: it resolves each
 * field's schema type and strict-commits it, throwing `edit::unknown_field` for an
 * undeclared name rather than falling back. `doc.unchecked.storeField`
 * remains the deliberate quill-free primitive (standalone
 * data, storage/migration infra, or not-yet-conforming in-progress input).
 */
export declare class DocumentWriter {
	constructor(quill: Quill, doc: Document);
	/**
	 * The hash of the document as this quill conforms it: the `baseHash`
	 * {@link reviseDocument} checks. A document loaded without its quill
	 * hashes as its conformed self, so a conform between the read and the
	 * write does not stale the base. Throws when the document declares a
	 * `$quill` this quill does not answer to.
	 */
	hash(): string;
	/**
	 * The hash of the body or field at `addr` through its schema: the
	 * `baseHash` {@link revise} checks. An absent `addr.field` hashes the body. A
	 * `richtext` or `text` field hashes its content however it is stored, ids
	 * and anchors included, any other type its stored value, an absent field as
	 * `null`. Throws `edit::unknown_field` for an undeclared name.
	 */
	hashAt(addr: Addr | string): string;
	/**
	 * Write one main-card field, converting `value` to the field's declared type.
	 * Throws on a value that does not fit, and throws `edit::unknown_field` for a name the schema does not declare.
	 *
	 * Content written over content, at any depth of the value, lands a string
	 * as {@link revise} does and a content object as `doc.replace` does: an
	 * anchor whose text survives stays, whether or not the value names it, and a value
	 * without a stored `x-` island throws `edit::drops_ext_island`. `null`
	 * clears the field and all it held. Returns the `FieldsSet` receipt naming
	 * each anchor dropped.
	 */
	set(name: string, value: unknown): FieldsSet;
	/**
	 * Write several main-card fields as {@link set} does, all or none: nothing is applied on
	 * error (throws a {@link QuillmarkError} carrying one diagnostic per
	 * offending field, including an `edit::unknown_field` for each undeclared name).
	 * Returns one `FieldsSet` for the batch, where an anchor one field gives up
	 * and another takes is not dropped.
	 */
	setAll(fields: Record<string, unknown>): FieldsSet;
	/**
	 * Revise the body or content field at `addr` from authored text: anchors
	 * ride the diff, and the write answers the `Receipt` a content write does,
	 * `applied` the change from the value before, its warnings at the value,
	 * and the anchors the write dropped or moved. A bare string is `Addr`
	 * shorthand for `{ field }`; an absent `addr.field` is the body, an absent
	 * `addr.card` the main card.
	 *
	 * The codec comes from the declared type, the body's being `richtext`:
	 * `richtext` diffs markdown, while `text` diffs the literal text and never
	 * imports markdown, so a byte-identical revise of a value carrying escapes
	 * is a byte no-op and its `applied` is one splice over the literal text. A
	 * field's result is schema-conformed (a one-paragraph `richtext` rejects a
	 * multi-block result), and an undeclared name throws `edit::unknown_field`.
	 *
	 * `opts.baseHash` names what the writer read, the hash {@link hashAt}
	 * answered. A value that hashes otherwise throws `edit::stale_base`,
	 * carrying `current`, and writes nothing.
	 */
	revise(addr: Addr | string, text: string, opts?: BaseOptions): Receipt;
	/**
	 * Replace the bound document with `markdown`, then conform it. Composable
	 * cards align to the stored ones by `$kind` and text similarity, an aligned
	 * card's body and stored content fields revise, their anchors riding the diff
	 * as {@link revise}'s do, and every declared content field lands in its stored form.
	 * Returns the `DocumentRevised` receipt, its `from` naming the stored card
	 * each composable card revises and its `warnings` ending with the
	 * `conform::*` ones, and clears `doc.warnings`. Throws when `markdown`
	 * declares a `$quill` this quill does not answer to, or does not parse,
	 * leaving the document unchanged.
	 *
	 * `opts.baseHash` names what the writer read, the hash {@link hash}
	 * answered. A document that hashes otherwise throws `edit::stale_base`
	 * before any mutation.
	 */
	reviseDocument(markdown: string, opts?: DocumentBaseOptions): DocumentRevised;
	/**
	 * Build a composable card of `kind`, write `fields` onto it as {@link setAll} does, set its
	 * body from optional markdown, and place it. `at` omitted appends, a number
	 * inserts at that index. Transactional: a rejected field (throwing a per-field
	 * diagnostic bundle) or an invalid kind, body, or position leaves the document
	 * untouched. The card's `$id` mints as `doc.unchecked.insertCard` mints
	 * one. Returns that id and the
	 * fields' `parse::dropped_construct` warnings, then the body import's,
	 * anchored under the placed card.
	 */
	addCard(kind: string, fields?: Record<string, unknown>, body?: string, at?: number): CardAdded;
	/** {@link Document.removeCard}. */
	removeCard(card: number | string): Card | undefined;
	/**
	 * A {@link CardWriter} for the composable card with index or `$id` `card`,
	 * which each write resolves, so a card no longer there does not throw here.
	 * One bound by index writes whichever card stands there at the write, after a
	 * `removeCard` or `addCard` too; one bound by `$id` follows its card.
	 */
	card(card: number | string): CardWriter;
}

/**
 * A composable card bound to its `Quill` for typed writes, from
 * {@link DocumentWriter.card}. Same verbs as {@link DocumentWriter}, targeting
 * the card it is bound to; each write throws `edit::index_out_of_range` or
 * `edit::unknown_card_id` where there is none.
 */
export declare class CardWriter {
	constructor(quill: Quill, doc: Document, card: number | string);
	/** The card twin of {@link DocumentWriter.hashAt}; no `field` hashes the body. */
	hashAt(addr?: { field?: string } | string): string;
	set(name: string, value: unknown): FieldsSet;
	setAll(fields: Record<string, unknown>): FieldsSet;
	/**
	 * The card twin of {@link DocumentWriter.revise}: no `field` revises the
	 * card's body. Throws `edit::unknown_field` for an undeclared name, and as every
	 * write here does where the card is gone.
	 */
	revise(addr: { field?: string } | string, text: string, opts?: BaseOptions): Receipt;
}

/**
 * A `Document` bound to its `Quill` for interpreted reads, from
 * {@link Quill.reader}: the read twin of {@link DocumentWriter}. One `get` reads
 * each field by its declared type — a richtext field to its markdown projection,
 * a text field to its literal text, every other type verbatim.
 *
 * The schema authority is the point: unlike the quill-free `Document.getStored`,
 * an undeclared name throws `edit::unknown_field` rather than reading back `undefined`,
 * and an undecodable content value throws `edit::field_decode`. The quill-free markdown
 * read of any one value is `Document.toMarkdown(addr)`.
 *
 * `getContent` is the same read at the other end of the codec, returning the
 * `Content` rather than the projection. It binds the quill for the same reason
 * `get` does: the same stored bytes decode two ways, and only the declared type
 * says which. `getContentAt` is that read one axis further in, for a `Content`
 * nested inside a composite field.
 */
export declare class DocumentReader {
	constructor(quill: Quill, doc: Document);
	/**
	 * Read the value at `addr`, interpreted by its declared type: a richtext field
	 * to markdown, every other type verbatim. A bare string is `Addr` shorthand for
	 * `{ field }`; an absent `addr.field` reads the body markdown. `undefined` for
	 * an absent field; throws `edit::unknown_field` for a name the schema does not declare,
	 * `edit::field_decode` for a richtext field holding an undecodable value, and
	 * `edit::index_out_of_range` for a bad `addr.card`.
	 *
	 * An integer past 2^53 reads as a `bigint`, on which `JSON.stringify` throws.
	 */
	get(addr: Addr | string): unknown;
	/**
	 * Read the content field at `addr` as canonical `Content`: the twin of
	 * {@link get}, which projects. Decodes through the codec the declared type
	 * names, so a committed field and a parsed one read back the same `Content`.
	 * An absent `addr.field` reads the body `Content`. `undefined` for an absent
	 * field; throws `edit::unknown_field`, `edit::field_not_content` for a declared type that is
	 * not a content leaf, `edit::field_decode` for an undecodable value, and
	 * `edit::index_out_of_range`.
	 */
	getContent(addr: Addr | string): Content | undefined;
	/**
	 * Read the `Content` nested inside the composite field at `addr`, at `path`:
	 * `[0]` an element of an `array<richtext>`, `["motto"]` an object's content
	 * property, `[1, "notes"]` a leaf under both, `["controlled_by"]` a variant's
	 * cell. The codec is the leaf's declared type's, resolved through the field
	 * schema's `items` / `properties` / `variants`, so the element's storage
	 * form is not the caller's business. The empty path is {@link getContent}.
	 *
	 * The `Content` is a write input, so this is the read a round-trip takes:
	 * an anchor and an island `id` have no markdown projection, and survive an
	 * edit only by riding this read back through `writer.set` of the field.
	 *
	 * `undefined` for an absent field and for a path that names nothing in the
	 * stored value: a repeater's row index goes stale between derive and read,
	 * so absence there is a read, not a fault. Throws `edit::unknown_field` for an
	 * undeclared name at any depth, `edit::field_not_content` when `path` resolves to no
	 * content leaf, `edit::field_decode` anchored at the addressed path, and
	 * `edit::index_out_of_range` for a bad `addr.card`.
	 */
	getContentAt(addr: Addr | string, path: PathStep[]): Content | undefined;
	/**
	 * The resolved-value view: for every declared field, the value the render
	 * projection would use and the source it came from (`authored` / `default` /
	 * `blank`). The one read that blank-fills and coerces; {@link get} reports
	 * what the document carries. Value and provenance only; diagnostics stay
	 * `quill.validate`'s. `today` reads as on {@link Engine.open}; an editor
	 * pairing it with a session passes the session's opening date.
	 */
	resolve(today?: string): Resolved;
}
