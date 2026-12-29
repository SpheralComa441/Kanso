//! The battery of a Mac, for the top bar of Big Picture. On Windows the interface asks the web view
//! itself (`navigator.getBattery`), which the one of the Mac does not have.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    /// From 0 to 100.
    pub percent: u8,
    /// On the mains, also when it is full or macOS is holding the charge back: what
    /// `navigator.getBattery` says too, which calls charging whatever is not running down.
    pub charging: bool,
}

/// The battery the computer runs on, or `None` where there is none or nobody here to ask.
pub fn battery() -> Option<Battery> {
    #[cfg(target_os = "macos")]
    {
        macos::battery()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// What macOS says of a source of power, reduced to what matters here.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Default)]
struct Source {
    kind: String,
    is_present: bool,
    state: String,
    current: i64,
    max: i64,
}

/// The battery among the sources of power: not that of a UPS, nor the place of one taken out.
#[cfg(any(target_os = "macos", test))]
fn battery_in(sources: &[Source]) -> Option<Battery> {
    let source = sources.iter().find(|source| source.kind == "InternalBattery" && source.is_present && source.max > 0)?;
    Some(Battery {
        percent: (source.current.clamp(0, source.max) * 100 / source.max) as u8,
        charging: source.state != "Battery Power",
    })
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{battery_in, Battery, Source};
    use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_io_kit::{IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription};

    pub(super) fn battery() -> Option<Battery> {
        let info = IOPSCopyPowerSourcesInfo()?;
        // SAFETY: made of what the call before gave
        let list = unsafe { IOPSCopyPowerSourcesList(Some(&info)) }?;
        // SAFETY: an array of objects, as its documentation says
        let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
        let sources: Vec<Source> = list
            .iter()
            .filter_map(|source| {
                // SAFETY: a member of the list, with the information the list was made of
                let said = unsafe { IOPSGetPowerSourceDescription(Some(&info), Some(&source)) }?;
                Some(read(&said))
            })
            .collect();
        battery_in(&sources)
    }

    /// The names of the keys are those of `IOPSKeys.h`. What is not there stays empty.
    fn read(said: &CFDictionary) -> Source {
        // SAFETY: its keys are strings and its values objects
        let said: &CFDictionary<CFString, CFType> = unsafe { said.cast_unchecked() };
        let value = |key: &'static str| said.get(&CFString::from_static_str(key));
        let text = |key| value(key).and_then(|value| value.downcast::<CFString>().ok()).map(|text| text.to_string());
        let number = |key| value(key).and_then(|value| value.downcast::<CFNumber>().ok()).and_then(|number| number.as_i64());
        Source {
            kind: text("Type").unwrap_or_default(),
            is_present: value("Is Present")
                .and_then(|value| value.downcast::<CFBoolean>().ok())
                .is_some_and(|present| present.as_bool()),
            state: text("Power Source State").unwrap_or_default(),
            current: number("Current Capacity").unwrap_or_default(),
            max: number("Max Capacity").unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn internal(state: &str, current: i64, max: i64) -> Source {
        Source { kind: "InternalBattery".into(), is_present: true, state: state.into(), current, max }
    }

    #[test]
    fn a_battery_is_charging_whenever_it_is_not_running_down() {
        let read = |source| battery_in(&[source]).map(|battery| (battery.percent, battery.charging));
        assert_eq!(read(internal("Battery Power", 43, 100)), Some((43, false)));
        assert_eq!(read(internal("AC Power", 100, 100)), Some((100, true)));
        // An older Mac counts in milliampere-hours
        assert_eq!(read(internal("AC Power", 2500, 5000)), Some((50, true)));
        assert_eq!(read(internal("AC Power", 5100, 5000)), Some((100, true)));
    }

    #[test]
    fn a_mac_that_stays_on_a_desk_has_none() {
        assert_eq!(battery_in(&[]), None);
        let ups = Source { kind: "UPS".into(), ..internal("AC Power", 90, 100) };
        let taken_out = Source { is_present: false, ..internal("AC Power", 0, 100) };
        assert_eq!(battery_in(&[ups.clone(), taken_out]), None);
        assert_eq!(battery_in(&[internal("AC Power", 50, 0)]), None);
        // The one of a laptop is found behind a UPS
        assert_eq!(battery_in(&[ups, internal("AC Power", 80, 100)]).map(|battery| battery.percent), Some(80));
    }

    #[test]
    fn the_interface_reads_the_names_it_expects() {
        let json = serde_json::to_value(Battery { percent: 80, charging: true }).unwrap();
        assert_eq!(json, serde_json::json!({ "percent": 80, "charging": true }));
    }

    /// Whatever this computer has: asking is safe, and the answer makes sense.
    #[test]
    fn this_computer_can_be_asked() {
        assert!(battery().is_none_or(|battery| battery.percent <= 100 && cfg!(target_os = "macos")));
    }
}
