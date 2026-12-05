mod common;
use common::demo;

fn main() {
    demo("probity_memo", "sample_memo_output.pdf").expect("Demo failed");
}
