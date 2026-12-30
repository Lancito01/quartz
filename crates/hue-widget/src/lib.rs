//! The very source that's built into Quartz.

#[path = "../../../widgets/hue/lib.rs"]
mod hue;

quartz_widget::export!(hue::make, "connect");
