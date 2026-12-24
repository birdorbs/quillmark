//! The flagship `sample_memo` quill, end to end: one binary, so its 1.3 MB
//! loads once.

#![cfg(feature = "typst")]

mod blank_enum;
mod body;
#[path = "../common/mod.rs"]
mod common;
mod regions;
mod widgets;
