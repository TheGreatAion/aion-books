//! Following Windows' light or dark mode, or the evening hours. AionBooks keeps
//! its own paper colors, so it reads Windows' "app mode" setting directly.
use crate::app::App;
use crate::store::{number, text};
use chrono::Timelike;
use serde_json::Value;
use std::sync::atomic::Ordering;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

fn read_system_dark() -> bool {
    if let Ok(v) = std::env::var("AION_SYSTEM_DARK") {
        return v == "1"; // tests
    }
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|light| light == 0)
}

/// Is it evening, by the hours chosen for Dusk (which may run past midnight)?
pub fn evening_now(settings: &Value) -> bool {
    let from = number(&settings["duskFrom"]).unwrap_or(20.0);
    let to = number(&settings["duskTo"]).unwrap_or(7.0);
    is_evening(chrono::Local::now().hour() as f64, from, to)
}

fn is_evening(hour: f64, from: f64, to: f64) -> bool {
    if from > to {
        hour >= from || hour < to
    } else {
        hour >= from && hour < to
    }
}

/// Changes the paper if Windows' mode, or the hour, asks for another one.
pub fn check(app: &App) {
    let system_dark = read_system_dark();
    app.system_dark.store(system_dark, Ordering::SeqCst);
    let settings = {
        let mut store = app.store();
        let s = &mut store.data["settings"];
        let follow = s["followSystem"] == true;
        if !follow && s["duskEvening"] != true {
            return;
        }
        let dark = if follow { system_dark } else { evening_now(s) };
        let light = Some(text(s, "lightTheme")).filter(|t| !t.is_empty() && *t != "dusk").unwrap_or("linen");
        let want = if dark { "dusk" } else { light }.to_string();
        if s["theme"] == *want {
            return;
        }
        s["theme"] = want.into();
        s.clone()
    };
    app.save();
    app.emit("settings:changed", settings);
}

#[cfg(test)]
mod tests {
    use super::is_evening;

    #[test]
    fn the_evening_may_run_past_midnight() {
        for (hour, expected) in [(19.0, false), (20.0, true), (23.0, true), (3.0, true), (7.0, false)] {
            assert_eq!(is_evening(hour, 20.0, 7.0), expected, "{hour}");
        }
        assert!(is_evening(3.0, 1.0, 5.0) && !is_evening(6.0, 1.0, 5.0));
    }
}
