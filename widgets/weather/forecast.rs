//! Asks Open-Meteo, on a thread that sleeps unless something shows the weather and there's a place to ask about.

use super::answers::{
    OLD, Place, Reading, Whereabouts, forecast_path, read_address, read_forecast, read_search, search_path, wait,
};
use quartz_widget::net::{Net, Request};
use std::{
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

pub const UNKNOWN: &str = "No place has that name";
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// What's known by now.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Known {
    pub reading: Option<Reading>,
    /// Where it's of, or why there's none.
    pub place: Option<Result<String, String>>,
    /// Where that is.
    pub at: Option<Place>,
}

enum Message {
    /// None while nothing shows it.
    Look(Option<Whereabouts>),
    /// The PC slept, and time went on without the thread.
    Woke,
}

pub struct Forecast(Sender<Message>);

/// Where the three services are.
#[derive(Clone)]
pub struct Services {
    pub forecast: String,
    pub search: String,
    pub address: String,
    /// The squares of the map.
    pub tiles: String,
}

impl Services {
    /// A test has a stand-in for all of them on this PC, at the port in `QUARTZ_WEATHER_PORT`.
    pub fn new() -> Self {
        let stand_in = std::env::var("QUARTZ_WEATHER_PORT").ok();
        if let Some(port) = stand_in.and_then(|port| port.parse::<u16>().ok()) {
            let here = format!("http://127.0.0.1:{port}");
            return Self {
                forecast: here.clone(),
                search: here.clone(),
                address: here.clone(),
                tiles: here,
            };
        }
        Self {
            forecast: "https://api.open-meteo.com".into(),
            search: "https://geocoding-api.open-meteo.com".into(),
            address: "https://get.geojs.io".into(),
            tiles: "https://tile.openstreetmap.org".into(),
        }
    }
}

impl Forecast {
    /// Asks nobody anything before it's told what to look for.
    pub fn start(
        net: Arc<dyn Net>,
        services: Services,
        report: impl Fn(Known) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // What was reported last. None when it has to be said again.
            let (mut now, mut told) = (Known::default(), Some(Known::default()));
            let (mut wanted, mut shown) = (None, false);
            // Where that is, once it's found.
            let mut place: Option<Place> = None;
            let (mut read_at, mut next, mut failures) = (None::<Instant>, Instant::now(), 0);
            let tell = move |now: &Known, told: &mut Option<Known>| {
                if told.as_ref() != Some(now) {
                    *told = Some(now.clone());
                    report(now.clone());
                }
            };
            loop {
                if read_at.is_some_and(|at| at.elapsed() > OLD) {
                    (now.reading, read_at) = (None, None);
                }
                // Before what can take a while.
                tell(&now, &mut told);
                if let Some(whereabouts) = wanted.as_ref().filter(|_| shown)
                    && Instant::now() >= next
                {
                    let answer = ask(&*net, &services, whereabouts, &mut place);
                    match (answer, &place) {
                        (Ok(reading), Some(place)) => {
                            failures = 0;
                            (now.reading, read_at) = (Some(reading), Some(Instant::now()));
                            now.place = Some(Ok(place.name.clone()));
                            now.at = Some(place.clone());
                        }
                        (Err(error), _) => {
                            log(format!("weather: {error}"));
                            failures += 1;
                            if now.reading.is_none() {
                                now.place = Some(Err(error));
                            }
                        }
                        (Ok(_), None) => {}
                    }
                    let unknown = now.place == Some(Err(UNKNOWN.into()));
                    // Asking again wouldn't change that.
                    next = Instant::now() + if unknown { A_DAY } else { wait(failures) };
                }
                tell(&now, &mut told);
                let message = if wanted.is_some() && shown {
                    rx.recv_timeout(next.saturating_duration_since(Instant::now()))
                } else {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                match message {
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) | Ok(Message::Woke) => {}
                    Ok(Message::Look(None)) => shown = false,
                    Ok(Message::Look(Some(whereabouts))) => {
                        (shown, told) = (true, None);
                        if wanted.as_ref() != Some(&whereabouts) {
                            wanted = Some(whereabouts);
                            // What was there is about somewhere else.
                            (now, place, read_at) = (Known::default(), None, None);
                            (next, failures) = (Instant::now(), 0);
                        }
                    }
                }
            }
        });
        Self(tx)
    }

    /// Looks for the weather there from now on, or rests.
    pub fn look(&self, whereabouts: Option<Whereabouts>) {
        _ = self.0.send(Message::Look(whereabouts));
    }

    pub fn woke(&self) {
        _ = self.0.send(Message::Woke);
    }
}

fn ask(
    net: &dyn Net,
    services: &Services,
    whereabouts: &Whereabouts,
    place: &mut Option<Place>,
) -> Result<Reading, String> {
    let place = match place {
        Some(place) => place,
        None => place.insert(match whereabouts {
            Whereabouts::At(latitude, longitude) => Place {
                name: format!("{latitude}, {longitude}"),
                latitude: *latitude,
                longitude: *longitude,
            },
            Whereabouts::Named(name) => {
                let answer = get(net, &services.search, &search_path(name))?;
                read_search(&answer, name).ok_or(UNKNOWN)?
            }
            Whereabouts::ByAddress => {
                let answer = get(net, &services.address, "/v1/ip/geo.json")?;
                read_address(&answer).ok_or("The place of this address isn't known")?
            }
        }),
    };
    let answer = get(net, &services.forecast, &forecast_path(place))?;
    read_forecast(&answer).ok_or_else(|| "The answer makes no sense".into())
}

fn get(net: &dyn Net, base: &str, path: &str) -> Result<String, String> {
    let name = base.split("//").nth(1).and_then(|rest| rest.split(':').next()).unwrap_or(base);
    match net.http(&Request::get(format!("{base}{path}"))) {
        Ok(answer) if answer.status == 200 => Ok(String::from_utf8_lossy(&answer.body).into_owned()),
        Ok(answer) => Err(format!("{name} answers {}", answer.status)),
        Err(_) => Err(format!("{name} can't be reached")),
    }
}
