//! What changes between the systems Kanso ships for, in one place.
//!
//! The rules that differ between Windows and macOS (which stores have a client there, what a
//! game's program looks like) take the system as a value, an [`Os`], instead of being compiled
//! for one only: this way the tests of both run on either. `cfg` is left to the code that talks
//! to the system itself.

use crate::config::SCANNABLE_PLATFORMS;
use serde::Serialize;

/// A system Kanso runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    MacOs,
    /// Where Kanso is built and tested but not published: it follows the rules of Windows.
    Other,
}

impl Os {
    /// The system this build is for.
    pub const HERE: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Other
    };

    pub fn is_mac(self) -> bool {
        self == Os::MacOs
    }
}

/// The scanners of the stores whose client was never made for the Mac: there is nothing to read
/// there. The ids stay valid in the settings, which travel between a PC and a Mac in a backup.
const WITHOUT_A_MAC_CLIENT: [&str; 5] = ["ubisoft", "xbox", "amazon", "rockstar", "hoyoplay"];

/// Whether the scanner `id` (one of [`SCANNABLE_PLATFORMS`]) can find anything on `os`.
pub fn has_scanner(os: Os, id: &str) -> bool {
    !(os.is_mac() && WITHOUT_A_MAC_CLIENT.iter().any(|missing| missing.eq_ignore_ascii_case(id)))
}

/// What the interface may offer on this system. It asks once, at startup, instead of guessing:
/// what is missing here is not shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformFeatures {
    pub os: Os,
    /// The scanners that can find something, in the order of [`SCANNABLE_PLATFORMS`].
    pub scanners: Vec<&'static str>,
    /// NVIDIA's DLSS libraries are files of Windows games.
    pub dlss: bool,
    /// The Guide button of the controllers, which macOS keeps for itself.
    pub guide_button: bool,
    /// The PC Game Pass catalog: its games run through the Xbox app of Windows.
    pub game_pass: bool,
    /// The country the user lives in, as two letters, for the prices of the stores: the web view of
    /// a Mac tells the language alone. `None` where the one there tells both.
    pub region: Option<String>,
}

pub fn features(os: Os) -> PlatformFeatures {
    PlatformFeatures {
        os,
        scanners: SCANNABLE_PLATFORMS.into_iter().filter(|id| has_scanner(os, id)).collect(),
        dlss: !os.is_mac(),
        guide_button: !os.is_mac(),
        game_pass: !os.is_mac(),
        region: if os == Os::HERE { region() } else { None },
    }
}

/// The region chosen in the settings of the Mac, whatever its language.
#[cfg(target_os = "macos")]
fn region() -> Option<String> {
    let code = objc2_foundation::NSLocale::currentLocale().regionCode()?.to_string();
    two_letters(&code)
}

#[cfg(not(target_os = "macos"))]
fn region() -> Option<String> {
    None
}

/// A region may also be a number (419, Latin America), which is no country to have prices for.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn two_letters(code: &str) -> Option<String> {
    (code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic())).then(|| code.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_offers_everything() {
        let windows = features(Os::Windows);
        assert_eq!(windows.scanners, SCANNABLE_PLATFORMS);
        assert!(windows.dlss && windows.guide_button && windows.game_pass);
        // The interface asks the web view, as it always did
        assert_eq!(windows.region, None);
    }

    #[test]
    fn a_mac_offers_only_the_stores_that_have_a_client_there() {
        let mac = features(Os::MacOs);
        assert_eq!(
            mac.scanners,
            ["steam", "epic", "gog", "ea", "Battle.net", "riot", "emulators", "customFolders", "customExecutables"]
        );
        assert!(!mac.dlss && !mac.guide_button && !mac.game_pass);
    }

    #[test]
    fn every_store_without_a_mac_client_is_a_known_scanner() {
        for id in WITHOUT_A_MAC_CLIENT {
            assert!(SCANNABLE_PLATFORMS.contains(&id), "{id}");
        }
    }

    #[test]
    fn the_interface_reads_the_names_it_expects() {
        let json = serde_json::to_value(features(Os::MacOs)).unwrap();
        assert_eq!(json["os"], "macos");
        assert_eq!(json["guideButton"], false);
        assert_eq!(json["gamePass"], false);
        assert_eq!(serde_json::to_value(Os::Windows).unwrap(), "windows");
        let windows = serde_json::to_value(features(Os::Windows)).unwrap();
        assert!(windows.as_object().unwrap().contains_key("region") && windows["region"].is_null());
    }

    #[test]
    fn a_region_is_a_country_or_nothing() {
        assert_eq!(two_letters("IT").as_deref(), Some("IT"));
        assert_eq!(two_letters("gb").as_deref(), Some("GB"));
        for code in ["", "419", "I", "ITA", "\u{e9}"] {
            assert_eq!(two_letters(code), None, "{code}");
        }
        // Whatever this computer is set to
        assert!(features(Os::HERE).region.is_none_or(|region| region.len() == 2 && cfg!(target_os = "macos")));
    }

    /// What macOS draws in Kanso (the window to choose a file, some items of the menus) is in one of
    /// the languages the app says it has.
    #[test]
    fn a_mac_knows_the_languages_of_kanso() {
        let info = plist::Value::from_reader(std::io::Cursor::new(include_bytes!("../../../Info.plist"))).unwrap();
        let languages = info.as_dictionary().unwrap().get("CFBundleLocalizations").and_then(plist::Value::as_array);
        let languages: Vec<&str> = languages.expect("languages").iter().filter_map(plist::Value::as_string).collect();
        assert_eq!(languages.len(), crate::i18n::Lang::ALL.len());
        for lang in crate::i18n::Lang::ALL {
            assert!(languages.contains(&lang.code()), "{}", lang.code());
        }
    }

    /// macOS shows these when something Kanso does, or a program it started, asks for the first
    /// time; without one, it refuses or ends the program instead of asking.
    #[test]
    fn a_mac_can_say_why_kanso_asks_for_what_it_asks() {
        let read = |bytes: &[u8]| plist::Value::from_reader(std::io::Cursor::new(bytes.to_vec())).unwrap();
        let info = read(include_bytes!("../../../Info.plist"));
        let mut reasons = info.as_dictionary().unwrap().clone();
        reasons.remove("CFBundleLocalizations");
        for (key, reason) in &reasons {
            assert!(key.starts_with("NS") && key.ends_with("UsageDescription"), "{key}");
            let reason = reason.as_string().unwrap();
            assert!(reason.contains("Kanso") && reason.ends_with('.'), "{reason}");
        }
        // Each in every language: English is the one of Info.plist itself
        let translations = [
            read(include_bytes!("../../../mac-reasons/it.lproj/InfoPlist.strings")),
            read(include_bytes!("../../../mac-reasons/es.lproj/InfoPlist.strings")),
            read(include_bytes!("../../../mac-reasons/ru.lproj/InfoPlist.strings")),
        ];
        for translated in &translations {
            let translated = translated.as_dictionary().unwrap();
            assert_eq!(translated.len(), reasons.len());
            for (key, reason) in &reasons {
                let text = &translated[key];
                assert!(text != reason && text.as_string().unwrap().contains("Kanso"), "{key}");
            }
        }
        let config = include_str!("../../../tauri.macos.conf.json");
        for language in ["it", "es", "ru"] {
            assert!(config.contains(&format!("./mac-reasons/{language}.lproj/InfoPlist.strings")), "{language}");
        }
        let folders = ["DocumentsFolder", "DesktopFolder", "DownloadsFolder", "RemovableVolumes", "NetworkVolumes"];
        for what in ["AppleEvents", "Microphone", "Camera"].iter().chain(&folders) {
            assert!(reasons.contains_key(&format!("NS{what}UsageDescription")), "{what}");
        }

        // What the hardened runtime refuses, without asking the user, to an app that does not declare
        // it: the restart from Big Picture, and the microphone and the camera of the emulators, which
        // macOS counts as Kanso. Nothing that weakens it: plugins run in an interpreter, and the
        // WebKit of the system runs the scripts of the pages in a process of its own.
        let entitlements = read(include_bytes!("../../../Entitlements.plist"));
        let mut declared: Vec<&str> = entitlements.as_dictionary().unwrap().keys().map(String::as_str).collect();
        declared.sort_unstable();
        assert_eq!(
            declared,
            [
                "com.apple.security.automation.apple-events",
                "com.apple.security.device.audio-input",
                "com.apple.security.device.camera",
            ]
        );
    }
}
