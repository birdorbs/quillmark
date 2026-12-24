import quillYaml from '../../../crates/fixtures/resources/quills/invoice/0.1.0/Quill.yaml?raw';
import plate from '../../../crates/fixtures/resources/quills/invoice/0.1.0/plate.typ?raw';
import markdown from '../../../docs/assets/gallery/invoice.md?raw';

const root = '../../../crates/fixtures/resources/quills/invoice/0.1.0/';
const fonts = import.meta.glob<string>('../../../crates/fixtures/resources/quills/invoice/0.1.0/assets/fonts/*.ttf', {
	query: '?url',
	import: 'default',
	eager: true
});

export const files = { 'Quill.yaml': quillYaml, 'plate.typ': plate };
/** Where the site serves the quill's fonts, by their paths in the quill. */
export const assets = Object.fromEntries(Object.entries(fonts).map(([path, url]) => [path.slice(root.length), url]));
export { markdown };

function between(text: string, start: string, stop: string): string {
	const from = text.indexOf(start);
	const to = text.indexOf(stop, from);
	if (from < 0 || to < 0) throw new Error(`demo excerpt: "${start}" to "${stop}" is not in the file`);
	return text.slice(from, to).trimEnd() + '\n';
}

/** The line items and the tax rate, as the home page shows them, out of their indent. */
export const quillYamlExcerpt =
	[
		between(quillYaml, '      items:', '        description:'),
		'        # …\n',
		between(quillYaml, '            quantity:', '              default:'),
		between(quillYaml, '            rate:', '              example:'),
		'      # …\n',
		between(quillYaml, '      tax_rate:', '        example:')
	]
		.join('')
		.replace(/^ {6}/gm, '') + '# …';
/** The lines of the plate that add those up and print them, as the home page shows them. */
export const plateExcerpt = [
	between(plate, '#let lines', '\n#let paid'),
	'// …\n',
	between(plate, '#table(', '  stroke:'),
	'  // …\n',
	between(plate, '        qm.region(at + ".quantity"', '      )\n    })'),
	'  // …\n)'
].join('');
