// The module a `WorkerEngine`'s Worker runs. The build is imported statically: a
// bundler emits a worker as one file, and Vite's default worker format refuses a
// dynamic import. Its binary's address comes from the page, so a bundler emits
// the binary once.
import * as build from '../render/wasm.js';
import { serve } from './worker-host.js';

serve(/** @type {any} */ (self), build);
