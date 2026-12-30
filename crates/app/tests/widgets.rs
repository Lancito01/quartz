//! The on-screen tests of each built-in widget, from `widgets\<name>\tests\screen\`, which `build.rs` finds.

mod common;

include!(concat!(env!("OUT_DIR"), "/screen.rs"));
