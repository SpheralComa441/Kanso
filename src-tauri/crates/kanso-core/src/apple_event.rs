//! The messages programs of a Mac send each other: how loginwindow is asked to restart the Mac, and
//! what an app is told when its icon in the Dock is clicked.

use objc2::rc::Retained;
use objc2::{msg_send, ClassType};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions, NSString};

/// An event, or who it is for.
pub(crate) type Descriptor = Retained<NSAppleEventDescriptor>;

/// The events every program knows (`kCoreEventClass`): those of `AERegistry.h` that are sent here
/// are all of this class.
const CORE: [u8; 4] = *b"aevt";
/// Where an answer has its error, when it has one (`keyErrorNumber`).
const ERROR: [u8; 4] = *b"errn";
/// Chosen by the system for each event (`kAutoGenerateReturnID`), and none (`kAnyTransactionID`).
const ANY_RETURN: i16 = -1;
const NO_TRANSACTION: i32 = 0;
/// `kAEDoNotPromptForUserConsent`: an event that needs the user's permission is not sent, and the
/// user is not asked for it.
const WITHOUT_ASKING: NSAppleEventSendOptions = NSAppleEventSendOptions(0x0002_0000);

/// Names in Apple events are four letters read as one number.
pub(crate) const fn code(letters: [u8; 4]) -> u32 {
    u32::from_be_bytes(letters)
}

pub(crate) fn app_named(bundle_id: &str) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(bundle_id))
}

pub(crate) fn process(pid: i32) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithProcessIdentifier(pid)
}

/// The event `id` for `target`. Nothing is sent by making it.
pub(crate) fn event(id: [u8; 4], target: &NSAppleEventDescriptor) -> Descriptor {
    // SAFETY: a method of the class, with the types its header declares.
    unsafe {
        msg_send![
            NSAppleEventDescriptor::class(),
            appleEventWithEventClass: code(CORE),
            eventID: code(id),
            targetDescriptor: target,
            returnID: ANY_RETURN,
            transactionID: NO_TRANSACTION
        ]
    }
}

/// Sends without waiting to hear what became of it. For what is only a courtesy: where macOS wants
/// the user's permission, nothing is sent rather than a question put over a game.
pub(crate) fn tell(event: &NSAppleEventDescriptor) {
    let options = NSAppleEventSendOptions::NoReply | WITHOUT_ASKING;
    let _ = event.sendEventWithOptions_timeout_error(options, 0.0);
}

/// Sends and waits for the answer, for `seconds` at most. The error is a number of the system's: of
/// the sending, or the one in the answer.
pub(crate) fn ask(event: &NSAppleEventDescriptor, seconds: f64) -> Result<(), i32> {
    let answer = event
        .sendEventWithOptions_timeout_error(NSAppleEventSendOptions::WaitForReply, seconds)
        .map_err(|error| error.code() as i32)?;
    // SAFETY: a method of the object, with the types its header declares.
    let refused: Option<Descriptor> = unsafe { msg_send![&*answer, paramDescriptorForKeyword: code(ERROR)] };
    match refused.map_or(0, |error| error.int32Value()) {
        0 => Ok(()),
        error => Err(error),
    }
}
