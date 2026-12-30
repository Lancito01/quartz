//! What Quartz asks of the system: GlazeWM, media, sound, the wallpaper and the clock. Each source sleeps until something
//! happens, on a thread of its own, and hands over what's new.

pub mod audio;
pub mod behind;
pub mod calendar;
pub mod capture;
pub mod chime;
pub mod clock;
pub mod devices;
pub mod glaze;
pub mod http;
pub mod icons;
pub mod image;
pub mod keyboard;
pub mod library;
pub mod load;
pub mod media;
pub mod net;
pub mod network;
pub mod power;
mod processes;
pub mod sandbox;
pub mod sessions;
pub mod space;
pub mod startup;
pub mod stir;
pub mod system;
pub mod takeover;
pub mod tray;
pub mod update;
pub mod volume;
pub mod wallpaper;
