mod common;
use common::demo;

fn main() {
    demo("sample_memo", "sample_memo_output.pdf").expect("Demo failed");
}
