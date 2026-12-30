//! For tests: who's playing what, from the JSON in `QUARTZ_PLAYING`, as nothing should happen to the real players. One of them,
//! or several with the one on the bar first.

use quartz_widget::{
    Timeline,
    json::{self, Value},
    private::{
        clock, image,
        media::{Player, Playing},
    },
};

/// None for the real ones. The unit tests never have those.
pub fn players() -> Option<Vec<Player>> {
    match std::env::var("QUARTZ_PLAYING") {
        Ok(text) => Some(read(&text)),
        Err(_) => cfg!(test).then(Vec::new),
    }
}

pub fn read(text: &str) -> Vec<Player> {
    let given = match json::from_str(text) {
        Ok(Value::Array(several)) => several,
        Ok(one) => vec![one],
        Err(_) => return Vec::new(),
    };
    let now = clock::ticks();
    let player = |given: &Value| {
        let text = |name: &str| given[name].as_str().unwrap_or_default().to_owned();
        let ticks = |name: &str| given[name].as_i64().unwrap_or_default() * 10_000_000;
        let cover = image::from_file(text("cover").as_ref(), 320, 320).ok();
        Player {
            id: text("app"),
            album: text("album"),
            previous: given["previous"] != false,
            next: given["next"] != false,
            seek: given["seek"] != false,
            playing: Playing {
                app_id: text("app"),
                title: text("title"),
                artist: text("artist"),
                playing: given["paused"] != true,
                music: true,
                cover: cover.map(Into::into),
                timeline: Timeline::of(ticks("position"), 0, ticks("end"), now, now),
            },
        }
    };
    given.iter().map(player).collect()
}
