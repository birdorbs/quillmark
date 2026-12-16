import quillYaml from './invoice/Quill.yaml?raw';
import plate from './invoice/plate.typ?raw';
import markdown from './invoice/invoice.md?raw';

export const files = { 'Quill.yaml': quillYaml, 'plate.typ': plate };
export { markdown, plate, quillYaml };

function upTo(text: string, stop: string, ellipsis: string): string {
	const at = text.indexOf(stop);
	if (at < 0) throw new Error(`demo excerpt: "${stop}" is not in the file`);
	return text.slice(0, at).trimEnd() + '\n' + ellipsis;
}

/** The main card's fields, as the home page shows them. */
export const quillYamlExcerpt = upTo(quillYaml, '\n  line:\n', '  # …');
/** The plate up to the lines that print those fields, as the home page shows it. */
export const plateExcerpt = upTo(plate, '\n#let money(', '// …');
