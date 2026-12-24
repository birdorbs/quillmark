import quillYaml from '../../../crates/fixtures/resources/quills/invoice/0.1.0/Quill.yaml?raw';
import plate from '../../../crates/fixtures/resources/quills/invoice/0.1.0/plate.typ?raw';
import paid from '../../../docs/assets/gallery/invoice.md?raw';

const root = '../../../crates/fixtures/resources/quills/invoice/0.1.0/';
const fonts = import.meta.glob<string>('../../../crates/fixtures/resources/quills/invoice/0.1.0/assets/fonts/*.ttf', {
	query: '?url',
	import: 'default',
	eager: true
});

export const files = { 'Quill.yaml': quillYaml, 'plate.typ': plate };
/** Where the site serves the quill's fonts, by their paths in the quill. */
export const assets = Object.fromEntries(Object.entries(fonts).map(([path, url]) => [path.slice(root.length), url]));
/** The gallery's invoice before payment, so the amount due answers the first edit. */
export const markdown = paid.replace(/^status:\n {2}value: paid\n {2}paid_on: .*\n/m, 'status:\n  value: sent\n');
if (markdown === paid) throw new Error('demo: the invoice has no paid status to reset');
