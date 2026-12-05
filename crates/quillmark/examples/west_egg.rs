mod common;
use common::demo;

fn main() {
    demo("west_egg", "west_egg.pdf").expect("Demo failed");
}
