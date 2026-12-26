//! The weather on Home, for the place that was chosen in the settings. Open-Meteo answers in JSON,
//! which pages/home.js and pages/settings.js read.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use url::Url;

use crate::system;

/// How old a forecast gets before it is fetched again, and before it is not shown any more.
const RENEW: Duration = Duration::from_secs(15 * 60);
const LASTS: Duration = Duration::from_secs(60 * 60);
/// How long to wait after it could not be fetched.
const RETRY: Duration = Duration::from_secs(60);

type Found = Result<String, String>;

#[derive(Default)]
struct State {
    /// What the rest is about, see [`check`].
    place: String,
    forecast: Option<(Instant, String)>,
    /// When it was last asked for, and whether the answer is still on its way.
    tried: Option<Instant>,
    loading: bool,
    /// What places are being looked for, and those that were found.
    search: Option<(String, Option<Found>)>,
}

#[derive(Clone, Default)]
pub struct Weather(Arc<Mutex<State>>);

/// What to keep for a place: the latitude, longitude and name with commas in between, or nothing.
pub fn check(place: &str) -> Option<String> {
    if place.is_empty() {
        return Some(String::new());
    }
    let (latitude, longitude, name) = parts(place)?;
    let name = name.trim();
    let named = !name.is_empty() && name.len() <= 200 && !name.contains(char::is_control);
    // Two digits are about a kilometer, which is all a forecast needs to know.
    named.then(|| format!("{latitude:.2},{longitude:.2},{name}"))
}

fn parts(place: &str) -> Option<(f64, f64, &str)> {
    let mut parts = place.splitn(3, ',');
    let mut number = |most: f64| {
        let number: f64 = parts.next()?.trim().parse().ok()?;
        (number.abs() <= most).then_some(number)
    };
    let (latitude, longitude) = (number(90.0)?, number(180.0)?);
    Some((latitude, longitude, parts.next()?))
}

impl Weather {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The forecast for a place, if there is one, and whether a newer one is on its way.
    pub fn now(&self, place: &str) -> (Option<String>, bool) {
        let mut state = self.state();
        if state.place != place {
            *state = State {
                place: place.into(),
                search: state.search.take(),
                ..Default::default()
            };
        }
        let Some((latitude, longitude, _)) = parts(place) else {
            return (None, false);
        };
        let age = state.forecast.as_ref().map(|(time, _)| time.elapsed());
        let waits = state.tried.is_some_and(|time| time.elapsed() < RETRY);
        if age.is_none_or(|age| age >= RENEW) && !waits {
            state.tried = Some(Instant::now());
            state.loading = true;
            let (own, place) = (self.clone(), place.to_string());
            thread::spawn(move || {
                let found = fetch(
                    "https://api.open-meteo.com/v1/forecast",
                    &[
                        ("latitude", &latitude.to_string()),
                        ("longitude", &longitude.to_string()),
                        ("current", "temperature_2m,weather_code,is_day"),
                    ],
                );
                let mut state = own.state();
                if state.place != place {
                    return;
                }
                state.loading = false;
                match found {
                    Ok(text) => state.forecast = Some((Instant::now(), text)),
                    Err(error) => eprintln!("no weather: {error}"),
                }
            });
        }
        let current = state.forecast.as_ref().filter(|_| age < Some(LASTS));
        let text = current.map(|(_, text)| text.clone());
        (text, state.loading)
    }

    /// Looks for places with this name. `None` until the answer is there.
    pub fn search(&self, name: &str) -> Option<Found> {
        let mut state = self.state();
        if let Some((_, found)) = state.search.as_mut().filter(|(text, _)| text == name) {
            let found = found.take()?;
            // Asking again looks again.
            state.search = None;
            return Some(found);
        }
        state.search = Some((name.into(), None));
        let (own, name) = (self.clone(), name.to_string());
        thread::spawn(move || {
            let found = fetch(
                "https://geocoding-api.open-meteo.com/v1/search",
                &[("name", &name), ("count", "6"), ("language", "en")],
            );
            let mut state = own.state();
            if let Some((_, waiting)) = state.search.as_mut().filter(|(text, _)| *text == name) {
                *waiting = Some(found);
            }
        });
        None
    }
}

fn fetch(url: &str, fields: &[(&str, &str)]) -> Found {
    let url = Url::parse_with_params(url, fields).map_err(|error| error.to_string())?;
    let data = system::download(url.as_str()).map_err(|error| error.message())?;
    String::from_utf8(data).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_places() {
        let berlin = check("52.52437, 13.41053,Berlin, Germany");
        assert_eq!(berlin.as_deref(), Some("52.52,13.41,Berlin, Germany"));
        assert_eq!(
            check("-0.18,-78.47,Quito").as_deref(),
            Some("-0.18,-78.47,Quito")
        );
        assert_eq!(check("").as_deref(), Some(""));
        for wrong in [
            "Berlin", "91,0,x", "0,181,x", "NaN,0,x", "1,2", "1,2, ", "1,2,a\nb",
        ] {
            assert_eq!(check(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn old_forecasts_go() {
        let weather = Weather::default();
        assert_eq!(weather.now(""), (None, false), "asks nobody");
        let place = "1.00,2.00,Somewhere";
        // As if it was just asked for, so that no request is made.
        let mut state = weather.state();
        state.place = place.into();
        state.tried = Some(Instant::now());
        state.loading = true;
        let Some(before) = Instant::now().checked_sub(RENEW) else {
            return;
        };
        state.forecast = Some((before, "{}".into()));
        drop(state);
        assert_eq!(weather.now(place), (Some("{}".into()), true));
        if let Some(before) = Instant::now().checked_sub(LASTS) {
            weather.state().forecast = Some((before, "{}".into()));
            assert_eq!(weather.now(place), (None, true));
        }
        weather.now("");
        assert!(weather.state().forecast.is_none(), "another place");
    }
}
