//! The weather, from Open-Meteo. The thread asks only while something shows it, and only once there's a place to ask about.

use crate::http::{Host, request};
use quartz_core::weather::{
    OLD, Place, Reading, Whereabouts, forecast_path, read_address, read_forecast, read_search,
    search_path, wait,
};
use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

const UNKNOWN: &str = "No place has that name";
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// What's known by now.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Weather {
    pub reading: Option<Reading>,
    /// Where it's of, or why there's none.
    pub place: Option<std::result::Result<String, String>>,
}

enum Message {
    /// None while nothing shows it.
    Look(Option<Whereabouts>),
    /// The PC slept, and time went on without the thread.
    Woke,
}

pub struct Forecast(Sender<Message>);

/// The three services. Tests have a stand-in for all of them on this PC.
struct Services {
    forecast: Host,
    search: Host,
    address: Host,
}

impl Services {
    fn new() -> Self {
        let stand_in = std::env::var("QUARTZ_WEATHER_PORT").ok();
        if let Some(port) = stand_in.and_then(|port| port.parse().ok()) {
            let host = Host {
                name: "127.0.0.1".into(),
                port,
                secure: false,
                strict: false,
            };
            return Self {
                forecast: host.clone(),
                search: host.clone(),
                address: host,
            };
        }
        Self {
            forecast: Host::of("api.open-meteo.com"),
            search: Host::of("geocoding-api.open-meteo.com"),
            address: Host::of("get.geojs.io"),
        }
    }
}

impl Forecast {
    /// Asks nobody anything before it's told what to look for.
    pub fn start(
        report: impl Fn(Weather) + Send + 'static,
        log: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let services = Services::new();
            // What was reported last. None when it has to be said again.
            let (mut now, mut told) = (Weather::default(), Some(Weather::default()));
            let (mut wanted, mut shown) = (None, false);
            // Where that is, once it's found.
            let mut place: Option<Place> = None;
            let (mut read_at, mut next, mut failures) = (None::<Instant>, Instant::now(), 0);
            let tell = move |now: &Weather, told: &mut Option<Weather>| {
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
                    let answer = ask(&services, whereabouts, &mut place);
                    match (answer, &place) {
                        (Ok(reading), Some(place)) => {
                            failures = 0;
                            (now.reading, read_at) = (Some(reading), Some(Instant::now()));
                            now.place = Some(Ok(place.name.clone()));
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
                            (now, place, read_at) = (Weather::default(), None, None);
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
    services: &Services,
    whereabouts: &Whereabouts,
    place: &mut Option<Place>,
) -> std::result::Result<Reading, String> {
    let place = match place {
        Some(place) => place,
        None => place.insert(match whereabouts {
            Whereabouts::At(latitude, longitude) => Place {
                name: format!("{latitude}, {longitude}"),
                latitude: *latitude,
                longitude: *longitude,
            },
            Whereabouts::Named(name) => {
                let answer = get(&services.search, &search_path(name))?;
                read_search(&answer, name).ok_or(UNKNOWN)?
            }
            Whereabouts::ByAddress => {
                let answer = get(&services.address, "/v1/ip/geo.json")?;
                read_address(&answer).ok_or("The place of this address isn't known")?
            }
        }),
    };
    let answer = get(&services.forecast, &forecast_path(place))?;
    read_forecast(&answer).ok_or_else(|| "The answer makes no sense".into())
}

fn get(host: &Host, path: &str) -> std::result::Result<String, String> {
    match request(host, path) {
        Ok((200, text)) => Ok(text),
        Ok((status, _)) => Err(format!("{} answers {status}", host.name)),
        Err(_) => Err(format!("{} can't be reached", host.name)),
    }
}
