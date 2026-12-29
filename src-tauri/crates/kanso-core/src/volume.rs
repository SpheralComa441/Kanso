//! The volume of the PC, the one Windows shows in its own tray, for the menu of Big Picture.
//!
//! It is that of the output in use now, which can change under Kanso's feet (a headset plugged
//! in, a TV switched off): every call asks the system which one it is.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    /// From 0 to 100, as the system writes it.
    pub percent: u8,
    pub muted: bool,
}

/// The volume now, or `None` where there is nothing to hear from, or nothing to set: a TV on the
/// HDMI port of a Mac keeps its volume to itself.
pub fn volume() -> Option<Volume> {
    #[cfg(windows)]
    {
        windows::volume().ok()
    }
    #[cfg(target_os = "macos")]
    {
        macos::volume().ok()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// Sets the volume and answers with what it became.
pub fn set_volume(wanted: Volume) -> Result<Volume, String> {
    #[cfg(windows)]
    {
        windows::set_volume(wanted)
    }
    #[cfg(target_os = "macos")]
    {
        macos::set_volume(wanted)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = wanted;
        Err("not available on this system".to_string())
    }
}

/// From the scale of the system, 0 to 1, to the one people read.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn to_percent(level: f32) -> u8 {
    // A number that is none becomes 0
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn to_level(percent: u8) -> f32 {
    f32::from(percent.min(100)) / 100.0
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{to_level, to_percent, Volume};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null;

    /// Names in CoreAudio are four letters read as one number.
    const fn code(letters: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*letters)
    }

    type ObjectId = u32;
    /// The object everything else is asked of.
    const SYSTEM: ObjectId = 1;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    /// The output in use now.
    const DEFAULT_OUTPUT: Address = Address { selector: code(b"dOut"), scope: code(b"glob"), element: 0 };
    /// The one volume of an output however many channels it has, which the keys of the Mac move
    /// (`kAudioHardwareServiceDeviceProperty_VirtualMainVolume`).
    const VOLUME: Address = Address { selector: code(b"vmvc"), scope: code(b"outp"), element: 0 };
    const MUTE: Address = Address { selector: code(b"mute"), scope: code(b"outp"), element: 0 };

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectHasProperty(object: ObjectId, address: *const Address) -> u8;
        fn AudioObjectIsPropertySettable(object: ObjectId, address: *const Address, settable: *mut u8) -> i32;
        fn AudioObjectGetPropertyData(
            object: ObjectId,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> i32;
        fn AudioObjectSetPropertyData(
            object: ObjectId,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            data: *const c_void,
        ) -> i32;
    }

    fn done(status: i32) -> Result<(), String> {
        if status == 0 {
            Ok(())
        } else {
            Err(format!("CoreAudio answered {status}"))
        }
    }

    /// `T` is the plain number the property is made of: `u32`, or `f32` for a volume.
    fn get<T: Copy + Default>(object: ObjectId, address: &Address) -> Result<T, String> {
        let mut value = T::default();
        let mut size = size_of::<T>() as u32;
        // SAFETY: `value` is as large as `size` says and lives for the whole call.
        done(unsafe {
            AudioObjectGetPropertyData(object, address, 0, null(), &mut size, (&mut value as *mut T).cast())
        })?;
        Ok(value)
    }

    fn set<T: Copy>(object: ObjectId, address: &Address, value: T) -> Result<(), String> {
        // SAFETY: as in `get`; the value is only read.
        done(unsafe {
            AudioObjectSetPropertyData(object, address, 0, null(), size_of::<T>() as u32, (&value as *const T).cast())
        })
    }

    fn can_set(object: ObjectId, address: &Address) -> bool {
        let mut settable = 0;
        // SAFETY: `settable` is valid for writing for the whole call.
        unsafe {
            AudioObjectHasProperty(object, address) != 0
                && AudioObjectIsPropertySettable(object, address, &mut settable) == 0
                && settable != 0
        }
    }

    /// The output in use, when its volume is the Mac's to change.
    fn output() -> Result<ObjectId, String> {
        let output: ObjectId = get(SYSTEM, &DEFAULT_OUTPUT)?;
        if can_set(output, &VOLUME) {
            Ok(output)
        } else {
            Err("this output has no volume of its own".to_string())
        }
    }

    fn read(output: ObjectId) -> Result<Volume, String> {
        Ok(Volume {
            percent: to_percent(get(output, &VOLUME)?),
            // Some outputs cannot be muted, and never are
            muted: get::<u32>(output, &MUTE).is_ok_and(|muted| muted != 0),
        })
    }

    pub(super) fn volume() -> Result<Volume, String> {
        read(output()?)
    }

    pub(super) fn set_volume(wanted: Volume) -> Result<Volume, String> {
        let output = output()?;
        let now = read(output)?;
        // Left alone when it is the same: what is between two whole numbers is not lost
        if now.percent != wanted.percent {
            set(output, &VOLUME, to_level(wanted.percent))?;
        }
        if now.muted != wanted.muted && can_set(output, &MUTE) {
            set(output, &MUTE, u32::from(wanted.muted))?;
        }
        read(output)
    }
}

#[cfg(windows)]
mod windows {
    use super::{to_level, to_percent, Volume};
    use ::windows::core::Result;
    use ::windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use ::windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use ::windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use std::ptr::null;

    /// COM switched on for this thread for as long as it lives.
    struct Com {
        is_ours: bool,
    }
    impl Com {
        fn start() -> Self {
            // SAFETY: balanced by the call in `drop`, on this same thread: a `Com` stays in the
            // function that made it. Refused where somebody chose another kind of COM for the
            // thread, which does as well.
            let is_ours = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            Self { is_ours }
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.is_ours {
                // SAFETY: once for each time it was switched on.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Does `work` with the volume of the output that games and videos are heard from.
    fn with_output<T>(work: impl FnOnce(&IAudioEndpointVolume) -> Result<T>) -> std::result::Result<T, String> {
        let _com = Com::start();
        let run = || {
            // SAFETY: objects made and used on a thread where COM is on, and let go when this
            // ends, before it is off.
            unsafe {
                let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let output = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
                let endpoint: IAudioEndpointVolume = output.Activate(CLSCTX_ALL, None)?;
                work(&endpoint)
            }
        };
        // An error of Windows may hold an object too: only its words go out of here
        run().map_err(|error| error.to_string())
    }

    fn read(endpoint: &IAudioEndpointVolume) -> Result<Volume> {
        // SAFETY: plain questions to a live object.
        unsafe {
            Ok(Volume {
                percent: to_percent(endpoint.GetMasterVolumeLevelScalar()?),
                muted: endpoint.GetMute()?.as_bool(),
            })
        }
    }

    pub(super) fn volume() -> std::result::Result<Volume, String> {
        with_output(read)
    }

    pub(super) fn set_volume(wanted: Volume) -> std::result::Result<Volume, String> {
        with_output(|endpoint| {
            let now = read(endpoint)?;
            // SAFETY: a number within the bounds the call has, and no context to tell others.
            unsafe {
                // Left alone when it is the same: what is between two whole numbers is not lost
                if now.percent != wanted.percent {
                    endpoint.SetMasterVolumeLevelScalar(to_level(wanted.percent), null())?;
                }
                if now.muted != wanted.muted {
                    endpoint.SetMute(wanted.muted, null())?;
                }
            }
            read(endpoint)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_of_the_system_and_the_one_people_read_agree() {
        for percent in 0..=100 {
            assert_eq!(to_percent(to_level(percent)), percent);
        }
        assert_eq!((to_percent(0.004), to_percent(0.256), to_percent(0.999)), (0, 26, 100));
    }

    #[test]
    fn nothing_goes_beyond_the_ends() {
        assert_eq!((to_percent(-0.5), to_percent(7.0), to_percent(f32::NAN)), (0, 100, 0));
        assert_eq!(to_level(255), 1.0);
    }

    /// Setting what it already is changes nothing: it is safe on the machine of whoever runs it.
    /// A machine without an output has no volume, and says so instead of failing.
    #[cfg(windows)]
    #[test]
    fn the_volume_set_as_it_is_stays_as_it_is() {
        match volume() {
            Some(now) => assert_eq!(set_volume(now), Ok(now)),
            None => assert!(set_volume(Volume { percent: 10, muted: false }).is_err()),
        }
    }
}
