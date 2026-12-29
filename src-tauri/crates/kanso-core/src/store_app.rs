//! A deal's page in the store's own app, for the stores that have one on this PC.
//!
//! The deals know the page on the store's web site. Steam, the Epic Games Launcher, GOG Galaxy
//! and the Microsoft Store each answer to an address of their own that opens the same page
//! inside them; where the app is not installed, the page stays for the browser.

use crate::deals::is_allowed_store_url;
use url::Url;

/// The address that opens a deal's page in its store's app, when that app is installed.
pub fn installed_app_address(page: &str) -> Option<String> {
    app_address(page).filter(|address| address.split_once(':').is_some_and(|(scheme, _)| is_handled(scheme)))
}

/// The address that opens a store page in the store's app, installed or not. `None` for a page
/// that is not a game's, or of a shop without an app. Nothing of the page's address goes into
/// the new one but the game's own id or name, checked: a deal comes from remote JSON.
pub fn app_address(page: &str) -> Option<String> {
    if !is_allowed_store_url(page) {
        return None;
    }
    let url = Url::parse(page).ok()?;
    let parts: Vec<&str> = url.path_segments()?.filter(|part| !part.is_empty()).collect();
    match (url.host_str()?, parts.as_slice()) {
        ("store.steampowered.com", ["app", id, ..]) if is_number(id) => Some(format!("steam://store/{id}")),
        // The language comes before the game in Epic's and GOG's addresses; the apps have theirs
        ("store.epicgames.com", ["p", name] | [_, "p", name]) if is_name(name) => {
            Some(format!("com.epicgames.launcher://store/p/{name}"))
        }
        // Galaxy shows the store from `embed.gog.com`, and wants the page without `https://`
        ("www.gog.com", ["game", name] | [_, "game", name]) if is_name(name) => {
            Some(format!("goggalaxy://openStoreUrl/embed.gog.com/game/{name}"))
        }
        ("apps.microsoft.com", ["detail", id]) if id.chars().all(|c| c.is_ascii_alphanumeric()) => {
            Some(format!("ms-windows-store://pdp/?ProductId={}", id.to_ascii_uppercase()))
        }
        _ => None,
    }
}

fn is_number(part: &str) -> bool {
    part.bytes().all(|b| b.is_ascii_digit())
}

fn is_name(part: &str) -> bool {
    part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Whether an app on this PC answers to the addresses of `scheme`. An address nobody answers to
/// must not be opened: Windows would ask the user to look for an app.
pub fn is_handled(scheme: &str) -> bool {
    #[cfg(windows)]
    {
        windows::is_handled(scheme)
    }
    #[cfg(target_os = "macos")]
    {
        macos::is_handled(scheme)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = scheme;
        false
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    use std::path::Path;

    pub(super) fn is_handled(scheme: &str) -> bool {
        autoreleasepool(|_| {
            NSURL::URLWithString(&NSString::from_str(&format!("{scheme}://")))
                .and_then(|address| NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&address))
                .and_then(|app| app.path())
                // macOS may remember for a while an app that was thrown away
                .is_some_and(|app| Path::new(&app.to_string()).exists())
        })
    }
}

#[cfg(windows)]
mod windows {
    use std::path::Path;
    use windows_sys::Win32::UI::Shell::{
        AssocQueryStringW, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_APPID,
        ASSOCSTR_EXECUTABLE,
    };

    pub(super) fn is_handled(scheme: &str) -> bool {
        // An app of the Microsoft Store has an id and no program of its own to show; a launcher
        // has a program, which an uninstall that left its keys behind has taken away
        match associated(scheme, ASSOCSTR_EXECUTABLE) {
            Some(program) if Path::new(&program).is_absolute() => Path::new(&program).is_file(),
            _ => associated(scheme, ASSOCSTR_APPID).is_some(),
        }
    }

    /// What Windows has associated with a scheme, the user's own choice first.
    fn associated(scheme: &str, what: ASSOCSTR) -> Option<String> {
        let scheme: Vec<u16> = scheme.encode_utf16().chain(Some(0)).collect();
        let mut said = [0u16; 1024];
        let mut length = said.len() as u32;
        // Without "ignore unknown" a scheme nobody registered is answered with the program that
        // asks the user which app to use
        let result = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL | ASSOCF_INIT_IGNOREUNKNOWN,
                what,
                scheme.as_ptr(),
                std::ptr::null(),
                said.as_mut_ptr(),
                &mut length,
            )
        };
        if result != 0 {
            return None;
        }
        let end = said.iter().position(|c| *c == 0).unwrap_or(said.len());
        Some(String::from_utf16_lossy(&said[..end])).filter(|text| !text.trim().is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_store_opens_the_game_in_its_own_app() {
        for (page, address) in [
            ("https://store.steampowered.com/app/2406770/", "steam://store/2406770"),
            ("https://store.steampowered.com/app/620/Portal_2/", "steam://store/620"),
            ("https://store.epicgames.com/it/p/knightica-9a3e", "com.epicgames.launcher://store/p/knightica-9a3e"),
            ("https://store.epicgames.com/p/palworld-e691bb", "com.epicgames.launcher://store/p/palworld-e691bb"),
            ("https://www.gog.com/en/game/heroes_3", "goggalaxy://openStoreUrl/embed.gog.com/game/heroes_3"),
            ("https://www.gog.com/game/heroes_3", "goggalaxy://openStoreUrl/embed.gog.com/game/heroes_3"),
            (
                "https://apps.microsoft.com/detail/9p2n57mc619k?gl=IT&hl=it-IT",
                "ms-windows-store://pdp/?ProductId=9P2N57MC619K",
            ),
        ] {
            assert_eq!(app_address(page).as_deref(), Some(address), "{page}");
        }
    }

    #[test]
    fn anything_but_a_games_page_stays_in_the_browser() {
        for page in [
            // The other shops, through CheapShark, have no app
            "https://www.cheapshark.com/redirect?dealID=Zz9%3D",
            "https://store.steampowered.com/",
            "https://store.steampowered.com/sub/123/",
            "https://store.steampowered.com/app/1x/",
            "https://store.steampowered.com/app/%2e%2e/",
            "https://store.epicgames.com/it/bundles/some-bundle",
            "https://store.epicgames.com/it/p/a%20b",
            "https://store.epicgames.com/it/p/a/b",
            "https://www.gog.com/en/games",
            "https://www.gog.com/en/game/a%2Fb",
            "https://apps.microsoft.com/detail/9p2n%26x=1",
            "https://store.steampowered.com.evil.example/app/1/",
            "http://store.steampowered.com/app/1/",
            "steam://run/620",
        ] {
            assert_eq!(app_address(page), None, "{page}");
        }
    }

    #[test]
    fn a_scheme_nobody_registered_has_no_app() {
        assert!(!is_handled("kanso-test-nobody"));
        assert!(!is_handled("not a scheme"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_says_which_schemes_have_an_app() {
        assert!(is_handled("macappstore"), "the App Store, which every Mac has");
        assert!(!is_handled("ms-windows-store"), "the Microsoft Store stays in the browser");
    }

    /// An app that is there, one whose uninstall left the key behind, and one of Windows' own.
    #[cfg(windows)]
    #[test]
    fn windows_says_which_schemes_have_an_app() {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};

        let user = RegKey::predef(HKEY_CURRENT_USER);
        let register = |scheme: &str, program: &str| {
            let (key, _) = user.create_subkey(format!(r"Software\Classes\{scheme}")).unwrap();
            key.set_value("URL Protocol", &"").unwrap();
            let (command, _) = key.create_subkey(r"shell\open\command").unwrap();
            command.set_value("", &format!("\"{program}\" \"%1\"")).unwrap();
        };
        let here = format!("kanso-test-here-{}", std::process::id());
        let gone = format!("kanso-test-gone-{}", std::process::id());
        register(&here, &std::env::current_exe().unwrap().to_string_lossy());
        register(&gone, r"C:\kanso-test\no\such\launcher.exe");
        let found = (is_handled(&here), is_handled(&gone));
        for scheme in [&here, &gone] {
            user.delete_subkey_all(format!(r"Software\Classes\{scheme}")).unwrap();
        }
        assert_eq!(found, (true, false));
        assert!(is_handled("ms-settings"), "Windows' Settings, an app without a program of its own");
    }
}
