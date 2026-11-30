export const files = {
	'Quill.yaml': `quill:
  name: my_quill
  backend: typst
  version: "1.0.0"
  description: A title above the body

schema:
  main:
    fields:
      title:
        type: text
        description: The heading at the top of the page
`,
	'plate.typ': `#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 6in, height: 4in, margin: 0.75in)

= #qm.ink(qm.data, "title")

#qm.data.at("$body", default: "")
`
};

export const markdown = `~~~
$quill: my_quill
title: Hello, quillmark
~~~

This paragraph is the document body. *Markdown* works here.
`;
