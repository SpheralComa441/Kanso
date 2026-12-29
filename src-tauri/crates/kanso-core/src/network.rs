//! How the PC is connected, for the top bar of Big Picture.
//!
//! Only what Windows shows in its own tray: by cable, by Wi-Fi, or not at all. Not the name of
//! the network nor how strong the signal is: Windows and macOS tie those to the permission to know
//! where the PC is, which Kanso has no business asking for.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Network {
    Wired,
    Wireless,
    /// Connected some other way: a phone, a VPN.
    Other,
    /// Not connected or, where the system says so (macOS does not), to a network that does not
    /// reach the internet.
    Offline,
}

/// The connection in use, or `None` where it cannot be told.
pub fn network() -> Option<Network> {
    #[cfg(windows)]
    {
        windows::network().ok()
    }
    #[cfg(target_os = "macos")]
    {
        Some(macos::network())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// What the kind of a network card says, by the numbers IANA gives them.
#[cfg_attr(not(windows), allow(dead_code))]
fn by_interface(kind: u32) -> Network {
    match kind {
        6 => Network::Wired,
        71 => Network::Wireless,
        _ => Network::Other,
    }
}

/// What the kind of a network card says, by the names macOS gives them. `None` for a card that is
/// not one of the Mac's: the way out of a VPN.
#[cfg(any(target_os = "macos", test))]
fn by_type(kind: Option<&str>) -> Network {
    match kind {
        Some("Ethernet") => Network::Wired,
        Some("IEEE80211") => Network::Wireless,
        _ => Network::Other,
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{by_type, Network};
    use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType, Type};
    use std::ffi::c_void;
    use std::ptr::{null, NonNull};

    #[link(name = "SystemConfiguration", kind = "framework")]
    extern "C" {
        fn SCDynamicStoreCopyValue(store: *const c_void, key: &CFString) -> Option<NonNull<CFType>>;
        fn SCNetworkInterfaceCopyAll() -> Option<NonNull<CFArray>>;
        fn SCNetworkInterfaceGetBSDName(interface: &CFType) -> Option<NonNull<CFString>>;
        fn SCNetworkInterfaceGetInterfaceType(interface: &CFType) -> Option<NonNull<CFString>>;
    }

    /// Takes charge of what a "Copy" function gave.
    fn copied<T: Type + ?Sized>(given: Option<NonNull<T>>) -> Option<CFRetained<T>> {
        // SAFETY: by the rules of Core Foundation it is the caller's to let go, once
        given.map(|given| unsafe { CFRetained::from_raw(given) })
    }

    /// The name of the card the traffic goes through by default.
    fn primary(protocol: &'static str) -> Option<String> {
        // SAFETY: no store is needed for one question; the key lives for the whole call
        let state = copied(unsafe { SCDynamicStoreCopyValue(null(), &CFString::from_static_str(protocol)) })?;
        let state = state.downcast::<CFDictionary>().ok()?;
        // SAFETY: what the system keeps there has strings for keys and objects for values
        let state: CFRetained<CFDictionary<CFString, CFType>> = unsafe { CFRetained::cast_unchecked(state) };
        let name = state.get(&CFString::from_static_str("PrimaryInterface"))?;
        name.downcast::<CFString>().ok().map(|name| name.to_string())
    }

    fn type_of(name: &str) -> Option<String> {
        // SAFETY: a question without arguments, whose answer is an array of objects
        let all = copied(unsafe { SCNetworkInterfaceCopyAll() })?;
        let all: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(all) };
        // SAFETY: questions about a member of the array, whose answers live as long as it does
        let one = all.iter().find(|one| unsafe {
            SCNetworkInterfaceGetBSDName(one).is_some_and(|given| given.as_ref().to_string() == name)
        })?;
        unsafe { SCNetworkInterfaceGetInterfaceType(&one).map(|kind| kind.as_ref().to_string()) }
    }

    pub(super) fn network() -> Network {
        let primary = primary("State:/Network/Global/IPv4").or_else(|| primary("State:/Network/Global/IPv6"));
        primary.map_or(Network::Offline, |name| by_type(type_of(&name).as_deref()))
    }
}

#[cfg(windows)]
mod windows {
    use super::{by_interface, Network};
    use ::windows::core::Result;
    use ::windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};

    pub(super) fn network() -> Result<Network> {
        let profile = match NetworkInformation::GetInternetConnectionProfile() {
            Ok(profile) => profile,
            // No error and no profile: nothing is connected
            Err(err) if err.code().is_ok() => return Ok(Network::Offline),
            Err(err) => return Err(err),
        };
        let level = profile.GetNetworkConnectivityLevel()?;
        if level == NetworkConnectivityLevel::None || level == NetworkConnectivityLevel::LocalAccess {
            return Ok(Network::Offline);
        }
        Ok(profile
            .NetworkAdapter()
            .and_then(|adapter| adapter.IanaInterfaceType())
            .map_or(Network::Other, by_interface))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_a_cable_or_wifi_or_something_else() {
        assert_eq!(by_interface(6), Network::Wired);
        assert_eq!(by_interface(71), Network::Wireless);
        // A modem for mobile networks, a tunnel, nothing known
        for kind in [243, 131, 0] {
            assert_eq!(by_interface(kind), Network::Other);
        }
    }

    #[test]
    fn a_card_of_a_mac_is_a_cable_or_wifi_or_something_else() {
        assert_eq!(by_type(Some("Ethernet")), Network::Wired);
        assert_eq!(by_type(Some("IEEE80211")), Network::Wireless);
        for kind in [Some("Bluetooth"), Some("PPP"), Some(""), None] {
            assert_eq!(by_type(kind), Network::Other);
        }
    }

    #[test]
    fn the_interface_gets_one_word() {
        let words = [Network::Wired, Network::Wireless, Network::Other, Network::Offline]
            .map(|one| serde_json::to_string(&one).unwrap());
        assert_eq!(words, ["\"wired\"", "\"wireless\"", "\"other\"", "\"offline\""]);
    }

    /// Whatever the machine is connected to, Windows and macOS have an answer.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_system_says_how_it_is_connected() {
        assert!(network().is_some());
    }
}
