//! Putting the PC to sleep, restarting it and shutting it down, from the menu of Big Picture.
//!
//! Three things and no others, named by [`PowerAction`]: nothing that arrives from the interface
//! becomes a command to run. Windows is asked as the Start menu asks it: open programs can object,
//! and are never closed by force, so that work not saved is not lost for a button pressed from the
//! sofa. A Mac is asked for the same, without the question its own menu would ask first: Kanso has
//! already asked, and nobody could answer a window of macOS with a controller.

#[cfg(any(target_os = "macos", test))]
use crate::i18n::T;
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
    #[cfg(target_os = "macos")]
    {
        offered(macos::can_sleep())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Every PC restarts and shuts down; not all of them can sleep.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn offered(can_sleep: bool) -> Vec<PowerAction> {
    let mut actions = Vec::new();
    if can_sleep {
        actions.push(PowerAction::Sleep);
    }
    actions.extend([PowerAction::Restart, PowerAction::ShutDown]);
    actions
}

/// Asks the system for `action`. `Ok` means that it was accepted, not that it has happened: a
/// program with something to save may still hold it up.
pub fn perform(action: PowerAction) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::perform(action).map_err(|error| error.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        macos::perform(action)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = action;
        Err("not available on this system".to_string())
    }
}

/// The event that asks a Mac for `action`, by the names of `AERegistry.h`; `None` for what is not
/// asked with one.
#[cfg(any(target_os = "macos", test))]
fn event_for(action: PowerAction) -> Option<[u8; 4]> {
    match action {
        PowerAction::Sleep => None,
        // `kAERestart`
        PowerAction::Restart => Some(*b"rest"),
        // `kAEShutDown`
        PowerAction::ShutDown => Some(*b"shut"),
    }
}

/// What the answer of a Mac to such an event means, by the numbers of `MacErrors.h`.
#[cfg(any(target_os = "macos", test))]
fn read_answer(answer: Result<(), i32>) -> Result<(), String> {
    /// The user, or whoever manages the Mac, does not let Kanso (`errAEEventNotPermitted`).
    const NOT_PERMITTED: i32 = -1743;
    /// It was delivered and is being acted on: programs that close take their time
    /// (`errAETimeout`).
    const NO_ANSWER_YET: i32 = -1712;
    match answer {
        Ok(()) | Err(NO_ANSWER_YET) => Ok(()),
        Err(NOT_PERMITTED) => Err(T::PowerNotAllowed.s().to_string()),
        Err(code) => Err(format!("macOS answered {code}")),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{event_for, read_answer, PowerAction};
    use crate::apple_event::{self, Descriptor};
    use objc2::rc::autoreleasepool;
    use objc2_io_kit::{IOPMFindPowerManagement, IOPMSleepEnabled, IOPMSleepSystem, IOServiceClose};

    /// The program that logs users in and out, which every Mac has running.
    const LOGIN_WINDOW: &str = "com.apple.loginwindow";
    /// Seconds an answer is waited for.
    const LIMIT: f64 = 30.0;

    pub(super) fn can_sleep() -> bool {
        IOPMSleepEnabled()
    }

    pub(super) fn perform(action: PowerAction) -> Result<(), String> {
        autoreleasepool(|_| match event(action) {
            Some(event) => read_answer(apple_event::ask(&event, LIMIT)),
            None => sleep(),
        })
    }

    /// What is sent for `action`. Making it does nothing.
    pub(super) fn event(action: PowerAction) -> Option<Descriptor> {
        Some(apple_event::event(event_for(action)?, &apple_event::app_named(LOGIN_WINDOW)))
    }

    /// The user in front of the Mac may ask the system itself, without any permission.
    fn sleep() -> Result<(), String> {
        // 0: the port the system has for this by default
        let connection = IOPMFindPowerManagement(0);
        if connection == 0 {
            return Err("macOS did not answer".to_string());
        }
        let answer = IOPMSleepSystem(connection);
        IOServiceClose(connection);
        if answer == 0 {
            Ok(())
        } else {
            Err(format!("macOS answered {answer:#x}"))
        }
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

    /// A wrong letter would log the user out, or open a window nobody can answer.
    #[test]
    fn the_events_of_a_mac_cannot_be_taken_for_one_another() {
        // The numbers written beside `kAERestart` and `kAEShutDown` in Apple's `AERegistry.h`
        let number = |action| event_for(action).map(u32::from_be_bytes);
        assert_eq!(number(PowerAction::Restart), Some(0x7265_7374));
        assert_eq!(number(PowerAction::ShutDown), Some(0x7368_7574));
        // Sleep has a way of its own, and never becomes an event
        assert_eq!(number(PowerAction::Sleep), None);
        // The other events loginwindow answers to: log out (after a question, and at once), the
        // questions before a restart and a shutdown, sleep
        for other in [*b"logo", *b"rlgo", *b"rrst", *b"rsdn", *b"slep"] {
            for action in [PowerAction::Sleep, PowerAction::Restart, PowerAction::ShutDown] {
                assert_ne!(event_for(action), Some(other), "{action:?}");
            }
        }
    }

    #[test]
    fn what_a_mac_answers_is_said_in_words() {
        assert_eq!(read_answer(Ok(())), Ok(()));
        // Accepted, and still closing the programs
        assert_eq!(read_answer(Err(-1712)), Ok(()));
        let refused = read_answer(Err(-1743)).unwrap_err();
        assert!(T::PowerNotAllowed.all_on(crate::Os::HERE).contains(&refused.as_str()), "{refused}");
        assert!(read_answer(Err(-600)).unwrap_err().contains("-600"));
    }

    /// Making the events sends nothing. None is ever sent here, nor is the Mac put to sleep: a test
    /// must not call `perform`.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_is_asked_through_its_login_window() {
        use crate::apple_event::code;
        use objc2::msg_send;

        for (action, id) in [(PowerAction::Restart, *b"rest"), (PowerAction::ShutDown, *b"shut")] {
            let event = macos::event(action).unwrap();
            // SAFETY: questions about the event, with the types its header declares.
            let (class, event_id): (u32, u32) = unsafe { (msg_send![&*event, eventClass], msg_send![&*event, eventID]) };
            assert_eq!((class, event_id), (code(*b"aevt"), code(id)), "{action:?}");
            // Who it is for, as the text of a bundle identifier
            // SAFETY: as above.
            let target: Option<crate::apple_event::Descriptor> =
                unsafe { msg_send![&*event, attributeDescriptorForKeyword: code(*b"addr")] };
            let target = target.unwrap().data();
            assert_eq!(target.to_vec(), b"com.apple.loginwindow", "{action:?}");
        }
        assert!(macos::event(PowerAction::Sleep).is_none());
    }

    /// Asking what the PC can do changes nothing: it is safe on the machine of whoever runs it.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn every_pc_restarts_and_shuts_down() {
        let actions = available();
        assert!(actions.contains(&PowerAction::Restart) && actions.contains(&PowerAction::ShutDown));
    }
}
