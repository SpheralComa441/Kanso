//! How the PC is connected, for the top bar of Big Picture.
//!
//! Only what Windows shows in its own tray: by cable, by Wi-Fi, or not at all. Not the name of
//! the network nor how strong the signal is: Windows ties those to the permission to know where
//! the PC is, which Kanso has no business asking for.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Network {
    Wired,
    Wireless,
    /// Connected some other way: a phone, a VPN.
    Other,
    /// Not connected, or to a network that does not reach the internet.
    Offline,
}

/// The connection in use, or `None` where it cannot be told.
pub fn network() -> Option<Network> {
    #[cfg(windows)]
    {
        windows::network().ok()
    }
    #[cfg(not(windows))]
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
    fn the_interface_gets_one_word() {
        let words = [Network::Wired, Network::Wireless, Network::Other, Network::Offline]
            .map(|one| serde_json::to_string(&one).unwrap());
        assert_eq!(words, ["\"wired\"", "\"wireless\"", "\"other\"", "\"offline\""]);
    }

    /// Whatever the machine is connected to, Windows has an answer.
    #[cfg(windows)]
    #[test]
    fn windows_says_how_it_is_connected() {
        assert!(network().is_some());
    }
}
