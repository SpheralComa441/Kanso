//! The Guide button of the Xbox controllers, the one with the logo, read whatever window is in
//! front.
//!
//! XInput leaves it out of the state it documents. Its library also gives, by number and with no
//! name, a call that has it (`XInputGetStateEx`), which browsers and SDL use for the same thing;
//! where it is missing there is nothing to read. Nothing is taken away from the game or from
//! Windows, which get the button as before, and of the other buttons only whether one was
//! pressed together with it is looked at.

/// How long the button may be held and still have been just pressed, in milliseconds. Held for
/// longer it is for others: Windows opens its Task View, and a controller switches off.
const SHORT_PRESS_MS: u64 = 500;
/// Between two looks for a controller where there was none, in milliseconds. Asking about one
/// that is not there is slow, and Microsoft says to do it seldom.
const NEW_PAD_MS: u64 = 3_000;
/// Controllers XInput knows at once.
const PADS: usize = 4;
/// The bit of the button among those of a controller.
const GUIDE: u16 = 0x0400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideStep {
    /// Went down: this may become a press.
    Down,
    /// Let go soon, with no other button pressed meanwhile.
    Pressed,
}

/// What the button of one controller is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Press {
    /// Down since before it was looked at, or for something else: it has to be let go first.
    /// Also where a controller begins, which is often switched on with this very button.
    #[default]
    Spent,
    Up,
    /// Down since then, with those other buttons already down.
    Down { since_ms: u64, others: u16 },
}

impl Press {
    fn step(&mut self, buttons: u16, now_ms: u64) -> Option<GuideStep> {
        let is_down = buttons & GUIDE != 0;
        match *self {
            Press::Spent | Press::Up if !is_down => *self = Press::Up,
            Press::Spent => {}
            Press::Up => {
                *self = Press::Down { since_ms: now_ms, others: buttons };
                return Some(GuideStep::Down);
            }
            Press::Down { since_ms, others } => {
                if buttons & !others & !GUIDE != 0 || now_ms.saturating_sub(since_ms) > SHORT_PRESS_MS {
                    *self = if is_down { Press::Spent } else { Press::Up };
                } else if !is_down {
                    *self = Press::Up;
                    return Some(GuideStep::Pressed);
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy)]
enum Pad {
    /// Not there, to be looked for again from then on.
    Missing { until_ms: u64 },
    Connected(Press),
}

#[derive(Debug)]
struct Pads([Pad; PADS]);

impl Pads {
    fn new() -> Self {
        Self([Pad::Missing { until_ms: 0 }; PADS])
    }

    fn is_any_connected(&self) -> bool {
        self.0.iter().any(|pad| matches!(pad, Pad::Connected(_)))
    }

    /// `buttons_of` tells which buttons of a controller are down, nothing when it is not there.
    fn look(&mut self, now_ms: u64, buttons_of: impl Fn(u32) -> Option<u16>) -> Option<GuideStep> {
        let mut found = None;
        for (index, pad) in (0u32..).zip(&mut self.0) {
            if matches!(pad, Pad::Missing { until_ms } if now_ms < *until_ms) {
                continue;
            }
            let Some(buttons) = buttons_of(index) else {
                *pad = Pad::Missing { until_ms: now_ms + NEW_PAD_MS };
                continue;
            };
            let mut press = match *pad {
                Pad::Connected(press) => press,
                Pad::Missing { .. } => Press::default(),
            };
            let step = press.step(buttons, now_ms);
            *pad = Pad::Connected(press);
            // Two controllers in the same instant: one press is enough
            if found != Some(GuideStep::Pressed) {
                found = step.or(found);
            }
        }
        found
    }
}

/// The Guide buttons of the controllers connected to the PC.
pub struct GuideButton {
    pads: Pads,
    #[cfg(windows)]
    xinput: windows::XInput,
}

impl GuideButton {
    /// `None` where the button cannot be read.
    pub fn new() -> Option<Self> {
        #[cfg(windows)]
        {
            windows::XInput::load().map(|xinput| Self { pads: Pads::new(), xinput })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Whether there is a controller to look at: without one, looking now and then is enough.
    pub fn is_any_connected(&self) -> bool {
        self.pads.is_any_connected()
    }

    /// What happened since the last look, which has to be some tens of milliseconds ago for a
    /// quick press to be seen. `now_ms` only has to go forward.
    pub fn look(&mut self, now_ms: u64) -> Option<GuideStep> {
        #[cfg(windows)]
        {
            let Self { pads, xinput } = self;
            pads.look(now_ms, |index| xinput.buttons_of(index))
        }
        #[cfg(not(windows))]
        {
            self.pads.look(now_ms, |_| None)
        }
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    /// The number of the call that has the Guide button.
    const GET_STATE_EX: usize = 100;

    /// What that call fills in: the documented state, and four bytes more.
    #[repr(C)]
    #[derive(Default)]
    struct State {
        packet: u32,
        buttons: u16,
        triggers: [u8; 2],
        sticks: [i16; 4],
        reserved: u32,
    }

    type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

    pub(super) struct XInput(GetState);

    impl XInput {
        pub(super) fn load() -> Option<Self> {
            let name: Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
            // SAFETY: the name ends with a zero. The library is one of Windows, looked for only
            // in its own folder, and stays loaded until Kanso ends.
            let library = unsafe { LoadLibraryExW(name.as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if library == 0 {
                return None;
            }
            // SAFETY: a number below 65536 in place of the name asks for the call with that number.
            let call = unsafe { GetProcAddress(library, GET_STATE_EX as *const u8) }?;
            // SAFETY: it takes the number of a controller and the state to fill in, as the
            // documented call does, and the state above has the room it writes in.
            Some(Self(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(call) }))
        }

        /// The buttons that are down, `None` when there is no such controller.
        pub(super) fn buttons_of(&self, index: u32) -> Option<u16> {
            let mut state = State::default();
            // SAFETY: `state` is valid for writing for the whole call.
            let answer = unsafe { (self.0)(index, &mut state) };
            (answer == ERROR_SUCCESS).then_some(state.buttons)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_has_the_call_and_answers_it() {
            assert_eq!(std::mem::size_of::<State>(), 20);
            let xinput = XInput::load().expect("XInput with the call that has the Guide button");
            // Nobody holds a controller here: with one or without, what matters is an answer
            for index in 0..4 {
                xinput.buttons_of(index);
            }
            assert_eq!(xinput.buttons_of(9), None, "there is no tenth controller");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u16 = 0x1000;
    const LB: u16 = 0x0100;

    /// What each look finds, one every 100 ms, for a controller that is connected already.
    fn steps(looks: &[u16]) -> Vec<Option<GuideStep>> {
        let mut press = Press::Up;
        (0u64..).zip(looks).map(|(index, buttons)| press.step(*buttons, index * 100)).collect()
    }

    fn is_pressed(looks: &[u16]) -> bool {
        steps(looks).contains(&Some(GuideStep::Pressed))
    }

    #[test]
    fn a_short_press_counts_once_when_it_is_let_go() {
        assert_eq!(
            steps(&[0, GUIDE, GUIDE, 0, 0]),
            [None, Some(GuideStep::Down), None, Some(GuideStep::Pressed), None]
        );
        assert_eq!(steps(&[GUIDE, 0, GUIDE, 0]).iter().flatten().count(), 4, "twice is twice");
        assert!(!is_pressed(&[0, A, 0]), "the other buttons are for the game");
    }

    #[test]
    fn held_down_it_is_for_windows_and_for_the_controller() {
        assert!(is_pressed(&[GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, 0]));
        assert!(!is_pressed(&[GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, 0]));
        assert!(!is_pressed(&[GUIDE; 80]));
        // It counts again after it was let go
        assert!(is_pressed(&[GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, GUIDE, 0, GUIDE, 0]));
    }

    #[test]
    fn with_another_button_it_is_a_shortcut_of_somebody_else() {
        assert!(!is_pressed(&[GUIDE, GUIDE | A, GUIDE, 0]));
        assert!(!is_pressed(&[GUIDE, GUIDE | A, A, 0]));
        assert!(!is_pressed(&[GUIDE, A, 0]), "both between two looks");
        // One the game had down already, or that is let go meanwhile, changes nothing
        assert!(is_pressed(&[LB, LB | GUIDE, LB, 0]));
        assert!(is_pressed(&[LB, LB | GUIDE, GUIDE, 0]));
    }

    #[test]
    fn switching_a_controller_on_with_it_is_not_a_press() {
        let mut pads = Pads::new();
        assert_eq!(pads.look(0, |_| None), None);
        assert!(!pads.is_any_connected());
        // Found with the button still down, and then let go
        let second = |buttons: u16| move |index: u32| (index == 1).then_some(buttons);
        assert_eq!(pads.look(NEW_PAD_MS, second(GUIDE)), None);
        assert!(pads.is_any_connected());
        assert_eq!(pads.look(NEW_PAD_MS + 100, second(0)), None);
        assert_eq!(pads.look(NEW_PAD_MS + 200, second(GUIDE)), Some(GuideStep::Down));
        // Gone with the button down: what it does when it comes back is not the same press
        assert_eq!(pads.look(NEW_PAD_MS + 300, |_| None), None);
        assert!(!pads.is_any_connected());
        assert_eq!(pads.look(NEW_PAD_MS * 3, second(0)), None);
    }

    #[test]
    fn a_missing_controller_is_looked_for_now_and_then() {
        let mut pads = Pads::new();
        let asked = std::cell::RefCell::new(Vec::new());
        let only_first = |index: u32| {
            asked.borrow_mut().push(index);
            (index == 0).then_some(0)
        };
        for now_ms in [0, 30, 60, NEW_PAD_MS - 1] {
            pads.look(now_ms, only_first);
        }
        assert_eq!(asked.take(), [0, 1, 2, 3, 0, 0, 0]);
        pads.look(NEW_PAD_MS, only_first);
        assert_eq!(asked.take(), [0, 1, 2, 3]);
    }

    #[test]
    fn two_controllers_do_not_hide_each_other() {
        let mut pads = Pads::new();
        pads.look(0, |_| Some(0));
        assert_eq!(pads.look(100, |index| Some(if index == 0 { GUIDE } else { 0 })), Some(GuideStep::Down));
        // The first is let go as the second goes down
        assert_eq!(pads.look(200, |index| Some(if index == 3 { GUIDE } else { 0 })), Some(GuideStep::Pressed));
        assert_eq!(pads.look(300, |_| Some(0)), Some(GuideStep::Pressed));
    }
}
