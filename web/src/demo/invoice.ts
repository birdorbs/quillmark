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
