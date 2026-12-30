//! The built-in widgets, one for each folder of `widgets\`. Each is written against `quartz_widget` alone.

pub use quartz_widget::{Host, Widget};

include!(concat!(env!("OUT_DIR"), "/widgets.rs"));
