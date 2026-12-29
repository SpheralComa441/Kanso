//! Putting a new version of Kanso in the place of the running one, on a Mac.
//!
//! [`crate::updater`] has downloaded it and checked its SHA-256 sum. There is no installer to
//! hand it to, so Kanso does the rest: it unpacks the new app next to its own, checks it,
//! exchanges the two, and leaves behind a small helper that opens the new one once this process
//! has ended. Until the exchange nothing of the installed app is touched, and the exchange can be
//! undone.
//!
//! No administrator's password is ever asked for: where this account may not replace Kanso, the
//! user is told so before anything is downloaded.

use crate::i18n::T;
use crate::mac_bundle;
use std::ffi::{CString, OsStr};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

/// Followed by the id of the process that is updating. Hidden in the Finder, being a dot file.
const STAGING_PREFIX: &str = ".Kanso-update-";

/// Waits for Kanso (`$1`) to end, however long it takes: it may still be writing a backup. Giving
/// up would leave the user with no Kanso open, and so would opening the new one too soon: Kanso
/// quits at once when it finds another one running. Then opens the app at `$2`, and deletes
/// the folder with the previous version (`$3`). An app that macOS refuses to open twice in a row
/// is taken away and the previous one put back; whatever fails, an app is left at `$2`.
/// `open -n`, because plain `open` may still see the process that has just ended.
const RELAUNCH: &str = r#"
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
start() { "$4" -n "$2"; }
if ! start "$@" && ! { sleep 1; start "$@"; }; then
  mv "$2" "$3/failed.app" && mv "$3/Kanso.app" "$2"
  [ -d "$2" ] || mv "$3/failed.app" "$2"
  start "$@"
fi
[ -d "$2" ] && rm -rf "$3"
"#;

/// The app being replaced, and a folder next to it (so on the same disk) where the new one is
/// prepared.
#[derive(Debug)]
pub struct BundleUpdate {
    bundle: PathBuf,
    staging: PathBuf,
    /// The staging folder holds the previous version, which only the helper may delete.
    exchanged: bool,
}

impl BundleUpdate {
    /// Finds the running app and makes sure that it can be replaced where it is.
    pub fn prepare() -> Result<Self, String> {
        let exe = running_program().map_err(failed)?;
        Self::prepare_for(&exe)
    }

    fn prepare_for(exe: &Path) -> Result<Self, String> {
        // Only a development build runs outside an app
        let bundle = mac_bundle::enclosing_app(exe).ok_or_else(|| failed(exe.display()))?;
        let folder = bundle.parent().ok_or_else(|| failed(exe.display()))?;
        // macOS runs a downloaded app that was never moved from a read-only place of its own
        if bundle.components().any(|part| part.as_os_str() == "AppTranslocation") {
            return Err(T::UpdateMoveToApplications.s().to_string());
        }
        remove_stale_staging(folder);
        let staging = folder.join(format!("{STAGING_PREFIX}{}", std::process::id()));
        fs::create_dir(&staging).map_err(|e| cannot_replace(&e, folder))?;
        let update = Self { staging, exchanged: false, bundle };
        // The folder may be open to this account and the app, put there by another one, not
        may_write(&update.bundle).map_err(|e| cannot_replace(&e, folder_of(&update.bundle)))?;
        Ok(update)
    }

    /// Unpacks the downloaded `archive`, checks that it holds Kanso `version`, whole and fit for
    /// this Mac, and exchanges it with the installed app.
    pub fn install(&mut self, archive: &Path, identifier: &str, version: &str) -> Result<(), String> {
        run(Command::new("/usr/bin/tar").arg("-xzf").arg(archive).arg("-C").arg(&self.staging))
            .map_err(failed)?;
        let fresh = self.staged_app();
        if !fs::symlink_metadata(&fresh).map_err(failed)?.is_dir() {
            return Err(failed(fresh.display()));
        }
        // Not left to macOS, which opens a damaged app that is not marked as downloaded
        run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&fresh))
            .map_err(failed)?;
        let app = mac_bundle::read(&fresh).ok_or_else(|| failed(fresh.display()))?;
        if app.id.as_deref() != Some(identifier) || app.version.as_deref() != Some(version) {
            return Err(T::UpdateVersionMismatch.s().to_string());
        }
        if let Some(minimum) = app.minimum_system {
            let here = run(Command::new("/usr/bin/sw_vers").arg("-productVersion")).map_err(failed)?;
            if !is_recent_enough(&here, &minimum) {
                return Err(T::UpdateNeedsNewerMacOs.s().replace("{version}", &minimum));
            }
        }
        let swap = swap_is_safe(team_of(&self.bundle).as_deref(), team_of(&fresh).as_deref());

        // Everything is in order. tar hands the archive's mark of a downloaded file on to what it
        // unpacks: with it macOS would ask the user to approve Kanso all over again.
        run(Command::new("/usr/bin/xattr").args(["-dr", "com.apple.quarantine"]).arg(&fresh))
            .map_err(failed)?;
        // A new date makes macOS read the app's icon and version again
        let _ = fs::File::open(&fresh).and_then(|app| app.set_modified(SystemTime::now()));
        exchange(&fresh, &self.bundle, &self.spare(), swap)
            .map_err(|e| cannot_replace(&e, folder_of(&self.bundle)))?;
        self.exchanged = true;
        Ok(())
    }

    /// Leaves behind the helper that opens the new version once this process has ended.
    pub fn relaunch_after_exit(&self) -> io::Result<()> {
        self.helper(std::process::id(), "/usr/bin/open".as_ref()).spawn().map(drop)
    }

    fn helper(&self, pid: u32, open: &OsStr) -> Command {
        let mut helper = Command::new("/bin/sh");
        helper
            .args(["-c", RELAUNCH, "kanso-relaunch"])
            .arg(pid.to_string())
            .arg(&self.bundle)
            .arg(&self.staging)
            .arg(open)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // macOS may end the processes of an app's own group together with it
            .process_group(0);
        helper
    }

    /// Puts the previous version back, when the helper could not be started.
    pub fn roll_back(&mut self) {
        // Two renames, which are allowed wherever the exchange was
        if self.exchanged && exchange(&self.staged_app(), &self.bundle, &self.spare(), false).is_ok() {
            self.exchanged = false;
        }
    }

    /// The new version, and after the exchange the previous one. The archive always holds
    /// `Kanso.app`, while the user may have given the installed app another name.
    fn staged_app(&self) -> PathBuf {
        self.staging.join("Kanso.app")
    }

    fn spare(&self) -> PathBuf {
        self.staging.join("previous.app")
    }
}

impl Drop for BundleUpdate {
    fn drop(&mut self) {
        if !self.exchanged {
            let _ = fs::remove_dir_all(&self.staging);
        }
    }
}

/// Deletes what an update left next to the running app, whether it was interrupted or the helper
/// has not got to it yet. Called on startup.
pub fn cleanup_staging() {
    let running = running_program().ok().and_then(|exe| mac_bundle::enclosing_app(&exe));
    if let Some(folder) = running.as_deref().and_then(Path::parent) {
        remove_stale_staging(folder);
    }
}

fn running_program() -> io::Result<PathBuf> {
    std::env::current_exe()?.canonicalize()
}

fn folder_of(bundle: &Path) -> &Path {
    bundle.parent().unwrap_or(bundle)
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("{}: {error}", T::UpdateInstallFailed.s())
}

/// Why Kanso cannot be replaced in `folder`, and what the user can do about it. An app already in
/// Applications must not be told to move there.
fn cannot_replace(error: &io::Error, folder: &Path) -> String {
    match error.kind() {
        io::ErrorKind::ReadOnlyFilesystem => T::UpdateMoveToApplications.s().to_string(),
        io::ErrorKind::PermissionDenied => {
            T::UpdateNotAllowed.s().replace("{folder}", &folder.display().to_string())
        }
        _ => failed(error),
    }
}

/// Moving an app to another folder takes the right to write in the app too, not only next to it.
fn may_write(bundle: &Path) -> io::Result<()> {
    let path = CString::new(bundle.as_os_str().as_bytes())?;
    // SAFETY: a NUL-terminated path that outlives the call, which only reads it.
    match unsafe { libc::access(path.as_ptr(), libc::W_OK) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Deletes the staging folders in `folder` whose update is over. Two people can use the same
/// Kanso, each with their own session open: a folder whose process is alive is somebody's.
fn remove_stale_staging(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.strip_prefix(STAGING_PREFIX)?.parse().ok()) else {
            continue;
        };
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) && !is_another_process(pid) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn is_another_process(pid: libc::pid_t) -> bool {
    if pid <= 0 || pid.unsigned_abs() == std::process::id() {
        return false;
    }
    // SAFETY: signal 0 sends nothing, it only asks whether the process is there.
    let answer = unsafe { libc::kill(pid, 0) };
    // One of another account is there, but not ours to signal
    answer == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Whether the two apps may trade places in one step. macOS watches over the apps signed by a
/// developer team: one that changes them without being of that team is stopped, or the user is
/// asked. The case is the first Kanso signed with a certificate, installed by one that is only
/// signed ad hoc: there the app is moved with two plain renames, which are let through. This is
/// the rule of Sparkle, the updater most Mac apps use (`SUPlainInstaller.m`).
fn swap_is_safe(installed: Option<&str>, fresh: Option<&str>) -> bool {
    fresh.is_none() || fresh == installed
}

/// The developer team an app is signed by; `None` for an ad-hoc signature.
fn team_of(bundle: &Path) -> Option<String> {
    let out = Command::new("/usr/bin/codesign").arg("-dv").arg(bundle).stdin(Stdio::null()).output().ok()?;
    team_in(&String::from_utf8_lossy(&out.stderr))
}

fn team_in(description: &str) -> Option<String> {
    let team = description.lines().find_map(|line| line.strip_prefix("TeamIdentifier="))?.trim();
    (!team.is_empty() && team != "not set").then(|| team.to_string())
}

/// Exchanges the two apps: in one step, or with two renames, undoing the first if the second
/// fails. Either way the previous version ends up at `fresh`.
fn exchange(fresh: &Path, bundle: &Path, spare: &Path, swap: bool) -> io::Result<()> {
    if swap {
        let from = CString::new(fresh.as_os_str().as_bytes())?;
        let to = CString::new(bundle.as_os_str().as_bytes())?;
        // SAFETY: two NUL-terminated paths that outlive the call, which only reads them.
        if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) } == 0 {
            return Ok(());
        }
        // A disk that is not Apple's may not know how to swap
    }
    fs::rename(bundle, spare)?;
    if let Err(err) = fs::rename(fresh, bundle) {
        let _ = fs::rename(spare, bundle);
        return Err(err);
    }
    // The new version is in place: a previous one left under the other name is no failure
    let _ = fs::rename(spare, fresh);
    Ok(())
}

/// Whether macOS `here` ("14.6.1") is at least `minimum` ("14.0").
fn is_recent_enough(here: &str, minimum: &str) -> bool {
    let numbers = |version: &str| -> Vec<u32> {
        let mut numbers: Vec<u32> = version.trim().split('.').map(|part| part.parse().unwrap_or(0)).collect();
        numbers.resize(3, 0);
        numbers
    };
    numbers(here) >= numbers(minimum)
}

fn run(command: &mut Command) -> io::Result<String> {
    let out = command.stdin(Stdio::null()).output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mac_bundle::testing;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;
    use tempfile::{tempdir, TempDir};

    const KANSO: &str = "com.kanso.launcher";

    /// An app like Kanso's, signed as the releases are.
    fn kanso(folder: &Path, version: &str, more: &[(&str, &str)]) -> PathBuf {
        let mut info = vec![
            ("CFBundleExecutable", "kanso"),
            ("CFBundleIdentifier", KANSO),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleShortVersionString", version),
        ];
        info.extend(more);
        let app = testing::app(folder, "Kanso", &info);
        run(Command::new("/usr/bin/codesign").args(["--force", "-s", "-"]).arg(&app)).unwrap();
        app
    }

    /// What a release holds for the updater.
    fn pack(folder: &Path) -> PathBuf {
        let archive = folder.join("Kanso_2.0.0_universal.app.tar.gz");
        run(Command::new("/usr/bin/tar").arg("-czf").arg(&archive).arg("-C").arg(folder).arg("Kanso.app"))
            .unwrap();
        archive
    }

    fn version_of(app: &Path) -> String {
        mac_bundle::read(app).unwrap().version.unwrap()
    }

    fn program_of(app: &Path) -> PathBuf {
        app.join("Contents/MacOS/kanso")
    }

    fn is_marked_as_downloaded(app: &Path) -> bool {
        let marks = run(Command::new("/usr/bin/xattr").arg("-r").arg(app)).unwrap();
        marks.contains("com.apple.quarantine")
    }

    /// Kanso 1.0.0 installed in a folder, and the archive of 2.0.0 in another.
    fn installed_and_new() -> (TempDir, PathBuf, TempDir, PathBuf) {
        let (apps, new) = (tempdir().unwrap(), tempdir().unwrap());
        let app = kanso(apps.path(), "1.0.0", &[]);
        kanso(new.path(), "2.0.0", &[]);
        let archive = pack(new.path());
        (apps, app, new, archive)
    }

    fn names_in(folder: &Path) -> Vec<String> {
        fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn the_new_version_takes_the_place_of_the_old_one_which_can_come_back() {
        let (apps, app, _new, archive) = installed_and_new();
        let mut update = BundleUpdate::prepare_for(&program_of(&app)).unwrap();
        update.install(&archive, KANSO, "2.0.0").unwrap();
        assert_eq!(version_of(&app), "2.0.0");
        assert_eq!(version_of(&update.staged_app()), "1.0.0");
        run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&app)).unwrap();
        update.roll_back();
        assert_eq!(version_of(&app), "1.0.0");
        drop(update);
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    #[test]
    fn an_app_the_user_renamed_keeps_its_name() {
        let (apps, app, _new, archive) = installed_and_new();
        let renamed = apps.path().join("Games launcher.app");
        fs::rename(&app, &renamed).unwrap();
        let mut update = BundleUpdate::prepare_for(&program_of(&renamed)).unwrap();
        update.install(&archive, KANSO, "2.0.0").unwrap();
        assert_eq!(version_of(&renamed), "2.0.0");
        assert!(!app.exists());
    }

    #[test]
    fn the_mark_of_a_downloaded_file_goes_only_once_every_check_has_passed() {
        let (_apps, app, _new, archive) = installed_and_new();
        run(Command::new("/usr/bin/xattr").args(["-w", "com.apple.quarantine", "0081;00000000;Safari;"]).arg(&archive))
            .unwrap();
        // Refused, being another version than the one asked for: what was unpacked is still marked
        let mut refused = BundleUpdate::prepare_for(&program_of(&app)).unwrap();
        assert!(refused.install(&archive, KANSO, "3.0.0").is_err());
        assert!(is_marked_as_downloaded(&refused.staged_app()));
        drop(refused);
        let mut update = BundleUpdate::prepare_for(&program_of(&app)).unwrap();
        update.install(&archive, KANSO, "2.0.0").unwrap();
        assert_eq!(version_of(&app), "2.0.0");
        assert!(!is_marked_as_downloaded(&app));
    }

    #[test]
    fn a_damaged_or_mistaken_app_is_refused_and_the_installed_one_is_not_touched() {
        let (apps, app, new, archive) = installed_and_new();
        let install = |archive: &Path, identifier: &str, version: &str| {
            BundleUpdate::prepare_for(&program_of(&app)).unwrap().install(archive, identifier, version)
        };
        assert_eq!(install(&archive, KANSO, "3.0.0").unwrap_err(), T::UpdateVersionMismatch.s());
        assert_eq!(install(&archive, "com.example.other", "2.0.0").unwrap_err(), T::UpdateVersionMismatch.s());
        assert!(install(&new.path().join("missing.tar.gz"), KANSO, "2.0.0").is_err());

        let fresh = new.path().join("Kanso.app");
        fs::write(program_of(&fresh), b"#!/bin/sh\nexit 1\n").unwrap();
        let damaged = install(&pack(new.path()), KANSO, "2.0.0").unwrap_err();
        assert!(damaged.starts_with(T::UpdateInstallFailed.s()), "{damaged}");

        // An archive whose Kanso.app is a link to somewhere else
        fs::remove_dir_all(&fresh).unwrap();
        std::os::unix::fs::symlink(&app, &fresh).unwrap();
        assert!(install(&pack(new.path()), KANSO, "2.0.0").is_err());

        assert_eq!(version_of(&app), "1.0.0");
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    #[test]
    fn a_version_this_macos_cannot_run_is_not_installed() {
        let (apps, new) = (tempdir().unwrap(), tempdir().unwrap());
        let app = kanso(apps.path(), "1.0.0", &[("LSMinimumSystemVersion", "14.0")]);
        kanso(new.path(), "2.0.0", &[("LSMinimumSystemVersion", "999.0")]);
        let mut update = BundleUpdate::prepare_for(&program_of(&app)).unwrap();
        let refused = update.install(&pack(new.path()), KANSO, "2.0.0").unwrap_err();
        assert_eq!(refused, T::UpdateNeedsNewerMacOs.s().replace("{version}", "999.0"));
        assert_eq!(version_of(&app), "1.0.0");

        assert!(is_recent_enough("14.0\n", "14.0"));
        assert!(is_recent_enough("14", "14.0"));
        assert!(is_recent_enough("27.3", "14.6.1"));
        assert!(is_recent_enough("14.10", "14.9"));
        assert!(!is_recent_enough("14.6.1", "15.0"));
        assert!(!is_recent_enough("14.0", "14.0.1"));
    }

    #[test]
    fn the_user_is_told_why_kanso_cannot_be_replaced_where_it_is() {
        let refusal = |exe: &Path| BundleUpdate::prepare_for(exe).unwrap_err();
        let translocated = "/private/var/folders/x/T/AppTranslocation/0A-1B/d/Kanso.app/Contents/MacOS/kanso";
        assert_eq!(refusal(Path::new(translocated)), T::UpdateMoveToApplications.s());
        let disk_image = io::Error::from(io::ErrorKind::ReadOnlyFilesystem);
        assert_eq!(cannot_replace(&disk_image, Path::new("/Volumes/Kanso")), T::UpdateMoveToApplications.s());

        // Already in Applications, but this account may not write there, or not in that app
        let apps = tempdir().unwrap();
        let app = kanso(apps.path(), "1.0.0", &[]);
        let not_allowed = T::UpdateNotAllowed.s().replace("{folder}", &apps.path().display().to_string());
        for closed in [apps.path(), &app] {
            fs::set_permissions(closed, fs::Permissions::from_mode(0o555)).unwrap();
            let refused = refusal(&program_of(&app));
            fs::set_permissions(closed, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(refused, not_allowed);
            assert_eq!(names_in(apps.path()), ["Kanso.app"]);
        }

        let unbundled = refusal(Path::new("/x/target/debug/kanso"));
        assert!(unbundled.starts_with(T::UpdateInstallFailed.s()), "{unbundled}");
    }

    #[test]
    fn two_renames_do_the_same_where_a_swap_is_not_possible() {
        let (apps, app, new, _archive) = installed_and_new();
        let fresh = new.path().join("Kanso.app");
        let spare = new.path().join("previous.app");
        exchange(&fresh, &app, &spare, false).unwrap();
        assert_eq!((version_of(&app), version_of(&fresh)), ("2.0.0".into(), "1.0.0".into()));
        // The second rename fails, having nothing to move: the first is undone
        assert!(exchange(&new.path().join("missing.app"), &app, &spare, true).is_err());
        assert_eq!(version_of(&app), "2.0.0");
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    #[test]
    fn an_app_signed_by_a_team_is_not_swapped_in_by_one_that_is_not() {
        // Today's releases, and those signed by the same team
        assert!(swap_is_safe(None, None));
        assert!(swap_is_safe(Some("ABCDE12345"), Some("ABCDE12345")));
        // The first release signed with a certificate, and one signed by somebody else
        assert!(!swap_is_safe(None, Some("ABCDE12345")));
        assert!(!swap_is_safe(Some("ABCDE12345"), Some("ZYXWV98765")));

        assert_eq!(team_in("Identifier=com.kanso.launcher\nTeamIdentifier=ABCDE12345\n"), Some("ABCDE12345".into()));
        assert_eq!(team_in("Identifier=com.kanso.launcher\nTeamIdentifier=not set\n"), None);
        assert_eq!(team_in(""), None);
        let folder = tempdir().unwrap();
        assert_eq!(team_of(&kanso(folder.path(), "1.0.0", &[])), None);
    }

    /// An `open` for the tests: writes down the version it is asked to open, and fails for the
    /// versions in `broken`. No app is started.
    fn fake_open(folder: &Path, broken: &str) -> PathBuf {
        let open = folder.join("open");
        testing::program(&open);
        let script = format!(
            "#!/bin/sh\nversion=$(/usr/bin/plutil -extract CFBundleShortVersionString raw \"$2/Contents/Info.plist\")\n\
             echo \"$1 $version\" >> '{}/opened'\n[ \"$version\" != '{broken}' ]\n",
            folder.display()
        );
        fs::write(&open, script).unwrap();
        open
    }

    fn updated() -> (TempDir, PathBuf, TempDir, BundleUpdate) {
        let (apps, app, new, archive) = installed_and_new();
        let mut update = BundleUpdate::prepare_for(&program_of(&app)).unwrap();
        update.install(&archive, KANSO, "2.0.0").unwrap();
        (apps, app, new, update)
    }

    #[test]
    fn the_new_version_opens_only_once_the_old_process_has_ended() {
        let (apps, app, new, update) = updated();
        let open = fake_open(new.path(), "none");
        let mut old = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let mut helper = update.helper(old.id(), open.as_os_str()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert!(!new.path().join("opened").exists());
        assert!(helper.try_wait().unwrap().is_none());
        old.kill().unwrap();
        old.wait().unwrap();
        assert!(helper.wait().unwrap().success());
        assert_eq!(fs::read_to_string(new.path().join("opened")).unwrap(), "-n 2.0.0\n");
        assert_eq!(version_of(&app), "2.0.0");
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    /// The id of a process that is over.
    fn ended() -> u32 {
        let mut process = Command::new("/usr/bin/true").spawn().unwrap();
        process.wait().unwrap();
        process.id()
    }

    #[test]
    fn a_new_version_that_does_not_open_gives_its_place_back() {
        let (apps, app, new, update) = updated();
        let open = fake_open(new.path(), "2.0.0");
        update.helper(ended(), open.as_os_str()).status().unwrap();
        // Tried twice before giving up
        assert_eq!(fs::read_to_string(new.path().join("opened")).unwrap(), "-n 2.0.0\n-n 2.0.0\n-n 1.0.0\n");
        assert_eq!(version_of(&app), "1.0.0");
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    #[test]
    fn an_app_is_left_in_place_even_when_the_previous_one_is_gone() {
        let (apps, app, new, update) = updated();
        fs::remove_dir_all(update.staged_app()).unwrap();
        let open = fake_open(new.path(), "2.0.0");
        update.helper(ended(), open.as_os_str()).status().unwrap();
        assert_eq!(version_of(&app), "2.0.0");
        assert_eq!(names_in(apps.path()), ["Kanso.app"]);
    }

    #[test]
    fn what_an_interrupted_update_left_is_deleted_but_not_one_still_at_work() {
        let folder = tempdir().unwrap();
        let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let mine = format!("{STAGING_PREFIX}{}", std::process::id());
        let at_work = format!("{STAGING_PREFIX}{}", other.id());
        let over = format!("{STAGING_PREFIX}{}", ended());
        for name in [&mine, &at_work, &over, ".Kanso-update-notes", "Kanso.app"] {
            fs::create_dir_all(folder.path().join(name).join("inside")).unwrap();
        }
        remove_stale_staging(folder.path());
        let mut left = names_in(folder.path());
        left.sort();
        let mut expected = [at_work, ".Kanso-update-notes".to_string(), "Kanso.app".to_string()];
        expected.sort();
        assert_eq!(left, expected);
        other.kill().unwrap();
        other.wait().unwrap();
        // Process 1 belongs to the system: there, but not ours
        assert!(is_another_process(1));
        assert!(!is_another_process(-1));
    }
}
