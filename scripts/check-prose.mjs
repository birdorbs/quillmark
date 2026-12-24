#!/usr/bin/env node
// Prose lint: the mechanical half of prose/README.md.
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import { posix } from 'node:path';

const problems = [];
const fail = (file, msg) => problems.push(`${file}: ${msg}`);

const INVARIANTS = 'prose/INVARIANTS.md';
const PROSE_ENTRIES = new Set(['README.md', 'INVARIANTS.md', 'references']);
// A relative markdown link target to a .md file (an outbound prose link).
const PROSE_LINK = /\]\((?!https?:)[^)]*\.md(?=[)#])/;
// A relative markdown link target of any kind.
const REL_LINK = /\]\((?!https?:|#)([^)\s]+)/g;
// A backticked repo path: slashed, with a dotted basename.
const CODE_PATH = /`([\w.-]+(?:\/[\w.-]+)*\/[\w-]+\.[a-z0-9]+)`/g;

// The outer bound; prose/README.md sets writers a tighter target.
const HARD = 700;

// Every file under `dir`, build and dependency output aside.
const SKIP = new Set(['target', 'node_modules', '.venv', 'pkg']);
const walkFiles = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    if (SKIP.has(e.name) || e.name.startsWith('.')) return [];
    const p = posix.join(dir, e.name);
    return e.isDirectory() ? walkFiles(p) : [p];
  });

// Released migration guides are era-stamped, so no rule applies to them.
const docs = walkFiles('docs').filter((p) => /\.mdx?$/.test(p) && !p.startsWith('docs/migrations/'));

// Lines outside fenced code, with their line numbers.
function unfenced(text) {
  const out = [];
  let fenced = false;
  text.split('\n').forEach((line, i) => {
    if (/^\s*(```|~~~)/.test(line)) {
      fenced = !fenced;
      return;
    }
    if (!fenced) out.push([i + 1, line]);
  });
  return out;
}

for (const name of readdirSync('prose').sort())
  if (!PROSE_ENTRIES.has(name)) fail(`prose/${name}`, `prose/ holds README.md, INVARIANTS.md and references/ only`);

const text = readFileSync(INVARIANTS, 'utf8');
if (!text.startsWith('# ')) fail(INVARIANTS, 'line 1 is not a `# Title`');
for (const [, target] of unfenced(text).map(([, l]) => l).join('\n').matchAll(REL_LINK))
  if (!existsSync(posix.join('prose', target.split('#')[0]))) fail(INVARIANTS, `link target \`${target}\` does not resolve`);

// A path resolves from the repo root, or as the tail of a file under `crates/`,
// where a rule names it from its crate or its `src/`.
const crateFiles = walkFiles('crates');
for (const [, p] of text.matchAll(CODE_PATH))
  if (!existsSync(p) && !crateFiles.some((f) => f.endsWith(`/${p}`)))
    fail(INVARIANTS, `path \`${p}\` resolves to no file, from the repo root or under \`crates/\``);

for (const file of walkFiles('prose/references').filter((p) => p.endsWith('.md'))) {
  const m = readFileSync(file, 'utf8').match(PROSE_LINK);
  if (m) fail(file, `links to another prose doc (\`${m[0]}\`): references are self-contained`);
}

// Table rows are records, not sentences, and may run long.
for (const file of [INVARIANTS, ...docs])
  for (const [n, line] of unfenced(readFileSync(file, 'utf8')))
    if (!/^\s*\|/.test(line) && line.length > HARD)
      fail(file, `line ${n} is ${line.length} chars (max ${HARD}): one claim per sentence; split the clauses into bullets or a table`);

if (problems.length) {
  for (const p of problems) console.error(`check-prose: ${p}`);
  process.exit(1);
}
console.log('check-prose: prose OK');
