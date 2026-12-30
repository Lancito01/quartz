//! For tests: the devices there are, from the JSON in `QUARTZ_DEVICES`, as nothing should happen to the real ones.

use quartz_widget::{
    json::{self, Value},
    private::sound::{Device, Form},
};

pub fn devices() -> Option<Vec<Device>> {
    read(&std::env::var("QUARTZ_DEVICES").ok()?)
}

pub fn read(text: &str) -> Option<Vec<Device>> {
    let given: Vec<Value> = json::from_str(text).ok()?;
    let device = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        Device {
            id: text("id"),
            name: text("name"),
            about: text("about"),
            form: match given["form"].as_str() {
                Some("headphones") => Form::Headphones,
                Some("screen") => Form::Screen,
                Some("plug") => Form::Plug,
                _ => Form::Usual,
            },
            input: given["input"] == true,
            percent: given["percent"].as_f64().unwrap_or_default() as f32,
            muted: given["muted"] == true,
            default: given["default"] == true,
        }
    };
    Some(given.iter().map(device).collect())
}
