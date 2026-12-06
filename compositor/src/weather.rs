//! The weather on the road is the weather outside, if the user says where: "weather Tartu" in
//! the drive line ("weather off" forgets it). Only that place's name, then its rounded position,
//! goes to open-meteo.com (no account), every half hour and only while the road is being seen.

use std::{
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sky {
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
}

#[derive(Clone, Default)]
pub struct Weather {
    sky: Arc<Mutex<Option<Sky>>>,
    /// what to tell the user about the place they named
    news: Arc<Mutex<Option<String>>>,
    busy: Arc<AtomicBool>,
    asked: Option<Instant>,
    place: Arc<Mutex<Option<(String, f32, f32, String)>>>,
}

const EVERY: Duration = Duration::from_secs(30 * 60);

fn get(url: &str, query: &[(&str, &str)]) -> Option<serde_json::Value> {
    let mut c = Command::new("curl");
    c.args(["-sS", "--max-time", "12", "--proto", "=https", "-A", "Glyde", "-G", url]);
    for (k, v) in query {
        c.arg("--data-urlencode").arg(format!("{k}={v}"));
    }
    let out = c.stderr(std::process::Stdio::null()).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// WMO weather codes.
pub fn sky(code: i64) -> Sky {
    let (rain, snow, fog) = match code {
        45 | 48 => (0.0, 0.0, 0.85),
        51 | 53 | 56 => (0.30, 0.0, 0.10),
        55 | 57 => (0.45, 0.0, 0.15),
        61 | 66 | 80 => (0.50, 0.0, 0.10),
        63 | 81 => (0.75, 0.0, 0.15),
        65 | 67 | 82 | 95..=99 => (1.0, 0.0, 0.25),
        71 | 77 | 85 => (0.0, 0.40, 0.10),
        73 => (0.0, 0.70, 0.20),
        75 | 86 => (0.0, 1.0, 0.35),
        _ => (0.0, 0.0, 0.0),
    };
    Sky { rain, snow, fog }
}

pub fn words(code: i64) -> &'static str {
    match code {
        0 => "clear",
        1 | 2 => "partly cloudy",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "thunderstorm",
        _ => "clear",
    }
}

impl Weather {
    /// The road is being drawn: the sky as last heard, asking again when it is old.
    pub fn now(&mut self, city: &str) -> Sky {
        if city.is_empty() {
            return Sky::default();
        }
        let due = self.asked.is_none_or(|t| t.elapsed() > EVERY);
        if due && !self.busy.swap(true, Relaxed) {
            self.asked = Some(Instant::now());
            let (me, city) = (self.clone(), city.to_string());
            std::thread::spawn(move || {
                me.ask(&city);
                me.busy.store(false, Relaxed);
            });
        }
        self.sky.lock().ok().and_then(|s| *s).unwrap_or_default()
    }

    /// Another place: ask at once, and say what was found.
    pub fn changed(&mut self) {
        self.asked = None;
        if let Ok(mut s) = self.sky.lock() {
            *s = None;
        }
    }

    pub fn news(&self) -> Option<String> {
        self.news.lock().ok()?.take()
    }

    fn tell(&self, s: String) {
        if let Ok(mut n) = self.news.lock() {
            *n = Some(s);
        }
    }

    fn ask(&self, city: &str) {
        let known = self.place.lock().ok().and_then(|p| p.clone()).filter(|p| p.0 == city);
        let first = known.is_none();
        let place = known.or_else(|| {
            let v = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", city), ("count", "1")])?;
            let r = v["results"].get(0)?;
            let name = match r["country"].as_str() {
                Some(c) => format!("{}, {c}", r["name"].as_str()?),
                None => r["name"].as_str()?.to_string(),
            };
            Some((city.to_string(), r["latitude"].as_f64()? as f32, r["longitude"].as_f64()? as f32, name))
        });
        let Some(place) = place else {
            return self.tell(format!("Weather: no answer for \u{201c}{city}\u{201d}"));
        };
        let (lat, lon) = (format!("{:.1}", place.1), format!("{:.1}", place.2));
        let code = get("https://api.open-meteo.com/v1/forecast", &[("latitude", &lat), ("longitude", &lon), ("current", "weather_code")])
            .and_then(|v| v["current"]["weather_code"].as_i64());
        let Some(code) = code else {
            return self.tell("Weather: no answer".into());
        };
        tracing::info!("weather: {}", words(code));
        if let Ok(mut s) = self.sky.lock() {
            *s = Some(sky(code));
        }
        if first {
            self.tell(format!("Weather outside: {}, {}", place.3, words(code)));
        }
        if let Ok(mut p) = self.place.lock() {
            *p = Some(place);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes() {
        assert_eq!(super::sky(0), super::Sky::default());
        assert!(super::sky(65).rain > 0.9);
        assert!(super::sky(73).snow > 0.5);
        assert!(super::sky(45).fog > 0.5);
    }
}
