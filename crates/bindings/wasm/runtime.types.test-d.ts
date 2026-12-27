// Type-level DRIFT GUARD: `runtime/runtime.d.ts` declares the render-side types
// as the backend-neutral contract rather than re-exporting the private Typst
// build's, so this file asserts the two stay mutually assignable. If either
// drifts, one of the assignments below stops compiling.
//
// Run via `npm run typecheck`. Emits no runtime code.

import type {
	RenderResult as CanonicalRenderResult,
	RenderOptions as CanonicalRenderOptions,
	Artifact as CanonicalArtifact,
	OutputFormat as CanonicalOutputFormat,
	PageSize as CanonicalPageSize,
	FieldRegion as CanonicalFieldRegion,
	ChangeSet as CanonicalChangeSet,
	Engine,
	LiveSession,
	WorkerEngine,
	WorkerSession,
	ContentHit as CanonicalContentHit,
	FieldCoverage as CanonicalFieldCoverage,
	PageLink as CanonicalPageLink,
	Widget as CanonicalWidget,
	TextFit as CanonicalTextFit
  // The BUILT copy (synced from `runtime/runtime.d.ts` by build-wasm.sh / the
  // cp step), because only there does the d.ts's own `../core/wasm.js` import
  // resolve to the generated `pkg/core` build. The two copies are byte-identical.
} from '../../../pkg/runtime/runtime.d.ts';

import type {
	RenderResult as TypstRenderResult,
	RenderOptions as TypstRenderOptions,
	Artifact as TypstArtifact,
	OutputFormat as TypstOutputFormat,
	PageSize as TypstPageSize,
	FieldRegion as TypstFieldRegion,
	ChangeSet as TypstChangeSet,
	ContentHit as TypstContentHit,
	FieldCoverage as TypstFieldCoverage,
	PageLink as TypstPageLink,
	Widget as TypstWidget,
	TextFit as TypstTextFit
} from '../../../pkg/render/wasm';

// `Same` is mutual assignability plus the same property names: an all-optional
// pair stays assignable while one side lacks a member, which `KeysEqual` catches.

type KeysEqual<A, B> = [Exclude<keyof A, keyof B>, Exclude<keyof B, keyof A>] extends [
	never,
	never
]
	? true
	: false;

type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? KeysEqual<A, B> : false) : false;

const hoisted: [
	Same<CanonicalRenderResult, TypstRenderResult>,
	Same<CanonicalRenderOptions, TypstRenderOptions>,
	Same<CanonicalArtifact, TypstArtifact>,
	Same<CanonicalOutputFormat, TypstOutputFormat>,
	Same<CanonicalPageSize, TypstPageSize>,
	Same<CanonicalFieldRegion, TypstFieldRegion>,
	Same<CanonicalChangeSet, TypstChangeSet>,
	Same<CanonicalContentHit, TypstContentHit>,
	Same<CanonicalFieldCoverage, TypstFieldCoverage>,
	Same<CanonicalPageLink, TypstPageLink>,
	Same<CanonicalWidget, TypstWidget>,
	Same<CanonicalTextFit, TypstTextFit>
] = [true, true, true, true, true, true, true, true, true, true, true, true];
void hoisted;

// ── Re-export presence guard ────────────────────────────────────────
// The content edit vocabulary is DECLARED in the core build but consumed through
// the single runtime entry point, whose re-exports this list holds present.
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
	WriteOptions,
	CardInput,
	PathStep,
	Addr,
	CardAddr,
	BaseOptions,
	DocumentBaseOptions,
	DocumentRevised,
	FieldsSet,
	AnnotatedMarkdown,
	DocumentAnchor,
	AnchorContext,
	Reattached,
	Imported
} from '../../../pkg/runtime/runtime.d.ts';

import type {
	ContentBlock,
	ContentBlockKind,
	ContentContainer,
	ContentIsland,
	ContentMark,
	Step,
	TableProps
} from '../../../pkg/runtime/runtime.d.ts';

declare const guardIsland: ContentIsland;
declare const guardMark: ContentMark;
declare const guardBlock: ContentBlock;

// ── The vocabularies are closed ─────────────────────────────────────
// A name outside a union is a type error, which is the compile-time half of the
// decoder's refusal. Each `@ts-expect-error` fails `npm run typecheck` if its
// union ever regains a residual `string` arm.

// @ts-expect-error 'callout' is not a block kind
const closedBlock: ContentBlockKind = { kind: 'callout' };
void closedBlock;
// @ts-expect-error 'indent' is not a container
const closedContainer: ContentContainer = { id: 'c', kind: 'indent' };
void closedContainer;
// @ts-expect-error 'highlight' is not a mark type
const closedMark: ContentMark = { start: 0, end: 1, type: 'highlight' };
void closedMark;
// @ts-expect-error 'widget' is not an island type
const closedIsland: ContentIsland = { id: 'i', type: 'widget', props: {} };
void closedIsland;
// @ts-expect-error 'retype' is not a step
const closedStep: Step = { retype: { id: 'b0' } };
void closedStep;

// A bare discriminant check narrows the payload, with no guard.
if (guardBlock.kind === 'heading') {
	const level: number = guardBlock.attrs.level;
	void level;
}
if (guardMark.type === 'link') {
	const url: string = guardMark.attrs.url;
	void url;
}
if (guardIsland.type === 'table') {
	const props: TableProps = guardIsland.props;
	void props;
}

// ── The gate is the only way in ─────────────────────────────────────
// The guarantee `init` exists to hold: a value needing the WASM instance is
// reachable through the gate and nowhere else. A static export of one would
// type-check at every call site that forgot to await, and a floating promise is
// an ESLint rule rather than a `tsc` diagnostic, so a signature alone is no
// guard. The level the guarantee lives on is this one, so it is asserted here.
//
// Both assertions derive their names from `CoreSurface`, so a member added
// there is covered without touching this file.

import type * as runtimeModule from '../../../pkg/runtime/runtime.d.ts';
import type {
	CoreSurface,
	init as initFn,
	Quill as RuntimeQuill,
	Document as RuntimeDocument,
	CardInput,
	Content,
	QuillCardTitle,
	QuillSchema
} from '../../../pkg/runtime/runtime.d.ts';

// No gated name is among the module's VALUE exports. `Extract` collapses to
// `never` only while every one of them is absent.
type StaticallyReachable = Extract<keyof CoreSurface, keyof typeof runtimeModule>;
const gateIsTheOnlyDoor: StaticallyReachable extends never ? true : false = true;
void gateIsTheOnlyDoor;

// And the gate resolves to exactly that surface, in both directions.
const gateResolvesToSurface: CoreSurface = {} as Awaited<ReturnType<typeof initFn>>;
const surfaceIsWhatTheGateGives: Awaited<ReturnType<typeof initFn>> = {} as CoreSurface;
void gateResolvesToSurface;
void surfaceIsWhatTheGateGives;

// The classes arrive with their statics, so the whole construction surface is
// reachable off the destructure.
declare const gated: CoreSurface;
const fromTree: RuntimeQuill = gated.Quill.fromTree(new Map<string, Uint8Array>());
const parsed: RuntimeDocument = gated.Document.parse('# Hi');
void fromTree;
void parsed;

// A kind's label is a string, and its title what it says of one.
const { label, title } = {} as QuillSchema[string];
void (label satisfies string | undefined);
void (title satisfies QuillCardTitle | undefined);

// A card's title reads back as content, and a card is built with markdown too.
void (parsed.documentCard.title satisfies Content | undefined);
void ({ kind: 'note', title: 'A *title*' } satisfies CardInput);

// A worker session is the live one awaited: the same members, each taking the same
// arguments and answering the same value or a promise of it.
type Awaitable<T> = {
	[K in keyof T]: T[K] extends (...args: infer A) => infer R ? (...args: A) => Promise<R> | R : T[K];
};
void (0 as unknown as WorkerSession satisfies Awaitable<LiveSession>);
const sessionKeys: KeysEqual<WorkerSession, LiveSession> = true;
void sessionKeys;
type EngineVerbs = Omit<Engine, 'open'>;
void (0 as unknown as WorkerEngine satisfies EngineVerbs);
