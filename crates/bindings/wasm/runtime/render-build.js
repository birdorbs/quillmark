// The render build, which both backends ship in, as `Engine` reaches it. NEVER
// imported statically: that would pull a multi-MB binary into the eager graph.

import { backendLoad } from './shared.js';

/**
 * `load` is read at `new Engine(..)`. It is a property so the suite can stand
 * its own build behind an engine; the package exports no path to it.
 */
export const renderBuild = {
	load: backendLoad(
		'render',
		() => import('../render/wasm.js'),
		() => new URL('../render/wasm_bg.wasm', import.meta.url)
	)
};
