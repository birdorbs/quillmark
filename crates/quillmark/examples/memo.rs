mod common;
use common::demo;

fn main() {
    demo("memo", "memo_output.pdf").expect("Demo failed");
}
