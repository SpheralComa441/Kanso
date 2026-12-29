//! Riot Client & HoYoPlay installed-game scanners (read-only).
//!
//! - **Riot Client (`GamePlatform::Riot`)**: reads `%PROGRAMDATA%\Riot Games\Metadata\*\*.product_settings.yaml`
//!   and `%PROGRAMDATA%\Riot Games\RiotClientInstalls.json`, falling back to Riot `Uninstall` registry keys
//!   while skipping the Riot Client and Riot Vanguard entries. On a Mac the same files are in
//!   `/Users/Shared/Riot Games`, and a game is an app (`League of Legends.app`).
//! - **HoYoPlay (`GamePlatform::HoYoPlay`)**: reads `HKCU\Software\Cognosphere\HYP*` / `HKCU\Software\miHoYo\HYP*`
//!   (`GameInstallPath`) and HoYoPlay `Uninstall` entries (`HYP_*` / Cognosphere / HoYoverse / miHoYo)
//!   while skipping the HoYoPlay launcher itself.

use super::exe_pick::{pick_main_executable, slugify};
use super::registry::{
    read_registry_subkeys, read_uninstall_entries, RegistryEntry, RegistryHive,
};
use crate::cleaner::clean_game_title;
use crate::mac_bundle;
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use crate::platform::Os;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const RIOT_SKIP_NAMES: &[&str] = &["riot client", "riot vanguard", "vanguard"];
const HOYO_SKIP_NAMES: &[&str] = &["hoyoplay", "hoyoverse", "cognosphere", "mihoyo"];

const HOYO_REGISTRY_KEYS: &[(RegistryHive, &str)] = &[
    (RegistryHive::CurrentUser, r"Software\Cognosphere\HYP\1_0"),
    (RegistryHive::CurrentUser, r"Software\Cognosphere\HYP"),
    (RegistryHive::CurrentUser, r"Software\miHoYo\HYP\1_0"),
    (RegistryHive::CurrentUser, r"Software\miHoYo\HYP"),
];

pub fn scan_riot_installed() -> SourceScanOutput {
    let metadata_root = riot_root(Os::HERE).map(|root| root.join("Metadata"));
    let entries = read_uninstall_entries();
    scan_riot_from_sources(Os::HERE, metadata_root.as_deref(), &entries)
}

pub fn scan_hoyoplay_installed() -> SourceScanOutput {
    let mut hyp_subkeys = Vec::new();
    let mut seen_paths = HashSet::new();
    for (hive, path) in HOYO_REGISTRY_KEYS {
        let mut inspect = |hive: RegistryHive, reg_path: &str, entries: &mut Vec<RegistryEntry>| {
            if !seen_paths.insert(format!("{hive:?}:{reg_path}").to_ascii_lowercase()) {
                return;
            }
            for entry in read_registry_subkeys(hive, reg_path) {
                if is_version_container_key(&entry.subkey_name) {
                    let nested = format!("{reg_path}\\{}", entry.subkey_name.trim());
                    if seen_paths.insert(format!("{hive:?}:{nested}").to_ascii_lowercase()) {
                        entries.extend(read_registry_subkeys(hive, &nested));
                    }
                } else {
                    entries.push(entry);
                }
            }
        };
        inspect(*hive, path, &mut hyp_subkeys);
    }
    let uninstall_entries = read_uninstall_entries();
    scan_hoyoplay_from_sources(&hyp_subkeys, &uninstall_entries)
}

#[derive(Deserialize)]
struct RiotClientInstallsJson {
    rc_default: Option<String>,
    rc_live: Option<String>,
    rc_beta: Option<String>,
}

/// The Riot client's program, which starts a game when it is handed `--launch-product=...
/// --launch-patchline=...`: the `RiotClientServices.exe` that `RiotClientInstalls.json` names.
///
/// On a Mac it is the program inside the client's app, to be started directly: the app opened
/// the way the Finder does it would not hand the arguments to a client that is already running.
pub fn find_riot_client_exe() -> Option<PathBuf> {
    find_riot_client_in(Os::HERE, &riot_root(Os::HERE)?)
}

fn find_riot_client_in(os: Os, root: &Path) -> Option<PathBuf> {
    find_riot_client_exe_from_file(&root.join("RiotClientInstalls.json")).or_else(|| {
        // Where the client for the Mac always puts itself
        let usual = root.join("Riot Client.app/Contents/MacOS/RiotClientServices");
        (os.is_mac() && usual.is_file()).then_some(usual)
    })
}

pub fn find_riot_client_exe_from_file(path: &Path) -> Option<PathBuf> {
    // Every user of the Mac can write where this is: a pipe left there would never end
    let raw = path.is_file().then(|| fs::read_to_string(path).ok())??;
    let parsed: RiotClientInstallsJson = serde_json::from_str(&raw).ok()?;
    for candidate in [parsed.rc_live, parsed.rc_default, parsed.rc_beta]
        .into_iter()
        .flatten()
    {
        let trimmed = candidate.trim();
        if trimmed.is_empty() || crate::models::is_unc_path_str(trimmed) {
            continue;
        }
        let pb = PathBuf::from(trimmed);
        if pb.is_file() {
            return Some(pb);
        }
        // The client's app, where its program was expected: the program is inside
        if let Some(program) = mac_bundle::read(&pb).and_then(|app| app.executable) {
            return Some(program);
        }
    }
    None
}

/// Where the Riot client keeps what all the users of the computer share.
fn riot_root(os: Os) -> Option<PathBuf> {
    if os.is_mac() {
        return Some(PathBuf::from("/Users/Shared/Riot Games"));
    }
    Some(PathBuf::from(std::env::var_os("PROGRAMDATA")?).join("Riot Games"))
}

/// The app of a game on a Mac. The client is told by Riot to install each game as one
/// ("League of Legends.app"), so the path in its settings is the app, or in it; where it is the
/// folder around it, only an app with the name of the game is taken. That folder may be the one
/// of all the apps: it never stands for the game.
fn mac_riot_app(install_path: &Path, title: &str, patchline: &str) -> Option<PathBuf> {
    // Written the plain way, without a slash at the end
    let path: PathBuf = install_path.components().collect();
    let app = mac_bundle::enclosing_app(&path).unwrap_or_else(|| match patchline {
        "pbe" => path.join(format!("{title} (PBE).app")),
        _ => path.join(format!("{title}.app")),
    });
    (app.is_absolute() && app.is_dir()).then_some(app)
}

/// What the client for the Mac also keeps settings of and is no game of its own: itself, the
/// content the League of Legends client downloads for its matches, and the updates.
fn is_riot_component(product: &str, patchline: &str) -> bool {
    matches!(product, "riot client" | "league_of_legends_game") || patchline == "game_patch"
}

fn riot_display_name(product_id: &str) -> String {
    match product_id.trim().to_ascii_lowercase().as_str() {
        "valorant" => "VALORANT".to_string(),
        "league_of_legends" => "League of Legends".to_string(),
        "teamfighttactics" => "Teamfight Tactics".to_string(),
        "bacon" => "Legends of Runeterra".to_string(),
        "2xko" | "lion" => "2XKO".to_string(),
        other => other
            .split(['_', '-'])
            .filter(|p| !p.is_empty())
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn parse_yaml_scalar(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val = if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('/') => out.push('/'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else if let Some(inner) = trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else {
        trimmed.to_string()
    };
    let unquoted = val.trim();
    if unquoted.is_empty() || unquoted == "~" || unquoted.eq_ignore_ascii_case("null") {
        None
    } else {
        Some(unquoted.to_string())
    }
}

fn parse_product_settings_yaml(raw: &str) -> Option<(String, Option<String>)> {
    let mut install_full_path = None;
    let mut install_root = None;
    let mut product_id = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, val)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key == "product_install_full_path" {
            install_full_path = parse_yaml_scalar(val);
        } else if key == "product_install_root" {
            install_root = parse_yaml_scalar(val);
        } else if key == "product_id" {
            product_id = parse_yaml_scalar(val);
        }
    }
    install_full_path
        .or(install_root)
        .map(|dir| (dir, product_id))
}

fn parse_riot_uninstall_product(uninstall: &str) -> Option<(String, Option<String>)> {
    let lower = uninstall.to_ascii_lowercase();
    let key = "--uninstall-product=";
    let pos = lower.find(key)?;
    let product: String = uninstall[pos + key.len()..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if product.is_empty() {
        return None;
    }
    let patch_key = "--uninstall-patchline=";
    let patchline = lower.find(patch_key).map(|p| {
        uninstall[p + patch_key.len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect::<String>()
    });
    Some((product, patchline.filter(|s| !s.is_empty())))
}

pub fn is_riot_uninstall_entry(entry: &RegistryEntry) -> bool {
    let name = entry.get("DisplayName").to_ascii_lowercase();
    let install_dir = entry.get("InstallLocation");
    if name.is_empty()
        || install_dir.is_empty()
        || crate::models::is_unc_path_str(install_dir)
    {
        return false;
    }
    if RIOT_SKIP_NAMES.contains(&name.as_str()) {
        return false;
    }
    let publisher = entry.get("Publisher").to_ascii_lowercase();
    let uninstall = entry.get("UninstallString").to_ascii_lowercase();
    uninstall.contains("riotclientservices.exe")
        || uninstall.contains("--uninstall-product=")
        || (publisher.contains("riot games") && !name.contains("vanguard"))
}

pub fn scan_riot_from_sources(
    os: Os,
    metadata_root: Option<&Path>,
    uninstall_entries: &[RegistryEntry],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();
    let mut seen_dirs = HashSet::new();

    let mut uninstall_names: HashMap<String, (String, Option<String>)> = HashMap::new();
    for entry in uninstall_entries {
        if !is_riot_uninstall_entry(entry) {
            continue;
        }
        let dir = normalize_dir_key(entry.get("InstallLocation"));
        let title = entry.get("DisplayName").to_string();
        let ver = entry.get("DisplayVersion");
        uninstall_names.insert(
            dir,
            (
                title,
                (!ver.is_empty()).then(|| ver.to_string()),
            ),
        );
    }

    if let Some(root) = metadata_root {
        if root.is_dir() {
            if let Ok(entries) = fs::read_dir(root) {
                let mut subdirs: Vec<PathBuf> =
                    entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                subdirs.sort_by(|a, b| {
                    let an = a.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    let bn = b.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                    let a_live = an.ends_with(".live");
                    let b_live = bn.ends_with(".live");
                    b_live.cmp(&a_live).then_with(|| an.cmp(bn))
                });
                for dir in subdirs {
                    let folder_name = dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default()
                        .to_string();
                    let settings_path = dir.join(format!("{folder_name}.product_settings.yaml"));
                    let settings_file = if settings_path.is_file() {
                        Some(settings_path)
                    } else {
                        fs::read_dir(&dir).ok().and_then(|rd| {
                            rd.flatten()
                                .map(|e| e.path())
                                .find(|p| {
                                    p.is_file()
                                        && p.file_name()
                                            .and_then(|n| n.to_str())
                                            .is_some_and(|n| n.ends_with(".product_settings.yaml"))
                                })
                        })
                    };
                    let Some(settings_file) = settings_file else {
                        continue;
                    };
                    let Ok(raw) = fs::read_to_string(&settings_file) else {
                        continue;
                    };
                    let Some((install_dir, yaml_product)) = parse_product_settings_yaml(&raw) else {
                        continue;
                    };
                    if crate::models::is_unc_path_str(&install_dir) {
                        continue;
                    }
                    let (folder_product, patchline) = match folder_name.rsplit_once('.') {
                        Some((prod, patch)) if !prod.is_empty() && !patch.is_empty() => (prod.to_string(), patch.to_string()),
                        _ => (folder_name.clone(), "live".to_string()),
                    };
                    let product = yaml_product.unwrap_or(folder_product);
                    let product_lower = product.trim().to_ascii_lowercase();
                    if product_lower.is_empty()
                        || product_lower.contains("riot_client")
                        || os.is_mac() && is_riot_component(&product_lower, &patchline)
                    {
                        continue;
                    }
                    let (install_dir, mac_app) = if os.is_mac() {
                        let title = riot_display_name(&product_lower);
                        let Some(app) = mac_riot_app(Path::new(&install_dir), &title, &patchline) else {
                            continue;
                        };
                        (app.to_string_lossy().to_string(), Some(app))
                    } else {
                        (install_dir, None)
                    };
                    let install_path = Path::new(&install_dir);
                    if !install_path.is_dir() {
                        continue;
                    }
                    let dir_key = normalize_dir_key(&install_dir);
                    let id = format!("riot:{}", slugify(&product_lower));
                    if seen_ids.contains(&id) || seen_dirs.contains(&dir_key) {
                        continue;
                    }
                    seen_ids.insert(id.clone());
                    seen_dirs.insert(dir_key.clone());
                    let (title, version) = uninstall_names
                        .get(&dir_key)
                        .cloned()
                        .unwrap_or_else(|| (riot_display_name(&product_lower), None));
                    let version = version.or_else(|| mac_bundle::read(mac_app.as_deref()?)?.version);
                    let exe = mac_app
                        .or_else(|| pick_main_executable(install_path, &title))
                        .map(|p| p.to_string_lossy().to_string());
                    let mut game = DetectedGame::new_detected(
                        id,
                        title.clone(),
                        clean_game_title(&title),
                        GamePlatform::Riot,
                        Some(format!("{product_lower}:{patchline}")),
                        install_dir,
                        exe,
                        None,
                    );
                    game.version = version;
                    output.games.push(game);
                }
            }
        }
    }

    for entry in uninstall_entries {
        if !is_riot_uninstall_entry(entry) {
            continue;
        }
        let title = entry.get("DisplayName");
        let install_dir = entry.get("InstallLocation");
        if crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        if seen_dirs.contains(&dir_key) {
            continue;
        }
        let parsed_product = parse_riot_uninstall_product(entry.get("UninstallString"));
        let slug = parsed_product
            .as_ref()
            .map(|(p, _)| slugify(p))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| slugify(title));
        if slug.is_empty() {
            continue;
        }
        let id = format!("riot:{slug}");
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        seen_dirs.insert(dir_key);
        let app_id = parsed_product.map(|(p, patch)| {
            format!(
                "{}:{}",
                p.to_ascii_lowercase(),
                patch.unwrap_or_else(|| "live".to_string()).to_ascii_lowercase()
            )
        });
        let exe = pick_main_executable(install_path, title)
            .map(|p| p.to_string_lossy().to_string());
        let mut game = DetectedGame::new_detected(
            id,
            title.to_string(),
            clean_game_title(title),
            GamePlatform::Riot,
            app_id,
            install_dir.to_string(),
            exe,
            None,
        );
        let ver = entry.get("DisplayVersion");
        if !ver.is_empty() {
            game.version = Some(ver.to_string());
        }
        output.games.push(game);
    }

    output
}

fn hoyo_known_game(biz_or_subkey: &str) -> Option<(&'static str, &'static str)> {
    let lower = biz_or_subkey.trim().to_ascii_lowercase();
    if lower.starts_with("hk4e") {
        Some(("Genshin Impact", "GenshinImpact.exe"))
    } else if lower.starts_with("hkrpg") {
        Some(("Honkai: Star Rail", "StarRail.exe"))
    } else if lower.starts_with("nap") {
        Some(("Zenless Zone Zero", "ZenlessZoneZero.exe"))
    } else if lower.starts_with("bh3") {
        Some(("Honkai Impact 3rd", "BH3.exe"))
    } else {
        None
    }
}

pub fn is_hoyo_uninstall_entry(entry: &RegistryEntry) -> bool {
    let name = entry.get("DisplayName").to_ascii_lowercase();
    let install_dir = entry.get("InstallLocation");
    if name.is_empty()
        || install_dir.is_empty()
        || crate::models::is_unc_path_str(install_dir)
    {
        return false;
    }
    if HOYO_SKIP_NAMES.contains(&name.as_str()) || name.starts_with("hoyoplay") {
        return false;
    }
    let publisher = entry.get("Publisher").to_ascii_lowercase();
    let subkey = entry.subkey_name.to_ascii_lowercase();
    subkey.starts_with("hyp_")
        || publisher.contains("cognosphere")
        || publisher.contains("hoyoverse")
        || publisher.contains("mihoyo")
}

fn is_version_container_key(subkey_name: &str) -> bool {
    let trimmed = subkey_name.trim();
    !trimmed.is_empty()
        && trimmed.bytes().any(|b| b.is_ascii_digit())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'_' || b == b'.')
}

pub fn scan_hoyoplay_from_sources(
    hyp_subkeys: &[RegistryEntry],
    uninstall_entries: &[RegistryEntry],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();
    let mut seen_dirs = HashSet::new();

    for entry in hyp_subkeys {
        let biz = entry.subkey_name.trim();
        if is_version_container_key(biz) {
            continue;
        }
        let install_dir = {
            let p = entry.get("GameInstallPath");
            if !p.is_empty() {
                p
            } else {
                entry.get("InstallPath")
            }
        };
        if install_dir.is_empty() || crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let known = hoyo_known_game(biz);
        let fallback_name = entry.get("GameName");
        let title = known
            .map(|(name, _)| name.to_string())
            .filter(|_| fallback_name.is_empty())
            .unwrap_or_else(|| {
                if !fallback_name.is_empty() {
                    fallback_name.to_string()
                } else {
                    biz.to_string()
                }
            });
        let title_lower = title.to_ascii_lowercase();
        let biz_lower = biz.to_ascii_lowercase();
        if title.is_empty()
            || HOYO_SKIP_NAMES.contains(&title_lower.as_str())
            || HOYO_SKIP_NAMES.contains(&biz_lower.as_str())
            || title_lower.starts_with("hoyoplay")
            || biz_lower.starts_with("hoyoplay")
        {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        let slug = slugify(&title);
        if slug.is_empty() {
            continue;
        }
        let id = format!("hoyoplay:{slug}");
        if seen_ids.contains(&id) || seen_dirs.contains(&dir_key) {
            continue;
        }
        seen_ids.insert(id.clone());
        seen_dirs.insert(dir_key);
        let known_exe = known.and_then(|(_, file)| {
            let candidate = install_path.join(file);
            candidate.is_file().then_some(candidate)
        });
        let exe = known_exe
            .or_else(|| pick_main_executable(install_path, &title))
            .map(|p| p.to_string_lossy().to_string());
        output.games.push(DetectedGame::new_detected(
            id,
            title.clone(),
            clean_game_title(&title),
            GamePlatform::HoYoPlay,
            (!biz.is_empty()).then(|| biz.to_string()),
            install_dir.to_string(),
            exe,
            None,
        ));
    }

    for entry in uninstall_entries {
        if !is_hoyo_uninstall_entry(entry) {
            continue;
        }
        let title = entry.get("DisplayName");
        let install_dir = entry.get("InstallLocation");
        if crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        if seen_dirs.contains(&dir_key) {
            continue;
        }
        let slug = slugify(title);
        if slug.is_empty() {
            continue;
        }
        let id = format!("hoyoplay:{slug}");
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        seen_dirs.insert(dir_key);
        let biz = entry
            .subkey_name
            .strip_prefix("HYP_")
            .or_else(|| entry.subkey_name.strip_prefix("hyp_"))
            .unwrap_or(&entry.subkey_name);
        let known_exe = hoyo_known_game(biz).and_then(|(_, file)| {
            let candidate = install_path.join(file);
            candidate.is_file().then_some(candidate)
        });
        let exe = known_exe
            .or_else(|| pick_main_executable(install_path, title))
            .map(|p| p.to_string_lossy().to_string());
        let mut game = DetectedGame::new_detected(
            id,
            title.to_string(),
            clean_game_title(title),
            GamePlatform::HoYoPlay,
            (!biz.is_empty()).then(|| biz.to_string()),
            install_dir.to_string(),
            exe,
            None,
        );
        let ver = entry.get("DisplayVersion");
        if !ver.is_empty() {
            game.version = Some(ver.to_string());
        }
        output.games.push(game);
    }

    output
}

fn normalize_dir_key(path: &str) -> String {
    let unified = path.trim().replace('\\', "/");
    unified
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_riot_yaml_metadata_and_uninstall_fallback_while_skipping_vanguard() {
        let dir = tempdir().unwrap();
        let metadata_root = dir.path().join("Metadata");
        let val_meta = metadata_root.join("valorant.live");
        let val_dir = dir.path().join("VALORANT").join("live");
        let lol_dir = dir.path().join("League of Legends");
        fs::create_dir_all(&val_meta).unwrap();
        fs::create_dir_all(&val_dir).unwrap();
        fs::create_dir_all(&lol_dir).unwrap();

        let val_exe = val_dir.join("VALORANT.exe");
        let lol_exe = lol_dir.join("LeagueClient.exe");
        fs::write(&val_exe, b"mz").unwrap();
        fs::write(&lol_exe, b"mz").unwrap();

        fs::write(
            val_meta.join("valorant.live.product_settings.yaml"),
            format!(
                "product_install_full_path: \"{}\"\nproduct_install_root: \"{}\"\n",
                val_dir.to_string_lossy().replace('\\', "\\\\"),
                val_dir.parent().unwrap().to_string_lossy()
            ),
        )
        .unwrap();

        let uninstall = vec![
            RegistryEntry::new(
                "Riot Vanguard",
                &[
                    ("DisplayName", "Riot Vanguard"),
                    ("Publisher", "Riot Games, Inc."),
                    ("InstallLocation", dir.path().to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "Riot Game league_of_legends.live",
                &[
                    ("DisplayName", "League of Legends"),
                    ("Publisher", "Riot Games, Inc."),
                    ("InstallLocation", lol_dir.to_str().unwrap()),
                    ("UninstallString", r#""C:\Riot Games\Riot Client\RiotClientServices.exe" --uninstall-product=league_of_legends --uninstall-patchline=live"#),
                ],
            ),
        ];

        let out = scan_riot_from_sources(Os::Windows, Some(&metadata_root), &uninstall);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 2);
        assert_eq!(out.games[0].id, "riot:valorant");
        assert_eq!(out.games[0].platform, GamePlatform::Riot);
        assert_eq!(out.games[0].platform_app_id.as_deref(), Some("valorant:live"));
        assert_eq!(out.games[0].executable_path.as_deref(), val_exe.to_str());

        assert_eq!(out.games[1].id, "riot:league-of-legends");
        assert_eq!(
            out.games[1].platform_app_id.as_deref(),
            Some("league_of_legends:live")
        );
        assert_eq!(out.games[1].executable_path.as_deref(), lol_exe.to_str());
    }

    #[test]
    fn resolves_riot_client_services_path_ignoring_unc() {
        let dir = tempdir().unwrap();
        let rc = dir.path().join("RiotClientServices.exe");
        fs::write(&rc, b"mz").unwrap();
        let cfg = dir.path().join("RiotClientInstalls.json");
        fs::write(
            &cfg,
            serde_json::json!({
                "rc_live": r"\\server\share\RiotClientServices.exe",
                "rc_default": rc.to_string_lossy(),
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(find_riot_client_exe_from_file(&cfg), Some(rc));
    }

    /// Writes the settings the Riot client keeps of a product.
    fn riot_settings(metadata_root: &Path, folder: &str, lines: &str) {
        let dir = metadata_root.join(folder);
        fs::create_dir_all(&dir).unwrap();
        // Quoted text doubles its backslashes, which the paths of Windows are full of
        fs::write(dir.join(format!("{folder}.product_settings.yaml")), lines.replace('\\', "\\\\")).unwrap();
    }

    #[test]
    fn on_a_mac_a_riot_game_is_the_app_its_settings_name() {
        let dir = tempdir().unwrap();
        let metadata_root = dir.path().join("Metadata");
        let applications = dir.path().join("Applications");
        let info = [("CFBundleExecutable", "LeagueofLegends"), ("CFBundleShortVersionString", "16.24")];
        let league = mac_bundle::testing::app(&applications, "League of Legends", &info);
        // This one has not the insides of an app, only its name: the client starts it all the same
        let tactics = applications.join("Teamfight Tactics.app");
        fs::create_dir_all(&tactics).unwrap();
        let folder = applications.to_string_lossy();
        riot_settings(
            &metadata_root,
            "league_of_legends.live",
            &format!("product_install_full_path: \"{}/\"\nproduct_install_root: \"{folder}/\"\n", league.display()),
        );
        // Only the folder around the game is named
        riot_settings(&metadata_root, "teamfighttactics.live", &format!("product_install_root: \"{folder}\"\n"));
        // What the client keeps beside the games, even with the path of one
        for component in ["Riot Client", "riot_client.live", "league_of_legends.live.game_patch", "league_of_legends_game.live"] {
            riot_settings(&metadata_root, component, &format!("product_install_full_path: \"{}\"\n", tactics.display()));
        }
        // A game that is no longer there, and one nothing on the disk confirms
        riot_settings(&metadata_root, "valorant.live", &format!("product_install_full_path: \"{folder}/VALORANT.app\"\n"));
        riot_settings(&metadata_root, "bacon.live", &format!("product_install_root: \"{folder}\"\n"));

        let out = scan_riot_from_sources(Os::MacOs, Some(&metadata_root), &[]);
        let found: Vec<(&str, &str, Option<&str>)> = out
            .games
            .iter()
            .map(|game| (game.id.as_str(), game.title.as_str(), game.platform_app_id.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                ("riot:league-of-legends", "League of Legends", Some("league_of_legends:live")),
                ("riot:teamfighttactics", "Teamfight Tactics", Some("teamfighttactics:live")),
            ]
        );
        for (game, app) in out.games.iter().zip([&league, &tactics]) {
            assert_eq!(game.executable_path.as_deref(), app.to_str());
            assert_eq!(game.install_dir, app.to_string_lossy(), "never the folder of all the apps");
        }
        assert_eq!(out.games[0].version.as_deref(), Some("16.24"));
        assert_eq!(out.games[1].version, None);
    }

    #[test]
    fn on_a_mac_the_test_realm_is_found_by_its_own_name() {
        let dir = tempdir().unwrap();
        let metadata_root = dir.path().join("Metadata");
        fs::create_dir_all(dir.path().join("League of Legends.app")).unwrap();
        riot_settings(&metadata_root, "league_of_legends.pbe", &format!("product_install_root: \"{}\"\n", dir.path().display()));
        assert!(scan_riot_from_sources(Os::MacOs, Some(&metadata_root), &[]).games.is_empty(), "that is the live one");

        let pbe = dir.path().join("League of Legends (PBE).app");
        fs::create_dir_all(pbe.join("Contents/LoL")).unwrap();
        let inside = format!("product_install_full_path: \"{}/Contents/LoL\"\n", pbe.display());
        for settings in [None, Some(inside)] {
            if let Some(settings) = settings {
                riot_settings(&metadata_root, "league_of_legends.pbe", &settings);
            }
            let games = scan_riot_from_sources(Os::MacOs, Some(&metadata_root), &[]).games;
            assert_eq!(games[0].platform_app_id.as_deref(), Some("league_of_legends:pbe"));
            assert_eq!(games[0].executable_path.as_deref(), pbe.to_str(), "the app, even when a folder in it is named");
        }
    }

    #[test]
    fn teamfight_tactics_has_its_name_on_windows_too() {
        let dir = tempdir().unwrap();
        let metadata_root = dir.path().join("Metadata");
        let folder = dir.path().join("TFT");
        fs::create_dir_all(&folder).unwrap();
        riot_settings(&metadata_root, "teamfighttactics.live", &format!("product_install_full_path: \"{}\"\n", folder.display()));
        let games = scan_riot_from_sources(Os::Windows, Some(&metadata_root), &[]).games;
        assert_eq!((games[0].id.as_str(), games[0].title.as_str()), ("riot:teamfighttactics", "Teamfight Tactics"));
        assert_eq!(games[0].install_dir, folder.to_string_lossy());
    }

    #[test]
    fn on_a_mac_the_riot_client_is_the_program_inside_its_app() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Riot Games");
        assert_eq!(find_riot_client_in(Os::MacOs, &root), None);

        let info = [("CFBundleExecutable", "RiotClientServices")];
        let usual = mac_bundle::testing::app(&root, "Riot Client", &info).join("Contents/MacOS/RiotClientServices");
        assert_eq!(find_riot_client_in(Os::MacOs, &root), Some(usual.clone()), "no list of clients: the usual place");
        assert_eq!(find_riot_client_in(Os::Windows, &root), None);

        // The list names another, by its program or by its app: it is the program either way
        let moved = mac_bundle::testing::app(&dir.path().join("Applications"), "Riot Client", &info);
        let program = moved.join("Contents/MacOS/RiotClientServices");
        for named in [&program, &moved] {
            let list = serde_json::json!({ "associated_client": {}, "rc_default": named, "rc_live": named });
            fs::write(root.join("RiotClientInstalls.json"), list.to_string()).unwrap();
            assert_eq!(find_riot_client_in(Os::MacOs, &root), Some(program.clone()));
        }
        // One that is gone
        fs::write(root.join("RiotClientInstalls.json"), r#"{"rc_live":"/nowhere/RiotClientServices"}"#).unwrap();
        assert_eq!(find_riot_client_in(Os::MacOs, &root), Some(usual));
    }

    #[test]
    fn the_riot_client_keeps_its_records_in_one_place_on_a_mac() {
        assert_eq!(riot_root(Os::MacOs), Some(PathBuf::from("/Users/Shared/Riot Games")));
    }

    #[test]
    fn scans_hoyoplay_registry_and_uninstall_while_skipping_launcher() {
        let dir = tempdir().unwrap();
        let genshin_dir = dir.path().join("Genshin Impact");
        let zzz_dir = dir.path().join("ZenlessZoneZero");
        fs::create_dir_all(&genshin_dir).unwrap();
        fs::create_dir_all(&zzz_dir).unwrap();
        let gi_exe = genshin_dir.join("GenshinImpact.exe");
        let zzz_exe = zzz_dir.join("ZenlessZoneZero.exe");
        fs::write(&gi_exe, b"mz").unwrap();
        fs::write(&zzz_exe, b"mz").unwrap();

        let hyp_subkeys = vec![
            RegistryEntry::new(
                "1_0",
                &[
                    ("InstallPath", dir.path().to_str().unwrap()),
                    ("GameInstallPath", dir.path().to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "HoYoPlay",
                &[
                    ("GameName", "HoYoPlay Launcher"),
                    ("InstallPath", dir.path().to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "hk4e_global",
                &[("GameInstallPath", genshin_dir.to_str().unwrap())],
            ),
        ];
        let uninstall = vec![
            RegistryEntry::new(
                "HoYoPlay",
                &[
                    ("DisplayName", "HoYoPlay"),
                    ("Publisher", "COGNOSPHERE PTE. LTD."),
                    ("InstallLocation", dir.path().to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "HYP_nap_global",
                &[
                    ("DisplayName", "Zenless Zone Zero"),
                    ("Publisher", "Cognosphere Pte. Ltd."),
                    ("InstallLocation", zzz_dir.to_str().unwrap()),
                    ("DisplayVersion", "1.4.0"),
                ],
            ),
        ];

        let out = scan_hoyoplay_from_sources(&hyp_subkeys, &uninstall);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 2);
        assert_eq!(out.games[0].id, "hoyoplay:genshin-impact");
        assert_eq!(out.games[0].platform, GamePlatform::HoYoPlay);
        assert_eq!(out.games[0].executable_path.as_deref(), gi_exe.to_str());

        assert_eq!(out.games[1].id, "hoyoplay:zenless-zone-zero");
        assert_eq!(out.games[1].version.as_deref(), Some("1.4.0"));
        assert_eq!(out.games[1].executable_path.as_deref(), zzz_exe.to_str());
    }

    #[test]
    fn yaml_unescapes_and_prefers_live_patchline_over_beta() {
        let dir = tempdir().unwrap();
        let val_live_dir = dir.path().join("ValorantLive");
        let val_beta_dir = dir.path().join("ValorantBeta");
        fs::create_dir_all(&val_live_dir).unwrap();
        fs::create_dir_all(&val_beta_dir).unwrap();
        let live_exe = val_live_dir.join("VALORANT.exe");
        let beta_exe = val_beta_dir.join("VALORANT.exe");
        fs::write(&live_exe, b"mz").unwrap();
        fs::write(&beta_exe, b"mz").unwrap();

        let metadata_root = dir.path().join("Metadata");
        let beta_meta = metadata_root.join("valorant.beta");
        let live_meta = metadata_root.join("valorant.live");
        fs::create_dir_all(&beta_meta).unwrap();
        fs::create_dir_all(&live_meta).unwrap();

        let escaped_live_path = val_live_dir.to_string_lossy().replace('\\', "\\\\");
        fs::write(
            beta_meta.join("valorant.beta.product_settings.yaml"),
            format!(
                "product_install_full_path: \"{}\"\n",
                val_beta_dir.to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        fs::write(
            live_meta.join("valorant.live.product_settings.yaml"),
            format!("product_install_full_path: \"{escaped_live_path}\"\n"),
        )
        .unwrap();

        // Confirm parse_yaml_scalar itself unescapes doubled backslashes and escaped quotes.
        assert_eq!(
            parse_yaml_scalar(r#""C:\\Riot Games\\VALORANT""#).as_deref(),
            Some(r"C:\Riot Games\VALORANT")
        );

        let uninstall = vec![
            RegistryEntry::new(
                "Riot Game valorant.beta",
                &[
                    ("DisplayName", "VALORANT"),
                    ("Publisher", "Riot Games, Inc."),
                    ("InstallLocation", val_beta_dir.to_str().unwrap()),
                    ("DisplayVersion", "9.00-beta"),
                ],
            ),
            RegistryEntry::new(
                "Riot Game valorant.live",
                &[
                    ("DisplayName", "VALORANT"),
                    ("Publisher", "Riot Games, Inc."),
                    ("InstallLocation", val_live_dir.to_str().unwrap()),
                    ("DisplayVersion", "9.08"),
                ],
            ),
        ];

        let out = scan_riot_from_sources(Os::Windows, Some(&metadata_root), &uninstall);
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].id, "riot:valorant");
        assert_eq!(out.games[0].platform_app_id.as_deref(), Some("valorant:live"));
        assert_eq!(out.games[0].version.as_deref(), Some("9.08"));
        assert_eq!(out.games[0].executable_path.as_deref(), live_exe.to_str());
    }
}
