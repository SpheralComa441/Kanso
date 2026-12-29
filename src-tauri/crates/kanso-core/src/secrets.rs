//! Keeps small secrets (the sign-in tokens of the store accounts) readable by the current user
//! of this computer only.
//!
//! On Windows the bytes go through the Data Protection API (`CryptProtectData`): they are
//! encrypted with a key Windows derives from the user's own sign-in, so the file they end up
//! in is useless on another PC or to another user of this one. Nothing has to be remembered
//! or typed, and Kanso never holds the key.
//!
//! On a Mac the bytes are encrypted by Kanso (AES-256-GCM) with a random key of its own, which
//! is in the user's login keychain and nowhere else. The key is put there and read back by
//! Apple's own `/usr/bin/security` (see `security_tool`), not by Kanso through the keychain's
//! functions: macOS ties an item to the exact build of the program that made it when that program
//! has no Apple certificate, and would ask the user again after every update of Kanso. An item
//! of `security` is tied to `security`, which does not change with Kanso. What this protects from
//! is what DPAPI protects from: another user, a copy of the file, a stolen backup. Not another
//! program run by the same user, which can ask `security` as Kanso does.
//!
//! On other systems, where Kanso is merely built and tested, the bytes are kept as they are and
//! labelled as such ([`Scheme::Plain`]). Every build refuses the schemes of the others.

use serde::{Deserialize, Serialize};

/// How protected bytes were produced, stored next to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// Windows Data Protection API, current user.
    Dpapi,
    /// AES-256-GCM with the key in the login keychain of a Mac.
    Keychain,
    /// Not protected: development builds on other systems.
    Plain,
}

/// The scheme this build protects with.
pub const SCHEME: Scheme = if cfg!(target_os = "windows") {
    Scheme::Dpapi
} else if cfg!(target_os = "macos") {
    Scheme::Keychain
} else {
    Scheme::Plain
};

/// Why bytes were not protected, or not given back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// The system did not hand over the key: the keychain is locked, or nobody answered what it
    /// asked. It says nothing about the bytes, which can be read once it does.
    KeyUnavailable(String),
    /// These bytes cannot be read, now or later: another user's, another computer's, damaged.
    Failed(String),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::KeyUnavailable(why) | Self::Failed(why) => f.write_str(why),
        }
    }
}

/// Protects `secret` for the current user. On a Mac this may wait for the user, whom macOS asks
/// to unlock the keychain: not for the main thread, and neither is [`unprotect`].
///
/// `owner` says whose secret it is. On a Mac the bytes come back only when the same is said:
/// moved to another store in the file, a token is not sent to the wrong one. The other systems
/// do not look at it: what Kanso protected on Windows until now does not have it.
pub fn protect(secret: &[u8], owner: &str) -> Result<Vec<u8>, SecretError> {
    #[cfg(test)]
    testing::key_is_available()?;
    platform::protect(secret, owner)
}

/// Gives back what [`protect`] was given, when `scheme` is the one this build uses and the
/// bytes were protected by this same user.
pub fn unprotect(protected: &[u8], owner: &str, scheme: Scheme) -> Result<Vec<u8>, SecretError> {
    if scheme != SCHEME {
        return Err(SecretError::Failed("protected with a scheme this build does not use".to_string()));
    }
    #[cfg(test)]
    testing::key_is_available()?;
    platform::unprotect(protected, owner)
}

/// Gives back bytes another program protected for the current Windows user with the same
/// Data Protection API (and no extra secret of its own): Windows returns them to any program
/// that user runs. On other systems, which have no such thing, the bytes come back as they are.
pub fn unprotect_for_this_user(protected: &[u8]) -> Result<Vec<u8>, SecretError> {
    #[cfg(target_os = "windows")]
    {
        platform::unprotect(protected, "")
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(protected.to_vec())
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::SecretError;
    use std::ptr;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::System::Memory::LocalFree;

    fn blob_of(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, SecretError> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(bytes.len())
                .map_err(|_| SecretError::Failed("too large to protect".to_string()))?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }

    /// Copies what Windows allocated for `blob` and frees it.
    fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if blob.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: on success the API returns a buffer of `cbData` bytes at `pbData`, owned by
        // the caller and to be released with LocalFree; it is read once and freed once.
        unsafe {
            let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
            LocalFree(blob.pbData as isize);
            bytes
        }
    }

    pub fn protect(secret: &[u8], _owner: &str) -> Result<Vec<u8>, SecretError> {
        let input = blob_of(secret)?;
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: `input` points at `secret`, which outlives the call and is only read; the
        // optional parameters are null; `output` is a valid place for the result.
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            // SAFETY: reads the calling thread's last error code
            return Err(SecretError::Failed(format!("CryptProtectData failed ({})", unsafe { GetLastError() })));
        }
        Ok(take(output))
    }

    pub fn unprotect(protected: &[u8], _owner: &str) -> Result<Vec<u8>, SecretError> {
        let input = blob_of(protected)?;
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: as in `protect`
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            // SAFETY: reads the calling thread's last error code
            return Err(SecretError::Failed(format!("CryptUnprotectData failed ({})", unsafe { GetLastError() })));
        }
        Ok(take(output))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::keychain::{open, seal, Keeper};
    use super::SecretError;

    #[cfg(not(test))]
    use super::security_tool::SecurityTool as Source;
    /// The tests have a key of their own and leave the user's keychain alone.
    #[cfg(test)]
    use super::testing::FixedKey as Source;

    static KEEPER: Keeper = Keeper::new(super::keychain::ASK_AGAIN_AFTER);

    pub fn protect(secret: &[u8], owner: &str) -> Result<Vec<u8>, SecretError> {
        seal(&KEEPER.key_or_new(&Source)?, owner, secret)
    }

    pub fn unprotect(protected: &[u8], owner: &str) -> Result<Vec<u8>, SecretError> {
        match KEEPER.key(&Source)? {
            Some(key) => open(&key, owner, protected),
            None => Err(SecretError::Failed("the keychain has no key of Kanso's".to_string())),
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::SecretError;

    pub fn protect(secret: &[u8], _owner: &str) -> Result<Vec<u8>, SecretError> {
        Ok(secret.to_vec())
    }

    pub fn unprotect(protected: &[u8], _owner: &str) -> Result<Vec<u8>, SecretError> {
        Ok(protected.to_vec())
    }
}

/// Kanso's key and what is done with it, wherever it is kept: the rules of the Mac, tested on
/// every system.
#[cfg(any(target_os = "macos", test))]
mod keychain {
    use super::SecretError;
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
    use ring::rand::{SecureRandom, SystemRandom};
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::{Duration, Instant};

    pub(super) type Key = [u8; 32];

    /// How long a keychain that did not give the key is left alone: each question may put a
    /// window of macOS in front of the user, and several readings follow one another.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) const ASK_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);

    /// Where the key is kept.
    pub(super) trait Keychain {
        /// The key, or `None` when the keychain says there is none. Anything else is an error:
        /// a key taken for missing would be replaced, and what it protects lost.
        fn read(&self) -> Result<Option<Key>, String>;
        /// Adds a key where there is none. One already there stays, and is no error.
        fn add(&self, key: &Key) -> Result<(), String>;
    }

    enum Held {
        NotAsked,
        Key(Key),
        /// There was none or, with the reason, it was not given.
        Without { at: Instant, refused: Option<String> },
    }

    /// Asks the keychain once and remembers the key until Kanso quits. One question at a time:
    /// whoever comes meanwhile waits for the same answer.
    pub(super) struct Keeper {
        held: Mutex<Held>,
        ask_again_after: Duration,
    }

    impl Keeper {
        pub(super) const fn new(ask_again_after: Duration) -> Self {
            Self { held: Mutex::new(Held::NotAsked), ask_again_after }
        }

        /// The key to read with, `None` when there is none. It never makes one: with a new key
        /// nothing protected before could be read.
        pub(super) fn key(&self, keychain: &impl Keychain) -> Result<Option<Key>, SecretError> {
            let mut held = self.held();
            match &*held {
                Held::Key(key) => Ok(Some(*key)),
                Held::Without { at, refused } if at.elapsed() < self.ask_again_after => match refused {
                    Some(why) => Err(SecretError::KeyUnavailable(why.clone())),
                    None => Ok(None),
                },
                _ => ask(&mut held, keychain),
            }
        }

        /// The key to protect with, made now when the keychain says there is none. The user is
        /// signing in: the keychain is asked whatever it answered before.
        pub(super) fn key_or_new(&self, keychain: &impl Keychain) -> Result<Key, SecretError> {
            let mut held = self.held();
            if let Held::Key(key) = &*held {
                return Ok(*key);
            }
            if let Some(key) = ask(&mut held, keychain)? {
                return Ok(key);
            }
            let mut made: Key = [0; 32];
            SystemRandom::new()
                .fill(&mut made)
                .map_err(|_| SecretError::Failed("the system gave no random numbers".to_string()))?;
            keychain.add(&made).map_err(SecretError::KeyUnavailable)?;
            // The key is what the keychain gives back, not what it was sent
            ask(&mut held, keychain)?
                .ok_or_else(|| SecretError::KeyUnavailable("the keychain did not keep the key".to_string()))
        }

        fn held(&self) -> MutexGuard<'_, Held> {
            self.held.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    fn ask(held: &mut Held, keychain: &impl Keychain) -> Result<Option<Key>, SecretError> {
        let answer = keychain.read();
        *held = match &answer {
            Ok(Some(key)) => Held::Key(*key),
            Ok(None) => Held::Without { at: Instant::now(), refused: None },
            Err(why) => Held::Without { at: Instant::now(), refused: Some(why.clone()) },
        };
        answer.map_err(SecretError::KeyUnavailable)
    }

    fn cipher(key: &Key) -> Result<LessSafeKey, SecretError> {
        UnboundKey::new(&AES_256_GCM, key)
            .map(LessSafeKey::new)
            .map_err(|_| SecretError::Failed("not a key".to_string()))
    }

    /// `secret` encrypted with `key`: a random nonce, then the bytes, then what tells whether
    /// they, or the `owner` they were sealed for, were changed.
    pub(super) fn seal(key: &Key, owner: &str, secret: &[u8]) -> Result<Vec<u8>, SecretError> {
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| SecretError::Failed("the system gave no random numbers".to_string()))?;
        let mut sealed = secret.to_vec();
        cipher(key)?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(owner.as_bytes()), &mut sealed)
            .map_err(|_| SecretError::Failed("could not be encrypted".to_string()))?;
        Ok([&nonce[..], &sealed].concat())
    }

    pub(super) fn open(key: &Key, owner: &str, protected: &[u8]) -> Result<Vec<u8>, SecretError> {
        let not_ours = || SecretError::Failed("not protected with the key of this user's Kanso".to_string());
        let (nonce, sealed) = protected.split_at_checked(NONCE_LEN).ok_or_else(not_ours)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| not_ours())?;
        let mut bytes = sealed.to_vec();
        let length = cipher(key)?
            .open_in_place(nonce, Aad::from(owner.as_bytes()), &mut bytes)
            .map_err(|_| not_ours())?
            .len();
        bytes.truncate(length);
        Ok(bytes)
    }
}

/// The login keychain, through Apple's own program for it.
#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
mod security_tool {
    use super::keychain::{Key, Keychain};
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// By its full path: nothing else of that name can take its place.
    const PROGRAM: &str = "/usr/bin/security";
    const READ: [&str; 6] = ["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"];
    const SERVICE: &str = "com.kanso.launcher";
    const ACCOUNT: &str = "accounts-key";
    /// Its exit codes are the last byte of the errors of the keychain.
    const NOT_FOUND: i32 = 44;
    const ALREADY_THERE: i32 = 45;
    /// How long the user has to answer when macOS asks for the password of a locked keychain.
    const LIMIT: Duration = Duration::from_secs(60);
    const LOOK: Duration = Duration::from_millis(10);

    pub(super) struct SecurityTool;

    impl Keychain for SecurityTool {
        fn read(&self) -> Result<Option<Key>, String> {
            let (code, said) = run(PROGRAM, &READ, "", LIMIT)?;
            key_in(code, &said)
        }

        fn add(&self, key: &Key) -> Result<(), String> {
            // It reads the command from its input: arguments can be seen by every program
            match run(PROGRAM, &["-i"], &command_to_add(key), LIMIT)?.0 {
                0 | ALREADY_THERE => Ok(()),
                code => Err(refused(code)),
            }
        }
    }

    fn refused(code: i32) -> String {
        format!("the keychain did not answer as expected ({code})")
    }

    /// What the answer to [`READ`] means. Nothing of it goes in the errors: it may be the key.
    fn key_in(code: i32, said: &str) -> Result<Option<Key>, String> {
        match code {
            0 => STANDARD
                .decode(said.trim())
                .ok()
                .and_then(|bytes| bytes.try_into().ok())
                .map(Some)
                .ok_or_else(|| "what the keychain holds in Kanso's name is not a key".to_string()),
            NOT_FOUND => Ok(None),
            code => Err(refused(code)),
        }
    }

    /// One line, and short: `security` runs what is beyond 4095 bytes as another command. No
    /// `-U`, which would replace a key that is there.
    fn command_to_add(key: &Key) -> String {
        format!("add-generic-password -s {SERVICE} -a {ACCOUNT} -l Kanso -w {}\n", STANDARD.encode(key))
    }

    /// Runs a program that says little, giving it `input`, for no longer than `limit`: its exit
    /// code and what it wrote.
    fn run(program: &str, arguments: &[&str], input: &str, limit: Duration) -> Result<(i32, String), String> {
        let mut child = Command::new(program)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("{program}: {error}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            // One that ended without reading says why with its code
            let _ = stdin.write_all(input.as_bytes());
        }
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if start.elapsed() < limit => std::thread::sleep(LOOK),
                still_there => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(match still_there {
                        Err(error) => format!("{program}: {error}"),
                        _ => "the keychain did not answer in time".to_string(),
                    });
                }
            }
        };
        let mut said = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_string(&mut said);
        }
        // Ended by a signal, it has no code
        Ok((status.code().unwrap_or(-1), said))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_the_code_for_not_found_means_that_there_is_no_key() {
            assert_eq!(key_in(NOT_FOUND, ""), Ok(None));
            // Refused, locked with nobody to ask, cancelled, ended by a signal
            for code in [1, 36, 51, 128, -1] {
                assert!(key_in(code, "").is_err(), "{code}");
            }
        }

        #[test]
        fn the_key_that_is_added_is_the_one_read_back() {
            let key: Key = std::array::from_fn(|i| (i * 7) as u8);
            let command = command_to_add(&key);
            let written = command.trim_end().rsplit(' ').next().unwrap();
            assert_eq!(key_in(0, &format!("{written}\n")), Ok(Some(key)));
        }

        #[test]
        fn what_is_not_a_key_is_an_error_that_does_not_repeat_it() {
            for said in ["", "c2VjcmV0", "not base64 at all"] {
                let error = key_in(0, said).unwrap_err();
                assert!(said.is_empty() || !error.contains(said), "{error}");
            }
        }

        #[test]
        fn the_key_is_typed_as_one_short_command_and_is_never_an_argument() {
            let command = command_to_add(&[0xff; 32]);
            assert!(command.len() < 4096);
            assert!(command.ends_with('\n') && command.matches('\n').count() == 1);
            // A key that is there is never replaced
            assert!(!command.split(' ').any(|word| word == "-U"));
            assert_eq!(READ.last(), Some(&"-w"));
        }

        /// Any program but `security` will do: the user's keychain is left alone.
        #[test]
        fn a_program_is_heard_and_one_that_does_not_end_is_ended() {
            let limit = Duration::from_secs(20);
            assert_eq!(run("/bin/cat", &[], "typed", limit), Ok((0, "typed".to_string())));
            assert_eq!(run("/bin/sh", &["-c", "exit 44"], "", limit), Ok((NOT_FOUND, String::new())));
            assert!(run("/no/such/program", &[], "", limit).is_err());
            let start = Instant::now();
            assert!(run("/bin/sleep", &["60"], "", Duration::from_millis(100)).is_err());
            assert!(start.elapsed() < limit);
        }
    }
}

/// What the tests of the accounts need of the key: one that is always there, and a keychain that
/// does not open.
#[cfg(test)]
pub(crate) mod testing {
    use super::SecretError;
    use std::cell::Cell;

    thread_local! {
        static LOCKED: Cell<bool> = const { Cell::new(false) };
    }

    /// Runs `work` as if the system did not give the key.
    pub(crate) fn with_the_keychain_locked<T>(work: impl FnOnce() -> T) -> T {
        LOCKED.set(true);
        let done = work();
        LOCKED.set(false);
        done
    }

    pub(super) fn key_is_available() -> Result<(), SecretError> {
        if LOCKED.get() {
            return Err(SecretError::KeyUnavailable("locked by a test".to_string()));
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub(super) struct FixedKey;

    #[cfg(target_os = "macos")]
    impl super::keychain::Keychain for FixedKey {
        fn read(&self) -> Result<Option<super::keychain::Key>, String> {
            Ok(Some([7; 32]))
        }

        fn add(&self, _: &super::keychain::Key) -> Result<(), String> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_protected_comes_back_for_the_same_user() {
        let secret = "eg1~a-refresh-token-with-ünïcödé".as_bytes();
        let protected = protect(secret, "epic").expect("protects");
        assert_eq!(unprotect(&protected, "epic", SCHEME).expect("unprotects"), secret);
        assert_eq!(unprotect(&protect(b"", "epic").unwrap(), "epic", SCHEME).unwrap(), b"");
    }

    /// On Windows and on a Mac (this runs in CI there) the protected bytes are not the secret, and
    /// bytes that were tampered with or never protected are refused.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn the_system_really_encrypts_and_refuses_what_it_did_not_produce() {
        let secret = b"a refresh token that must not be readable in the file";
        let protected = protect(secret, "epic").unwrap();
        assert!(!protected.windows(secret.len()).any(|window| window == secret));
        assert!(protected.len() > secret.len());

        let mut tampered = protected.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(unprotect(&tampered, "epic", SCHEME).is_err());
        assert!(unprotect(secret, "epic", SCHEME).is_err());
    }

    #[test]
    fn bytes_labelled_with_another_scheme_are_refused() {
        for scheme in [Scheme::Dpapi, Scheme::Keychain, Scheme::Plain] {
            if scheme != SCHEME {
                assert!(matches!(unprotect(b"anything", "epic", scheme), Err(SecretError::Failed(_))), "{scheme:?}");
            }
        }
    }

    #[test]
    fn the_schemes_have_the_names_written_in_the_accounts_file() {
        let names = [Scheme::Dpapi, Scheme::Keychain, Scheme::Plain].map(|scheme| serde_json::to_string(&scheme).unwrap());
        assert_eq!(names, ["\"dpapi\"", "\"keychain\"", "\"plain\""]);
    }

    /// The rules for the key of the Mac, with a keychain that does what the test says.
    mod of_the_key {
        use super::super::keychain::{open, seal, Keeper, Key, Keychain};
        use super::super::SecretError;
        use std::cell::{Cell, RefCell};
        use std::time::Duration;

        const LONG: Duration = Duration::from_secs(3600);

        #[derive(Default)]
        struct Fake {
            key: Cell<Option<Key>>,
            locked: Cell<bool>,
            /// Adding succeeds and nothing is there afterwards.
            forgets: bool,
            /// Another Kanso adds its own key just before this one does.
            taken_by: Option<Key>,
            asked: RefCell<Vec<&'static str>>,
        }

        impl Keychain for Fake {
            fn read(&self) -> Result<Option<Key>, String> {
                self.asked.borrow_mut().push("read");
                if self.locked.get() {
                    return Err("locked".to_string());
                }
                Ok(self.key.get())
            }

            fn add(&self, key: &Key) -> Result<(), String> {
                self.asked.borrow_mut().push("add");
                if !self.forgets {
                    self.key.set(self.taken_by.or(Some(*key)));
                }
                Ok(())
            }
        }

        impl Fake {
            fn asked(&self) -> String {
                self.asked.take().join(" ")
            }
        }

        #[test]
        fn the_first_sign_in_makes_the_key_and_reads_it_back() {
            let (keychain, keeper) = (Fake::default(), Keeper::new(LONG));
            let key = keeper.key_or_new(&keychain).unwrap();
            assert_eq!(keychain.asked(), "read add read");
            assert_eq!(keychain.key.get(), Some(key));
            assert_ne!(key, [0; 32]);
            // From then on it is remembered
            assert_eq!(keeper.key(&keychain), Ok(Some(key)));
            assert_eq!(keeper.key_or_new(&keychain), Ok(key));
            assert_eq!(keychain.asked(), "");
            // Another start of Kanso finds the same
            assert_eq!(Keeper::new(LONG).key_or_new(&keychain), Ok(key));
            assert_eq!(keychain.asked(), "read");
        }

        #[test]
        fn reading_never_makes_a_key() {
            let (keychain, keeper) = (Fake::default(), Keeper::new(Duration::ZERO));
            assert_eq!(keeper.key(&keychain), Ok(None));
            assert_eq!(keeper.key(&keychain), Ok(None));
            assert_eq!(keychain.asked(), "read read");
            assert_eq!(keychain.key.get(), None);
        }

        #[test]
        fn a_locked_keychain_is_not_an_empty_one() {
            let (keychain, keeper) = (Fake::default(), Keeper::new(LONG));
            keychain.key.set(Some([1; 32]));
            keychain.locked.set(true);
            assert_eq!(keeper.key_or_new(&keychain), Err(SecretError::KeyUnavailable("locked".to_string())));
            assert_eq!(keychain.asked(), "read", "no key is made in place of one that cannot be read");
            assert_eq!(keychain.key.get(), Some([1; 32]));
        }

        #[test]
        fn a_keychain_that_does_not_open_is_not_asked_over_and_over() {
            let (keychain, keeper) = (Fake::default(), Keeper::new(LONG));
            keychain.key.set(Some([1; 32]));
            keychain.locked.set(true);
            for _ in 0..5 {
                assert_eq!(keeper.key(&keychain), Err(SecretError::KeyUnavailable("locked".to_string())));
            }
            assert_eq!(keychain.asked(), "read");
            // The user unlocks it and signs in: that asks at once, and settles the rest
            keychain.locked.set(false);
            assert!(keeper.key(&keychain).is_err());
            assert_eq!(keeper.key_or_new(&keychain), Ok([1; 32]));
            assert_eq!(keeper.key(&keychain), Ok(Some([1; 32])));
            assert_eq!(keychain.asked(), "read");
        }

        #[test]
        fn a_keychain_that_did_not_open_is_asked_again_later() {
            let (keychain, keeper) = (Fake::default(), Keeper::new(Duration::ZERO));
            keychain.key.set(Some([1; 32]));
            keychain.locked.set(true);
            assert!(keeper.key(&keychain).is_err());
            keychain.locked.set(false);
            assert_eq!(keeper.key(&keychain), Ok(Some([1; 32])));
        }

        #[test]
        fn a_key_the_keychain_did_not_keep_protects_nothing() {
            let keychain = Fake { forgets: true, ..Fake::default() };
            assert!(matches!(Keeper::new(LONG).key_or_new(&keychain), Err(SecretError::KeyUnavailable(_))));
        }

        #[test]
        fn the_key_that_is_in_the_keychain_wins_over_the_one_just_made() {
            let keychain = Fake { taken_by: Some([9; 32]), ..Fake::default() };
            assert_eq!(Keeper::new(LONG).key_or_new(&keychain), Ok([9; 32]));
        }

        #[test]
        fn what_was_sealed_opens_with_its_key_alone_and_only_untouched() {
            let secret = b"a refresh token that must not be readable in the file";
            let sealed = seal(&[1; 32], "epic", secret).unwrap();
            assert!(!sealed.windows(8).any(|window| secret.windows(8).any(|part| part == window)));
            assert_eq!(open(&[1; 32], "epic", &sealed).unwrap(), secret);
            assert_ne!(seal(&[1; 32], "epic", secret).unwrap(), sealed, "never twice the same bytes");

            assert!(matches!(open(&[2; 32], "epic", &sealed), Err(SecretError::Failed(_))));
            assert!(open(&[1; 32], "gog", &sealed).is_err(), "sealed for another store");
            for position in [0, sealed.len() / 2, sealed.len() - 1] {
                let mut tampered = sealed.clone();
                tampered[position] ^= 1;
                assert!(open(&[1; 32], "epic", &tampered).is_err(), "{position}");
            }
            for short in [&b""[..], b"short", &sealed[..12]] {
                assert!(open(&[1; 32], "epic", short).is_err());
            }
        }
    }
}
