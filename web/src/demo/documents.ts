import * as invoice from './invoice';
import paperMarkdown from './paper.md?raw';
import resumeMarkdown from './resume.md?raw';

export interface DemoDocument {
	name: string;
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
		'../../../crates/fixtures/resources/quills/ieee_paper/0.2.0/**/*.{yaml,typ,toml}',
		'../../../crates/fixtures/resources/quills/classic_resume/0.1.0/**/*.{yaml,typ,toml}'
	],
	{ query: '?raw', import: 'default', eager: true }
);
const fonts = import.meta.glob<string>(
	[
		'../../../crates/fixtures/resources/quills/ieee_paper/0.2.0/assets/fonts/*.otf',
		'../../../crates/fixtures/resources/quills/classic_resume/0.1.0/packages/ttq-classic-resume/fonts/*.ttf'
	],
	{ query: '?url', import: 'default', eager: true }
);

function under(dir: string, entries: Record<string, string>): Record<string, string> {
	const root = `${quills}${dir}/`;
	return Object.fromEntries(
		Object.entries(entries)
			.filter(([path]) => path.startsWith(root))
			.map(([path, value]) => [path.slice(root.length), value])
	);
}

export const documents: DemoDocument[] = [
	{
		name: 'Invoice',
		files: invoice.files,
		assets: invoice.assets,
		markdown: invoice.markdown
	},
	{
		name: 'Paper',
		files: under('ieee_paper/0.2.0', text),
		assets: under('ieee_paper/0.2.0', fonts),
		markdown: paperMarkdown,
		atText: true
	},
	{
		name: 'Resume',
		files: under('classic_resume/0.1.0', text),
		assets: under('classic_resume/0.1.0', fonts),
		markdown: resumeMarkdown
	}
];
