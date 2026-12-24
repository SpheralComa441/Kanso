//! Putting the PC to sleep, restarting it and shutting it down, from the menu of Big Picture.
//!
//! Three things and no others, named by [`PowerAction`]: nothing that arrives from the interface
//! becomes a command to run. Windows is asked as the Start menu asks it: open programs can object,
//! and are never closed by force, so that work not saved is not lost for a button pressed from the
//! sofa.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerAction {
    Sleep,
    Restart,
    ShutDown,
}

/// What this PC can do, in the order of the menu. Nothing where Kanso cannot ask.
pub fn available() -> Vec<PowerAction> {
    #[cfg(windows)]
    {
        offered(windows::can_sleep())
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Every PC restarts and shuts down; not all of them can sleep.
#[cfg_attr(not(windows), allow(dead_code))]
fn offered(can_sleep: bool) -> Vec<PowerAction> {
    let mut actions = Vec::new();
    if can_sleep {
        actions.push(PowerAction::Sleep);
    }
    actions.extend([PowerAction::Restart, PowerAction::ShutDown]);
    actions
}

/// Asks Windows for `action`. `Ok` means that it was accepted, not that it has happened: a
/// program with something to save may still hold it up.
pub fn perform(action: PowerAction) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::perform(action).map_err(|error| error.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = action;
        Err("not available on this system".to_string())
    }
}

#[cfg(windows)]
mod windows {
    use super::PowerAction;
    use std::io::{Error, Result};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, ERROR_SUCCESS, HANDLE};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Power::{GetPwrCapabilities, SetSuspendState, SYSTEM_POWER_CAPABILITIES};
    use windows_sys::Win32::System::Shutdown::{
        ExitWindowsEx, EWX_HYBRID_SHUTDOWN, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED,
        SHTDN_REASON_MAJOR_OTHER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND};

    /// Every window at the top of the desktop.
    const HWND_BROADCAST: isize = 0xffff;
    /// For `SC_MONITORPOWER`: the screen goes off.
    const SCREEN_OFF: isize = 2;

    fn capabilities() -> Option<SYSTEM_POWER_CAPABILITIES> {
        // SAFETY: a plain structure of numbers, for which zero is a value; Windows fills it in.
        let mut found: SYSTEM_POWER_CAPABILITIES = unsafe { std::mem::zeroed() };
        // SAFETY: `found` is valid for writing for the whole call.
        (unsafe { GetPwrCapabilities(&mut found) } != 0).then_some(found)
    }

    /// Goes to sleep by staying on at very low power ("Modern Standby"), as tablets and most
    /// recent laptops do.
    fn has_modern_standby(found: &SYSTEM_POWER_CAPABILITIES) -> bool {
        found.AoAc != 0
    }

    pub(super) fn can_sleep() -> bool {
        capabilities().is_some_and(|found| {
            has_modern_standby(&found) || found.SystemS1 != 0 || found.SystemS2 != 0 || found.SystemS3 != 0
        })
    }

    /// Closes the token when it goes out of scope.
    struct Token(HANDLE);
    impl Drop for Token {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by `allow` and is closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Switches on the right to shut down, which every user has and every program starts without.
    fn allow() -> Result<()> {
        // SAFETY: every pointer is to a value that lives for the whole call; the token is closed
        // by its guard.
        unsafe {
            let mut handle: HANDLE = 0;
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut handle) == 0 {
                return Err(Error::last_os_error());
            }
            let token = Token(handle);
            let mut wanted: TOKEN_PRIVILEGES = std::mem::zeroed();
            wanted.PrivilegeCount = 1;
            wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            if LookupPrivilegeValueW(null(), SE_SHUTDOWN_NAME, &mut wanted.Privileges[0].Luid) == 0 {
                return Err(Error::last_os_error());
            }
            SetLastError(ERROR_SUCCESS);
            // It says yes also when it could not give the right: the last error tells
            if AdjustTokenPrivileges(token.0, 0, &wanted, 0, null_mut(), null_mut()) == 0
                || GetLastError() != ERROR_SUCCESS
            {
                return Err(Error::last_os_error());
            }
        }
        Ok(())
    }

    pub(super) fn perform(action: PowerAction) -> Result<()> {
        allow()?;
        match action {
            PowerAction::Sleep => sleep(),
            PowerAction::Restart => exit(EWX_REBOOT),
            // "Hybrid" is the fast startup of the Start menu, where the user has it on
            PowerAction::ShutDown => exit(EWX_SHUTDOWN | EWX_POWEROFF | EWX_HYBRID_SHUTDOWN),
        }
    }

    fn exit(how: u32) -> Result<()> {
        // SAFETY: takes two numbers.
        if unsafe { ExitWindowsEx(how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) } == 0 {
            return Err(Error::last_os_error());
        }
        Ok(())
    }

    fn sleep() -> Result<()> {
        // SAFETY: takes three flags: not hibernation, and what wakes the PC up stays on.
        if unsafe { SetSuspendState(0, 0, 0) } != 0 {
            return Ok(());
        }
        let refused = Error::last_os_error();
        // Modern Standby is not one of the states that call is about: there it is the screen
        // going off that puts the PC to sleep
        if capabilities().is_some_and(|found| has_modern_standby(&found)) {
            // SAFETY: a message without pointers, left in the queue of the windows.
            if unsafe { PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, SCREEN_OFF) } != 0 {
                return Ok(());
            }
        }
        Err(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_can_ask_for_three_things_and_no_others() {
        for (name, action) in [
            ("\"sleep\"", PowerAction::Sleep),
            ("\"restart\"", PowerAction::Restart),
            ("\"shutDown\"", PowerAction::ShutDown),
        ] {
            assert_eq!(serde_json::from_str::<PowerAction>(name).unwrap(), action);
            assert_eq!(serde_json::to_string(&action).unwrap(), name);
        }
        for name in ["\"hibernate\"", "\"shutdown /r\"", "\"ShutDown\"", "\"\"", "1", "null"] {
            assert!(serde_json::from_str::<PowerAction>(name).is_err(), "{name}");
        }
    }

    #[test]
    fn sleep_is_offered_only_where_the_pc_can() {
        assert_eq!(offered(true), [PowerAction::Sleep, PowerAction::Restart, PowerAction::ShutDown]);
        assert_eq!(offered(false), [PowerAction::Restart, PowerAction::ShutDown]);
    }

    /// Asking what the PC can do changes nothing: it is safe on the machine of whoever runs it.
    #[cfg(windows)]
    #[test]
    fn every_pc_restarts_and_shuts_down() {
        let actions = available();
        assert!(actions.contains(&PowerAction::Restart) && actions.contains(&PowerAction::ShutDown));
    }
}
