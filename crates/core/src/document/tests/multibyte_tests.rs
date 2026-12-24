//! Regression coverage for the "string index N is not a character boundary"
//! panic class on the YAML scanner paths.

use super::decompose;

#[test]
fn multibyte_yaml_errors_reach_the_renderer_char_bounded() {
    // `assemble` must hand the caret renderer a char-bounded slice. A parse error
    // is the expected outcome; a panic is not.
    let inputs = [
        "~~~card-yaml\n$quill: q@0.1\n$kind: main\nf\u{2014}o: 1\nf\u{2014}o: 2\n~~~\n",
        "~~~card-yaml\n$quill: q@0.1\n$kind: main\nx: hello \u{2014} world\nbluf: *bad-alias\n~~~\n",
        "~~~card-yaml\n$quill: q@0.1\n$kind: main\nsystem_name: \u{201C}Service\u{201D}: Order API\n~~~\n",
    ];
    for input in inputs {
        let _ = decompose(input);
    }
}
