//! Going back to a game that is open, and closing it, from Big Picture; and coming to Kanso
//! from the game.
//!
//! What is touched is only what [`crate::playtime::ProcessMatcher`] says is the game: its own
//! processes and their windows. Closing is what the cross of a window does: the game can save,
//! ask, or say no. Ending it by force is another function, for when the user has said so.

use crate::playtime::RunningProcess;

/// Whether the game has a window that can be gone back to. One that is closing has none left
/// well before its last process ends. On a Mac: whether one of its processes is an app with a
/// place in the Dock, which is what can be brought forward there.
pub fn has_window(game: &[RunningProcess]) -> bool {
    #[cfg(windows)]
    {
        !windows::windows_of(game).is_empty()
    }
    #[cfg(target_os = "macos")]
    {
        !macos::apps_of(game).is_empty()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = game;
        false
    }
}

/// Puts the game in front, out of the taskbar when it is there. An error when it did not come:
/// the system has the last word on what is in front. It waits for the game to come: not for the
/// main thread, which on a Mac has a part in it.
pub fn bring_forward(game: &[RunningProcess]) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::bring_forward(game)
    }
    #[cfg(target_os = "macos")]
    {
        macos::bring_forward(game)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = game;
        Err(NOT_HERE.to_string())
    }
}

/// Whether the window in front is one of Kanso's.
pub fn is_kanso_in_front() -> bool {
    #[cfg(windows)]
    {
        windows::is_kanso_in_front()
    }
    #[cfg(target_os = "macos")]
    {
        macos::is_kanso_in_front()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

/// Puts `window`, one of Kanso's, in front of the game without the game noticing a key. Answers
/// whether it came: Windows has the last word here too.
#[cfg(windows)]
pub fn put_kanso_in_front(window: isize) -> bool {
    windows::put_kanso_in_front(window)
}

/// Asks the windows of the game to close (on a Mac the game itself, as "Quit" in its menu does), and
/// answers whether there was one to ask. It does not wait: the game may take its time, or have
/// something to ask first.
pub fn ask_to_close(game: &[RunningProcess]) -> Result<bool, String> {
    #[cfg(windows)]
    {
        windows::ask_to_close(game).map_err(|error| error.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        Ok(macos::ask_to_close(game))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = game;
        Err(NOT_HERE.to_string())
    }
}

/// Ends the processes of the game at once: what was not saved is lost.
pub fn end(game: &[RunningProcess]) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::end(game).map_err(|error| error.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        macos::end(game).map_err(|error| error.to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = game;
        Err(NOT_HERE.to_string())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
const NOT_HERE: &str = "not available on this system";

#[cfg(target_os = "macos")]
mod macos {
    use crate::apple_event;
    use crate::playtime::{path_key, program_of, RunningProcess};
    use dispatch2::DispatchQueue;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    };
    use std::io::{Error, Result};
    use std::time::{Duration, Instant};

    /// How long a game may take to come forward.
    const FORWARD: Duration = Duration::from_millis(2000);
    /// Between a look at what is in front and the next.
    const LOOK: Duration = Duration::from_millis(100);
    /// How long a process that was ended may take to be gone.
    const GONE: Duration = Duration::from_millis(3000);
    /// What the Dock tells an app whose icon is clicked (`kAEReopenApplication`): one with its
    /// windows minimized brings one back.
    const ICON_CLICKED: [u8; 4] = *b"rapp";

    /// Between a look that found no app and the next, to be sure of it, and how many they are.
    const LOOK_AGAIN: Duration = Duration::from_millis(20);
    const LOOKS_AGAIN: usize = 10;

    /// Whether the process is still the game's: macOS gives the number of one that ended to a new
    /// one, which is not.
    fn is_still(process: &RunningProcess) -> bool {
        program_of(process.pid).is_some_and(|program| path_key(&program) == path_key(&process.executable))
    }

    /// Looked up each time: what an app found before says of itself changes only as the main thread
    /// goes on.
    fn app_of(process: &RunningProcess) -> Option<Retained<NSRunningApplication>> {
        NSRunningApplication::runningApplicationWithProcessIdentifier(i32::try_from(process.pid).ok()?)
    }

    /// The apps of the game with a place in the Dock: not what it keeps in the background.
    pub(super) fn apps_of(game: &[RunningProcess]) -> Vec<Retained<NSRunningApplication>> {
        let open: Vec<&RunningProcess> = game.iter().filter(|process| is_still(process)).collect();
        let look = || -> Vec<_> {
            open.iter()
                .filter_map(|process| app_of(process))
                .filter(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular && !app.isTerminated())
                .collect()
        };
        let apps = look();
        if !apps.is_empty() || open.is_empty() {
            return apps;
        }
        // For an instant, longer on a busy Mac, macOS does not find the ones that go on while
        // another app is ending
        (0..LOOKS_AGAIN)
            .map(|_| {
                std::thread::sleep(LOOK_AGAIN);
                look()
            })
            .find(|apps| !apps.is_empty())
            .unwrap_or_default()
    }

    /// Looks until `is_there`, for no longer than `limit`.
    fn comes(limit: Duration, is_there: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while !is_there() {
            if start.elapsed() > limit {
                return false;
            }
            std::thread::sleep(LOOK);
        }
        true
    }

    pub(super) fn is_kanso_in_front() -> bool {
        NSRunningApplication::currentApplication().isActive()
    }

    pub(super) fn bring_forward(game: &[RunningProcess]) -> std::result::Result<(), String> {
        let Some(pid) = apps_of(game).first().map(|app| app.processIdentifier()) else {
            return Err("no window".to_string());
        };
        // Left to the main thread and not waited for: a main thread that is busy is not a reason to
        // hang, only one for the game not to come
        match MainThreadMarker::new() {
            Some(main) => ask_forward(pid, main),
            None => DispatchQueue::main().exec_async(move || {
                if let Some(main) = MainThreadMarker::new() {
                    ask_forward(pid, main);
                }
            }),
        }
        if comes(FORWARD, || game.iter().filter_map(app_of).any(|app| app.isActive())) {
            Ok(())
        } else {
            Err("still behind".to_string())
        }
    }

    /// The way macOS has for this since version 14: the app in front, which is Kanso, gives its
    /// place to the other.
    fn ask_forward(pid: i32, main: MainThreadMarker) {
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return;
        };
        app.unhide();
        NSApplication::sharedApplication(main).yieldActivationToApplication(&app);
        app.activateFromApplication_options(
            &NSRunningApplication::currentApplication(),
            NSApplicationActivationOptions::ActivateAllWindows,
        );
        say_icon_clicked(pid);
    }

    pub(super) fn say_icon_clicked(pid: i32) {
        apple_event::tell(&apple_event::event(ICON_CLICKED, &apple_event::process(pid)));
    }

    pub(super) fn ask_to_close(game: &[RunningProcess]) -> bool {
        // Every one of them is asked, whatever the others answered
        autoreleasepool(|_| apps_of(game).iter().filter(|app| app.terminate()).count() > 0)
    }

    pub(super) fn end(game: &[RunningProcess]) -> Result<()> {
        let mut refused = None;
        for process in game.iter().filter(|process| process.pid != std::process::id() && is_still(process)) {
            let Ok(pid) = i32::try_from(process.pid) else {
                continue;
            };
            // SAFETY: takes two numbers. The first is that of a process: above 0, or it would mean a
            // group of them.
            if pid > 0 && unsafe { libc::kill(pid, libc::SIGKILL) } != 0 {
                let error = Error::last_os_error();
                // Gone by itself meanwhile
                if error.raw_os_error() != Some(libc::ESRCH) {
                    refused = Some(error);
                }
            }
        }
        if let Some(error) = refused {
            return Err(error);
        }
        // By its program: the number stays taken until whoever started the process hears of its end
        comes(GONE, || !game.iter().any(|process| process.pid != std::process::id() && is_still(process)));
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use crate::playtime::{path_key, RunningProcess};
    use std::io::{Error, Result};
    use std::ptr::null;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, BOOL, ERROR_INVALID_PARAMETER, HANDLE, HWND, LPARAM, RECT, TRUE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetClassNameW, GetForegroundWindow, GetLastActivePopup, GetWindow, GetWindowLongW,
        GetWindowPlacement, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SetForegroundWindow,
        ShowWindowAsync, GWL_EXSTYLE, GW_OWNER, SW_RESTORE, WINDOWPLACEMENT, WM_CLOSE, WS_EX_TOOLWINDOW,
    };

    /// How long a game may take to come forward.
    const FORWARD: Duration = Duration::from_millis(2000);
    /// The same for Kanso, for which there is another way to try.
    const KANSO_FORWARD: Duration = Duration::from_millis(400);
    /// Between a look at what is in front and the next.
    const LOOK: Duration = Duration::from_millis(100);
    /// How long a process that was ended may take to be gone, in milliseconds.
    const GONE_MS: u32 = 3000;

    /// The frame Windows puts around the apps of its Store: the app itself is a window inside.
    const APP_FRAME: &str = "ApplicationFrameWindow";
    const APP_INSIDE: &str = "Windows.UI.Core.CoreWindow";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn class_of(window: HWND) -> String {
        let mut name = [0u16; 128];
        // SAFETY: the buffer is as long as it is said to be; a window that is gone gives 0.
        let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..length.max(0) as usize])
    }

    /// The number of the process a window is of, 0 when the window is gone.
    fn process_of(window: HWND) -> u32 {
        let of = |window: HWND| {
            let mut pid = 0;
            // SAFETY: `pid` is valid for writing for the whole call.
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            pid
        };
        if class_of(window) == APP_FRAME {
            // SAFETY: the name ends with a zero and lives for the whole call.
            let inside = unsafe { FindWindowExW(window, 0, wide(APP_INSIDE).as_ptr(), null()) };
            if inside != 0 {
                return of(inside);
            }
        }
        of(window)
    }

    /// How large a window is when it is not in the taskbar.
    fn area_of(window: HWND) -> i64 {
        // SAFETY: a plain structure of numbers, for which zero is a value; Windows fills it in.
        let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
        placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        // SAFETY: `placement` is valid for writing for the whole call and says its own size.
        if unsafe { GetWindowPlacement(window, &mut placement) } == 0 {
            return 0;
        }
        let RECT { left, top, right, bottom } = placement.rcNormalPosition;
        i64::from(right - left).max(0) * i64::from(bottom - top).max(0)
    }

    /// A window somebody would call one: on the taskbar, not a hidden helper, not a dialog of
    /// another window.
    fn is_of_its_own(window: HWND) -> bool {
        // SAFETY: questions about a window, which answer 0 when it is gone.
        unsafe {
            IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER) == 0
                && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
        }
    }

    struct Search<'a> {
        game: &'a [RunningProcess],
        found: Vec<(i64, HWND)>,
    }

    unsafe extern "system" fn look_at(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: the search `windows_of` passes, which nobody else touches during the call.
        let search = unsafe { &mut *(search as *mut Search) };
        if is_of_its_own(window) {
            let pid = process_of(window);
            let area = area_of(window);
            if area > 0 && search.game.iter().any(|process| process.pid == pid) {
                search.found.push((area, window));
            }
        }
        TRUE
    }

    /// The windows of the game, the largest first: the game itself, before what is around it.
    pub(super) fn windows_of(game: &[RunningProcess]) -> Vec<HWND> {
        let mut search = Search { game, found: Vec::new() };
        // SAFETY: `search` lives for the whole call, which is over before it is read.
        unsafe { EnumWindows(Some(look_at), &mut search as *mut Search as LPARAM) };
        search.found.sort_by_key(|(area, _)| std::cmp::Reverse(*area));
        search.found.into_iter().map(|(_, window)| window).collect()
    }

    fn is_in_front(game: &[RunningProcess]) -> bool {
        // SAFETY: a question without arguments.
        let front = unsafe { GetForegroundWindow() };
        front != 0 && {
            let pid = process_of(front);
            game.iter().any(|process| process.pid == pid)
        }
    }

    /// Looks until `is_there`, for no longer than `limit`.
    fn comes(limit: Duration, is_there: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while !is_there() {
            if start.elapsed() > limit {
                return false;
            }
            std::thread::sleep(LOOK);
        }
        true
    }

    pub(super) fn is_kanso_in_front() -> bool {
        // SAFETY: a question without arguments.
        let front = unsafe { GetForegroundWindow() };
        front != 0 && process_of(front) == std::process::id()
    }

    pub(super) fn put_kanso_in_front(window: HWND) -> bool {
        // Windows lets come forward the program that the last input came from. A movement of the
        // mouse by nothing is enough, and is nothing for the game.
        // SAFETY: a plain structure of numbers, for which zero is a value.
        let mut nothing: INPUT = unsafe { std::mem::zeroed() };
        nothing.r#type = INPUT_MOUSE;
        // SAFETY: one structure, of the size that is said; then a request about a window, which
        // is refused when it is gone.
        unsafe {
            SendInput(1, &nothing, std::mem::size_of::<INPUT>() as i32);
            SetForegroundWindow(window);
        }
        comes(KANSO_FORWARD, is_kanso_in_front)
    }

    pub(super) fn bring_forward(game: &[RunningProcess]) -> std::result::Result<(), String> {
        let Some(window) = windows_of(game).first().copied() else {
            return Err("no window".to_string());
        };
        // SAFETY: requests about a window, refused when it is gone. The game is not waited for:
        // one that does not answer does not hold Kanso up.
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindowAsync(window, SW_RESTORE);
            }
            // The question it is asking, if it is asking one, or else the window itself
            SetForegroundWindow(GetLastActivePopup(window));
        }
        if comes(FORWARD, || is_in_front(game)) {
            Ok(())
        } else {
            Err("still behind".to_string())
        }
    }

    pub(super) fn ask_to_close(game: &[RunningProcess]) -> Result<bool> {
        let mut asked = false;
        let mut refused = None;
        for window in windows_of(game) {
            // SAFETY: a message without pointers, left in the queue of the window.
            if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
                asked = true;
            } else {
                // A game started as administrator does not listen to a program that is not
                refused = Some(Error::last_os_error());
            }
        }
        match refused {
            Some(error) if !asked => Err(error),
            _ => Ok(asked),
        }
    }

    /// Closes the handle when it goes out of scope.
    struct Process(HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by `end` and is closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }

    impl Process {
        fn executable(&self) -> Option<String> {
            let mut path = vec![0u16; 32_768];
            let mut length = path.len() as u32;
            // SAFETY: the buffer is as long as `length` says, which becomes that of the path.
            let done = unsafe { QueryFullProcessImageNameW(self.0, 0, path.as_mut_ptr(), &mut length) };
            (done != 0).then(|| String::from_utf16_lossy(&path[..length as usize]))
        }
    }

    pub(super) fn end(game: &[RunningProcess]) -> Result<()> {
        let mut refused = None;
        for process in game.iter().filter(|process| process.pid != std::process::id()) {
            // SAFETY: takes three numbers; the handle is closed by its guard.
            let handle = unsafe {
                OpenProcess(
                    PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    process.pid,
                )
            };
            if handle == 0 {
                let error = Error::last_os_error();
                // Gone by itself meanwhile
                if error.raw_os_error() != Some(ERROR_INVALID_PARAMETER as i32) {
                    refused = Some(error);
                }
                continue;
            }
            let open = Process(handle);
            // Windows gives the number of a process that ended to a new one: that one is not ours
            if open.executable().map(|path| path_key(&path)) != Some(path_key(&process.executable)) {
                continue;
            }
            // SAFETY: a handle that is open, with the right to do so.
            unsafe {
                if TerminateProcess(open.0, 1) == 0 {
                    refused = Some(Error::last_os_error());
                } else {
                    WaitForSingleObject(open.0, GONE_MS);
                }
            }
        }
        refused.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_with_no_process_has_nothing_to_go_back_to() {
        assert!(!has_window(&[]));
        assert!(bring_forward(&[]).is_err());
    }

    /// Nothing here is brought to the front: it would take it from whoever is using the Mac.
    #[cfg(target_os = "macos")]
    mod on_a_mac {
        use super::*;
        use crate::playtime::{program_of, ProcessLister};
        use std::io::{BufRead, BufReader};
        use std::os::unix::process::ExitStatusExt;
        use std::process::{Child, ChildStdout, Command, Stdio};
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        /// A game without a window: an app with a place in the Dock, which says what it is told and
        /// closes when it is asked to, or does not. It runs in a program of the system because an
        /// app needs the main thread, which in a test program is taken.
        const GAME: &str = r#"
            ObjC.import("AppKit");
            function run(part) {
                const say = (line) => $.NSFileHandle.fileHandleWithStandardOutput.writeData(
                    $(line + "\n").dataUsingEncoding($.NSUTF8StringEncoding));
                ObjC.registerSubclass({ name: "KansoTestGame", methods: {
                    "applicationDidFinishLaunching:": { types: ["void", ["id"]], implementation: () => say("open") },
                    "applicationShouldTerminate:": { types: ["unsigned long", ["id"]],
                        implementation: () => { say("asked to close"); return part[0] === "polite" ? 1 : 0; } },
                    "applicationShouldHandleReopen:hasVisibleWindows:": { types: ["bool", ["id", "bool"]],
                        implementation: () => { say("icon clicked"); return true; } },
                } });
                const app = $.NSApplication.sharedApplication;
                const game = $.KansoTestGame.alloc.init;
                app.delegate = game;
                app.setActivationPolicy($.NSApplicationActivationPolicyRegular);
                app.run;
            }"#;

        struct Game {
            child: Child,
            said: BufReader<ChildStdout>,
            processes: Vec<RunningProcess>,
        }

        impl Drop for Game {
            fn drop(&mut self) {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }

        impl Game {
            fn start(part: &str) -> Self {
                let program = "/usr/bin/osascript";
                let mut child = Command::new(program)
                    .args(["-l", "JavaScript", "-e", GAME, part])
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let said = BufReader::new(child.stdout.take().unwrap());
                let processes = vec![RunningProcess { pid: child.id(), executable: program.to_string() }];
                let mut game = Self { child, said, processes };
                assert_eq!(game.says(), "open");
                game
            }

            fn says(&mut self) -> String {
                let mut line = String::new();
                self.said.read_line(&mut line).unwrap();
                line.trim_end().to_string()
            }
        }

        fn wait_for(what: impl Fn() -> bool) -> bool {
            let start = Instant::now();
            while !what() {
                if start.elapsed() > Duration::from_secs(20) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            true
        }

        #[test]
        fn a_game_that_is_asked_closes_by_itself() {
            let mut game = Game::start("polite");
            assert!(wait_for(|| has_window(&game.processes)), "it is no app");
            assert!(ProcessLister::new().processes().contains(&game.processes[0]));
            assert_eq!(ask_to_close(&game.processes), Ok(true));
            assert_eq!(game.says(), "asked to close");
            assert!(wait_for(|| !has_window(&game.processes)), "it did not close");
            assert!(game.child.wait().unwrap().success());
            // Closed already: there is nothing to ask, and nothing to end
            assert_eq!(ask_to_close(&game.processes), Ok(false));
            assert_eq!(end(&game.processes), Ok(()));
        }

        #[test]
        fn a_game_that_says_no_stays_open_until_it_is_ended() {
            let mut game = Game::start("stubborn");
            assert!(wait_for(|| has_window(&game.processes)), "it is no app");
            assert_eq!(ask_to_close(&game.processes), Ok(true));
            assert_eq!(game.says(), "asked to close");
            assert!(has_window(&game.processes));

            // The main thread of a test program never gets to what is left to it: the game does not
            // come forward, and Kanso does not wait for ever
            let start = Instant::now();
            assert!(bring_forward(&game.processes).is_err());
            assert!(start.elapsed() < Duration::from_secs(10));

            // Another program that got the same number is left alone
            let other = [RunningProcess {
                pid: game.child.id(),
                executable: "/Applications/Other.app/Contents/MacOS/Other".to_string(),
            }];
            assert_eq!(end(&other), Ok(()));
            assert!(has_window(&game.processes));

            // Gone when the call is over, also while nobody has waited for it
            assert_eq!(end(&game.processes), Ok(()));
            assert_eq!(program_of(game.child.id()), None);
            assert!(!has_window(&game.processes));
            assert_eq!(game.child.wait().unwrap().signal(), Some(libc::SIGKILL));
        }

        #[test]
        fn a_game_that_goes_on_is_never_taken_for_closed_while_other_apps_end() {
            let game = Game::start("stubborn");
            assert!(wait_for(|| has_window(&game.processes)), "it is no app");
            let is_over = AtomicBool::new(false);
            std::thread::scope(|scope| {
                let looks = [(); 2].map(|_| {
                    scope.spawn(|| {
                        while !is_over.load(Ordering::Relaxed) {
                            if !has_window(&game.processes) {
                                return false;
                            }
                        }
                        true
                    })
                });
                for _ in 0..4 {
                    let other = Game::start("polite");
                    assert_eq!(ask_to_close(&other.processes), Ok(true));
                    assert!(wait_for(|| !has_window(&other.processes)));
                }
                is_over.store(true, Ordering::Relaxed);
                assert!(looks.into_iter().all(|look| look.join().unwrap()));
            });
        }

        #[test]
        fn a_game_hears_what_the_dock_says_when_its_icon_is_clicked() {
            let mut game = Game::start("polite");
            assert!(wait_for(|| has_window(&game.processes)), "it is no app");
            macos::say_icon_clicked(game.child.id() as i32);
            assert_eq!(game.says(), "icon clicked");
        }

        #[test]
        fn a_program_that_is_no_app_has_no_window_and_can_still_be_ended() {
            let mut child = Command::new("/bin/sleep").arg("600").spawn().unwrap();
            let process = [RunningProcess { pid: child.id(), executable: "/bin/sleep".to_string() }];
            assert!(!has_window(&process));
            assert_eq!(ask_to_close(&process), Ok(false));
            assert!(bring_forward(&process).is_err());
            assert_eq!(end(&process), Ok(()));
            assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
        }

        #[test]
        fn kanso_never_ends_itself() {
            let itself = [RunningProcess {
                pid: std::process::id(),
                executable: program_of(std::process::id()).unwrap(),
            }];
            assert_eq!(end(&itself), Ok(()));
        }
    }

    #[cfg(windows)]
    mod on_windows {
        use super::*;
        use crate::playtime::ProcessLister;
        use std::os::windows::process::CommandExt;
        use std::process::{Child, Command};
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, IsWindow, ShowWindow, SW_SHOWNOACTIVATE, WM_CLOSE,
            WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        /// Set for the copy of this test program that plays the part of the game.
        const PART: &str = "KANSO_TEST_GAME";

        fn wait_for(what: impl Fn() -> bool) -> bool {
            let start = Instant::now();
            while !what() {
                if start.elapsed() > Duration::from_secs(20) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            true
        }

        /// A window with nothing in it, of a class Windows always has.
        fn window(style: u32) -> isize {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: the names end with a zero and live for the whole call.
            unsafe {
                CreateWindowExW(0, class.as_ptr(), class.as_ptr(), style, 50, 50, 400, 300, 0, 0, 0, std::ptr::null())
            }
        }

        /// Not a test by itself: with [`PART`] set it is a game with one window, which either
        /// closes when it is asked to or only when it is ended.
        #[test]
        fn plays_the_part_of_a_game() {
            let Ok(part) = std::env::var(PART) else {
                return;
            };
            let window = window(WS_OVERLAPPEDWINDOW | WS_VISIBLE);
            assert_ne!(window, 0);
            // SAFETY: a window used only on this thread, whose messages the loop reads as every
            // program does.
            unsafe {
                let mut message = std::mem::zeroed();
                while IsWindow(window) != 0 && GetMessageW(&mut message, 0, 0, 0) > 0 {
                    if part == "stubborn" && message.message == WM_CLOSE {
                        continue;
                    }
                    DispatchMessageW(&message);
                }
            }
        }

        fn start(part: &str) -> (Child, Vec<RunningProcess>) {
            let program = std::env::current_exe().unwrap();
            let child = Command::new(&program)
                .args(["--exact", "open_game::tests::on_windows::plays_the_part_of_a_game", "--test-threads=1"])
                .env(PART, part)
                // Without a console of its own, which would be a window too
                .creation_flags(0x0800_0000)
                .spawn()
                .unwrap();
            let game = vec![RunningProcess {
                pid: child.id(),
                executable: program.to_string_lossy().to_string(),
            }];
            (child, game)
        }

        #[test]
        fn a_game_that_is_asked_closes_by_itself() {
            let (mut child, game) = start("polite");
            assert!(wait_for(|| has_window(&game)), "its window did not show");
            assert!(ProcessLister::new().processes().iter().any(|process| process.pid == child.id()));
            assert_eq!(ask_to_close(&game), Ok(true));
            assert!(wait_for(|| !has_window(&game)), "its window did not close");
            assert!(child.wait().unwrap().success());
            // Closed already: there is nothing to ask, and nothing to end
            assert_eq!(ask_to_close(&game), Ok(false));
            assert_eq!(end(&game), Ok(()));
        }

        #[test]
        fn kanso_comes_in_front_of_the_game() {
            let (mut child, game) = start("polite");
            assert!(wait_for(|| has_window(&game)), "its window did not show");
            // A window of this program, shown behind, on a thread that reads its messages
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let window = window(WS_OVERLAPPEDWINDOW);
                // SAFETY: a window used only on this thread, whose messages the loop reads until
                // the tests are over.
                unsafe {
                    ShowWindow(window, SW_SHOWNOACTIVATE);
                    tell.send(window).unwrap();
                    let mut message = std::mem::zeroed();
                    while GetMessageW(&mut message, 0, 0, 0) > 0 {
                        DispatchMessageW(&message);
                    }
                }
            });
            let ours = told.recv().unwrap();
            assert_ne!(ours, 0);
            // More than once if need be: the games of the other tests come forward too
            assert!(wait_for(|| put_kanso_in_front(ours)), "it stayed behind");
            assert_eq!(end(&game), Ok(()));
            child.wait().unwrap();
        }

        #[test]
        fn a_game_that_says_no_stays_open_until_it_is_ended() {
            let (mut child, game) = start("stubborn");
            assert!(wait_for(|| has_window(&game)), "its window did not show");
            assert_eq!(ask_to_close(&game), Ok(true));
            std::thread::sleep(Duration::from_millis(500));
            assert!(has_window(&game));

            // Another program that got the same number is left alone
            let other = [RunningProcess {
                pid: child.id(),
                executable: "C:\\Games\\Other\\other.exe".to_string(),
            }];
            assert_eq!(end(&other), Ok(()));
            assert!(has_window(&game));

            assert_eq!(end(&game), Ok(()));
            assert_eq!(child.wait().unwrap().code(), Some(1));
            assert!(!has_window(&game));
        }
    }
}
