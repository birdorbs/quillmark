import * as invoice from './invoice';
import paperMarkdown from './paper.md?raw';
import reportMarkdown from './report.md?raw';

export interface DemoDocument {
	name: string;
	/** One edit to try, and what it shows. */
	hint: string;
	/** The quill's text files, by path. */
	files: Record<string, string>;
	/** The URLs of its other files, by path. */
	assets: Record<string, string>;
	/** The document the editor opens on. */
	markdown: string;
	/** Opens the editor scrolled to the document's text, past its fields. */
	atText?: boolean;
}

const quills = '../../../crates/fixtures/resources/quills/';
const text = import.meta.glob<string>(
	[
		'../../../crates/fixtures/resources/quills/ieee_paper/0.1.0/**/*.{yaml,typ,toml}',
		'../../../crates/fixtures/resources/quills/status_report/0.2.0/*.{yaml,typ}'
	],
	{ query: '?raw', import: 'default', eager: true }
);
const fonts = import.meta.glob<string>('../../../crates/fixtures/resources/quills/ieee_paper/0.1.0/assets/fonts/*.otf', {
	query: '?url',
	import: 'default',
	eager: true
});

function under(dir: string, entries: Record<string, string>): Record<string, string> {
	const root = `${quills}${dir}/`;
	return Object.fromEntries(
		Object.entries(entries)
			.filter(([path]) => path.startsWith(root))
			.map(([path, value]) => [path.slice(root.length), value])
	);
}

/** The gallery's invoice before payment, so the amount due answers the first edit. */
const unpaid = invoice.markdown.replace(/^status:\n {2}value: paid\n {2}paid_on: .*\n/m, 'status:\n  value: sent\n');
if (unpaid === invoice.markdown) throw new Error('demo: the invoice has no paid status to reset');

export const documents: DemoDocument[] = [
	{
		name: 'Invoice',
		hint: 'Change a quantity and press Enter to see the total follow.',
		files: invoice.files,
		assets: invoice.assets,
		markdown: unpaid
	},
	{
		name: 'Paper',
		hint: 'Type @ in the text to cite a source or point at a table.',
		files: under('ieee_paper/0.1.0', text),
		assets: under('ieee_paper/0.1.0', fonts),
		markdown: paperMarkdown,
		atText: true
	},
	{
		name: 'Report',
		hint: 'Click a line on the page, and the cursor lands on it in the editor.',
		files: under('status_report/0.2.0', text),
		assets: {},
		markdown: reportMarkdown
	}
];
