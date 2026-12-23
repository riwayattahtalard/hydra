//! Dev-OS fork: the look back at a month or a year (`GET /profile/bilan` of
//! the own server), kept while the app runs. Both modes draw it with
//! bilan_face.rs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::App;
use serde::Deserialize;

use crate::marelle::{french, say};

/// A bilan of a period still running is asked again after this.
const FRESH_SECS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub year: i32,
    /// 1 to 12, or 0 for the whole year.
    pub month: u32,
}

const MONTHS: [(&str, &str); 12] = [
    ("January", "janvier"),
    ("February", "février"),
    ("March", "mars"),
    ("April", "avril"),
    ("May", "mai"),
    ("June", "juin"),
    ("July", "juillet"),
    ("August", "août"),
    ("September", "septembre"),
    ("October", "octobre"),
    ("November", "novembre"),
    ("December", "décembre"),
];

pub fn month_name(month: u32) -> &'static str {
    let (en, fr) = MONTHS[(month.clamp(1, 12) - 1) as usize];
    say(en, fr)
}

impl Period {
    /// This year, or this month.
    pub fn current(monthly: bool) -> Self {
        use chrono::Datelike;
        let now = chrono::Utc::now();
        Period {
            year: now.year(),
            month: if monthly { now.month() } else { 0 },
        }
    }

    /// The same period, `by` steps away.
    pub fn step(self, by: i32) -> Self {
        if self.month == 0 {
            return Period {
                year: self.year + by,
                month: 0,
            };
        }
        let months = self.year * 12 + self.month as i32 - 1 + by;
        Period {
            year: months.div_euclid(12),
            month: months.rem_euclid(12) as u32 + 1,
        }
    }

    /// The year of a month, or the last month played of a year.
    pub fn switch(self) -> Self {
        if self.month > 0 {
            return Period {
                year: self.year,
                month: 0,
            };
        }
        let now = Period::current(true);
        Period {
            year: self.year,
            month: if self.year == now.year { now.month } else { 12 },
        }
    }

    fn key(self) -> i32 {
        self.year * 100 + self.month as i32
    }

    pub fn has_next(self) -> bool {
        self.key() < Period::current(self.month > 0).key()
    }

    /// Something was played before it (`first`: the first day, `YYYY-MM-DD`).
    pub fn has_previous(self, first: Option<&str>) -> bool {
        let Some(first) = first else {
            return false;
        };
        let year = first.get(..4).and_then(|y| y.parse::<i32>().ok());
        let month = first.get(5..7).and_then(|m| m.parse::<i32>().ok());
        match (year, month) {
            (Some(year), Some(month)) => {
                self.key() > year * 100 + if self.month > 0 { month } else { 0 }
            }
            _ => false,
        }
    }

    pub fn title(self) -> String {
        let of = |rest: String| format!("{} {rest}", say("Look back at", "Bilan"));
        if self.month == 0 {
            return of(if french() {
                format!("de {}", self.year)
            } else {
                self.year.to_string()
            });
        }
        let name = month_name(self.month);
        of(if !french() {
            format!("{name} {}", self.year)
        } else if name.starts_with(['a', 'o']) {
            format!("d’{name} {}", self.year)
        } else {
            format!("de {name} {}", self.year)
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanGame {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub cover_image_url: Option<String>,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub days: u32,
}

impl BilanGame {
    pub fn path(&self) -> String {
        format!(
            "/game/{}/{}?title={}",
            self.shop,
            self.object_id,
            crate::nav::encode(&self.title)
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct LongestDay {
    pub day: String,
    pub seconds: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    pub first_day: Option<String>,
    pub seconds: f64,
    pub days: u32,
    pub games: u32,
    pub streak: u32,
    pub achievements: u32,
    pub longest_day: Option<LongestDay>,
    /// Seconds a day (a month) or a month (a year)
    pub bars: Vec<f64>,
    pub top: Vec<BilanGame>,
    pub finished: Vec<BilanGame>,
}

#[derive(Clone)]
pub enum Load {
    Loading,
    Ready(Rc<Bilan>),
    /// Why there is none, in words.
    Missing(&'static str),
}

thread_local! {
    static KEPT: RefCell<HashMap<Period, (Load, Instant)>> = RefCell::new(HashMap::new());
}

/// Another account signed in, or another server was picked.
pub fn forget() {
    KEPT.with(|k| k.borrow_mut().clear());
}

/// What is known of `period`; asks the server the first time.
pub fn get(period: Period, _cx: &mut App) -> Load {
    if let Some(sample) = sample(period) {
        return Load::Ready(Rc::new(sample));
    }
    if !crate::app::api().is_logged_in() {
        return Load::Missing(say(
            "Sign in to keep count of what you play.",
            "Connectez-vous pour garder le compte de ce que vous jouez.",
        ));
    }
    let known = KEPT.with(|k| k.borrow().get(&period).cloned());
    if let Some((load, at)) = known {
        let running = !period.has_next();
        let stale = match &load {
            Load::Loading => false,
            Load::Ready(_) => running && at.elapsed().as_secs() > FRESH_SECS,
            Load::Missing(_) => at.elapsed().as_secs() > FRESH_SECS,
        };
        if !stale {
            return load;
        }
        // shown while the new one comes
        KEPT.with(|k| {
            k.borrow_mut()
                .insert(period, (load.clone(), Instant::now()))
        });
        ask(period);
        return load;
    }
    KEPT.with(|k| {
        k.borrow_mut()
            .insert(period, (Load::Loading, Instant::now()))
    });
    ask(period);
    Load::Loading
}

fn ask(period: Period) {
    let api = crate::app::api();
    let generation = api.auth_generation();
    let query = [
        ("year", period.year.to_string()),
        ("month", period.month.to_string()),
    ];
    crate::ui_thread::spawn(
        "bilan",
        move || {
            api.get(
                "/profile/bilan",
                &query,
                hydra_core::api::Options::default(),
            )
            .map_err(|error| {
                log::info!("[bilan] {error}");
                matches!(error, hydra_core::api::ApiError::Status { status: 404, .. })
            })
            .and_then(|body| {
                serde_json::from_value::<Bilan>(body).map_err(|error| {
                    log::error!("[bilan] {error}");
                    false
                })
            })
        },
        move |answer, cx| {
            if crate::app::api().auth_generation() != generation {
                forget();
                return;
            }
            let load = match answer {
                Ok(bilan) => Load::Ready(Rc::new(bilan)),
                Err(true) => Load::Missing(say(
                    "This needs your own server, up to date: Settings > General > My server.",
                    "Il faut votre propre serveur, à jour : Réglages > Général > Mon serveur.",
                )),
                Err(false) => Load::Missing(say(
                    "The server didn’t answer. Try again in a minute.",
                    "Le serveur n’a pas répondu. Réessayez dans une minute.",
                )),
            };
            KEPT.with(|k| k.borrow_mut().insert(period, (load, Instant::now())));
            cx.refresh_windows();
        },
    );
}

/// `HYDRA_DEV_BILAN=1`: made-up figures, for captures.
fn sample(period: Period) -> Option<Bilan> {
    std::env::var_os("HYDRA_DEV_BILAN")?;
    let bars: Vec<f64> = (0..if period.month > 0 { 31 } else { 12 })
        .map(|i| {
            f64::from((i * 7919 + period.year + 3) % 17)
                * if period.month > 0 { 900. } else { 9000. }
        })
        .collect();
    let game = |id: &str, title: &str, hours: f64, days: u32| BilanGame {
        shop: "steam".into(),
        object_id: id.into(),
        title: title.into(),
        cover_image_url: crate::marelle::steam_cover("steam", id),
        seconds: hours * 3600.,
        days,
    };
    Some(Bilan {
        first_day: Some("2025-02-03".into()),
        seconds: bars.iter().sum(),
        days: 143,
        games: 12,
        streak: 9,
        achievements: 87,
        longest_day: Some(LongestDay {
            day: "2026-08-15".into(),
            seconds: 27_000.,
        }),
        bars,
        top: vec![
            game("1245620", "ELDEN RING", 86., 41),
            game("1174180", "Red Dead Redemption 2", 41., 22),
            game("1145360", "Hades", 31., 19),
            game("1086940", "Baldur's Gate 3", 19., 8),
            game("413150", "Stardew Valley", 12., 11),
            game("504230", "Celeste", 8., 5),
        ],
        finished: vec![
            game("1145360", "Hades", 0., 0),
            game("504230", "Celeste", 0., 0),
            game("620", "Portal 2", 0., 0),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::Period;

    #[test]
    fn periods_step_over_the_years() {
        let january = Period {
            year: 2026,
            month: 1,
        };
        assert_eq!(
            january.step(-1),
            Period {
                year: 2025,
                month: 12
            }
        );
        assert_eq!(january.step(-1).step(1), january);
        assert!(january.has_previous(Some("2025-12-31")));
        assert!(!january.has_previous(Some("2026-01-04")));
        let year = Period {
            year: 2026,
            month: 0,
        };
        assert!(!year.has_previous(Some("2026-01-04")));
        assert!(year.has_previous(Some("2025-01-04")));
        assert!(!year.has_previous(None));
        assert_eq!(year.step(-2).year, 2024);
    }
}
