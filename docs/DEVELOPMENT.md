# Developing Kanso

Kanso is a Tauri v2 desktop app: a React + TypeScript + Tailwind interface in a WebView2
window (WebKit on a Mac), and a Rust backend. Everything that can be decided without a window
lives in a pure Rust crate, `kanso-core`, which builds and is unit-tested on any system.

## Building

You need [Node.js](https://nodejs.org) 22 and a stable [Rust](https://rustup.rs) toolchain.
The desktop app itself builds on Windows 10/11 (WebView2 is part of Windows 11; on Windows 10
the installer fetches it) and on macOS 14 or later, with Apple's command line tools
(`xcode-select --install`).

```bash
npm install
```

```bash
npx tauri dev
```

```bash
npx tauri build
```

The installers land in `src-tauri/target/release/bundle/` (`nsis/*.exe` and `msi/*.msi`; on a
Mac `macos/Kanso.app` and `dmg/*.dmg`, for the processor of that Mac). The app that is released
runs on both kinds of Mac. To build that one:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

```bash
npx tauri build --target universal-apple-darwin --bundles app,dmg
```

Making the disk image opens a Finder window to arrange its icons. With `CI=true` in the
environment it does not: the image is the same, less tidy.

`npm run dev` alone opens a **browser preview** backed by a small sample library: no scan, no
launch, no backend. It runs on any system and is the quick way to work on the interface. A
page can put its own games in `window.__KANSO_PREVIEW_GAMES__` before the app loads. It looks as on
the system it runs on; add `?platform=mac` or `?platform=windows` to the address to see the other
one. The app ignores it.

Set `KANSO_STEAM_ROOT` to a folder containing `steamapps/` to scan it instead of the Steam
installation it would find by itself. This also works on Linux, where it is the only way to
exercise the real scan from end to end:

```bash
KANSO_STEAM_ROOT=/path/to/fake/Steam npx tauri dev
```

The other clients have a variable each, to read a file or a folder of yours in place of theirs:

| Variable | Points to |
|---|---|
| `KANSO_STEAM_ROOT` | The folder of Steam, with `steamapps/` |
| `KANSO_EPIC_CATALOG` | `catcache.bin`, the owned games of the Epic Games Launcher |
| `KANSO_EPIC_V2_DIR` | The data folder of Epic's new launcher, with `installations.jsonl` |
| `KANSO_GOG_GALAXY_DB` | `galaxy-2.0.db`, the database of GOG Galaxy |
| `KANSO_UBISOFT_CACHE` | The cache of Ubisoft Connect (not on a Mac, where that store is not scanned) |
| `KANSO_BATTLENET_DB` | `product.db`, the list of Battle.net's Agent (on a Mac only) |
| `KANSO_SIGNIN_TEST_SITES` | Stand-ins for the stores' sites, as `name=address,name=address` (debug builds only; the names are in `src-tauri/src/accounts.rs`) |

All but the first and the last also feed a test that reads the real file you name and prints what it
found; the command is written above each of them (`real_epic_v2`, `real_galaxy_db`, ...).

### A test copy on a Mac

A Kanso you try something with should not touch the library of the one you use. On a Mac give it a
home of its own with **both** variables: with `HOME` alone, macOS still writes in the real
`~/Library`.

```bash
HOME=/path/to/a/folder CFFIXED_USER_HOME=/path/to/a/folder /path/to/Kanso.app/Contents/MacOS/kanso
```

Quit the other Kanso first: a second one hands over to the one that is open, and ends. Nothing says
that the keychain moves with the home, so do not sign in to Epic Games or GOG from a test copy.

## Checks

What CI runs, and what to run before a pull request:

```bash
npm run build
```

```bash
npm run test:web
```

```bash
npm run test:rust
```

```bash
cargo clippy -p kanso-core --all-targets --manifest-path src-tauri/Cargo.toml -- -D clippy::correctness -D clippy::suspicious
```

`npm run build` type-checks the interface (the four dictionaries in `src/i18n/` must have the
same keys, or it does not compile). `npm run test:web` runs the tests in `tests/web/`: the
controller, what Big Picture and the pages of deals decide, the paths of programs, and the texts
in the four languages on either system. `npm run test:rust` runs the tests of `kanso-core`: the
scanners on recorded or constructed files, the theme validator on the example themes of the
guide, every official plugin in the real sandbox against canned answers of its service, and the
examples printed in `docs/PLUGINS.md` and `docs/THEMES.md`, so the guides cannot drift from the
code.

On a Mac a few of these tests start a small app of their own, which needs somebody logged in at the
screen. One has macOS open an app, without windows, and is left out: run it by hand when you change
how games are started.

```bash
cargo test -p kanso-core --lib --manifest-path src-tauri/Cargo.toml -- --ignored an_app_opened_by_macos
```

What no automated test covers is in [MANUAL-TESTS.md](MANUAL-TESTS.md).

## Two systems

Kanso ships for Windows and for the Mac. Linux only builds and tests it, by the rules of Windows.

- **A rule that differs takes the system as a value**, `platform::Os`: which stores have a client
  there, what a game's program looks like, which file an update comes from. The public function
  passes `Os::HERE`, the tests pass each system in turn, so both sets of rules are tested
  everywhere. The one that takes the system ends in `_on` where the other needs the plain name:
  `scan_custom_folders` calls `scan_custom_folders_on(Os::HERE, ...)`.
- **`Os` has three values**: `Windows`, `MacOs` and `Other`, which is Linux and follows Windows. So a
  rule asks `os.is_mac()` or matches on all three, and never takes "not Windows" for a Mac. A test that
  writes `.exe` names passes `Os::Windows`: with `Os::HERE` it would fail on a Mac.
- **`cfg(...)` is for the code that calls the system** (the registry, a window, the keychain), and
  only that. It is compiled on its own system alone: CI builds on all three.
- **On a Mac a game is its app**, the `.app` folder, and an emulator is the program inside it
  (`mac_bundle.rs` says why).
- **What a system does not have is not shown there.** The interface asks once, with
  `platform_features`, and does not guess.
- **The words differ too.** A Mac has apps where Windows has `.exe` files: such texts are in
  `T::on_a_mac` (`i18n.rs`) and, for the interface, in `src/i18n/mac.ts`: only the ones that differ,
  under the key they have in the four dictionaries, in all four languages (a key missing in one does
  not compile). A new text that names Windows, one of its keys or its files needs its Mac version
  there, or a test fails (`tests/web/macTexts.test.ts`).

`src-tauri/tauri.macos.conf.json` holds what the Mac's window and bundle change in
`tauri.conf.json`, and nothing on Windows reads it. `src-tauri/Info.plist` has the words macOS shows
when it asks the user for a permission, in English, and `src-tauri/mac-reasons/` the same in the
other languages: a new reason goes in all of them, and a new language also in
`CFBundleLocalizations`. `src-tauri/Entitlements.plist` says what the signed app may ask for. Tests in
`platform.rs` read them all.

## Layout

- **`src/`** — the interface.
  - `App.tsx` holds the state; `components/` the pages (library, Home, Store, News,
    statistics, emulators), the game's sheet and the settings.
  - `lib/backend.ts` is the only door to the backend: every command is called from there, and
    the same functions answer with sample data in the browser preview.
  - `components/bigpicture/` is Big Picture, the full-screen view for a controller (what it does:
    [BIG-PICTURE.md](BIG-PICTURE.md)). It takes the place of the whole desktop view and is loaded
    only when opened, with its own `big-picture.css`. `lib/gamepad.ts` reads the controllers for
    both views; `lib/bigPicture.ts` holds what can be decided, and tested, without drawing;
    `bigInput.tsx` gives each command to the layer on top. In the browser preview it opens with
    `/?big-picture`.
  - `lib/themes.ts` applies a theme as CSS variables and data attributes on the root element;
    `index.css` reads them. A theme never carries CSS of its own.
  - `lib/platform.ts` says which system this is, before anything is drawn; `lib/features.ts` what
    it can do, as the backend answers; `lib/programPaths.ts` what the path of a program says, by the
    rules of either.
  - `i18n/` has one dictionary per language (Italian, English, Spanish, Russian), and `mac.ts` with
    the texts a Mac says differently.
  - `fonts.css` is generated by `scripts/generate-fonts-css.mjs` from the bundled fonts.
- **`src-tauri/crates/kanso-core/`** — the core, with no GUI dependency.
  - `scanner/` — one module per store (Steam, Epic Games, GOG, Ubisoft Connect, EA app,
    Battle.net, Xbox app, Amazon Games, Rockstar Games Launcher; Riot Client and HoYoPlay
    share `hoyo_riot.rs`) plus custom folders. Registry-based scanners receive entries
    already read, so their logic is tested on mocked data. A game reported by several stores
    is listed once. `epic_catalog.rs`, `gog_galaxy.rs`, `ubisoft_cache.rs`,
    `steam_packages.rs` and `steam_licenses.rs` read what the clients keep on disk about the
    account's games (and, for Steam, whose each one is), with no sign-in. `epic_v2.rs` reads the
    games of Epic's new launcher, `battlenet_products.rs` the list Battle.net keeps on a Mac, where
    there is no registry; `proto.rs` is the little of protocol buffers that Battle.net's list and
    Ubisoft Connect's cache need.
  - `emulators/` — recognising emulators, reading their own settings for the games folders,
    building the command line that starts a game; `bundle.rs` is about those of a Mac, which are
    apps.
  - `launch.rs` — what starting a game comes down to, a program or an address: `launch_of` decides
    and is tested, `Start::run` starts. `store_app.rs` — whether a store has an app here.
  - `metadata.rs`, `owned.rs` — covers, descriptions, genres and tags (SteamGridDB and the
    Steam store), and the games that are owned but not installed.
  - `art.rs` — the wide pictures and logos of Big Picture, kept in `art/` with an `index.json`
    and never in the database; `power.rs` — sleep, restart and shutdown; `volume.rs`,
    `network.rs`, `battery.rs` — how loud the PC is, how it is connected and, on a Mac, how much
    battery it has; `open_game.rs` — bringing a running game to the front, or Kanso in front of
    it, and closing it; `guide_button.rs` — the Guide button of the Xbox controllers, which the
    documented part of XInput leaves out, told apart from a long press and from a shortcut.
  - `store.rs`, `db.rs`, `backup.rs` — the library: merge rules, the SQLite database (`library.db` in
    the app's local data folder) as single source of truth for games, metadata, favourites,
    play history and manual edits, plus library/settings backup and Smart Collections export/import.
    `config.json` holds the settings, `covers/` the cover art.
  - `platform.rs` — what changes between Windows and the Mac; `mac_bundle.rs` — reading a Mac app;
    `mac_app.rs` — what Kanso asks macOS about its own window and app; `apple_event.rs` — the
    messages the programs of a Mac send each other.
  - `updater.rs` — finding a new version, downloading and checking it; `mac_update.rs` — putting it
    in Kanso's place on a Mac, where there is no installer to do it.
  - `*_account.rs`, `accounts.rs`, `signin.rs`, `secrets.rs` — optional sign-in to the
    stores; see [ACCOUNTS.md](ACCOUNTS.md) for what is kept and where.
  - `theme.rs` — the theme format and its validator; see [THEMES.md](THEMES.md).
  - `plugins/` — manifest validation, the QuickJS sandbox and the processes it runs in, the
    request gate, the validated output, caching; see [PLUGINS.md](PLUGINS.md).
  - `deals.rs`, `news.rs`, `gamepass.rs`, `weather.rs`, `dlss.rs`, `playtime.rs`,
    `achievements.rs` — what their names say.
- **`src-tauri/src/`** — the desktop shell: the IPC commands, the tray icon, the sign-in
  window, the threads that measure play time and run plugins in the background, and
  `big_picture.rs` (full screen, coming back when a game closes), `console.rs` (volume,
  network, going back to the open game or closing it), `guide.rs` (coming back from the game
  with the Guide button, when the user wants it) and `mac.rs` (the menu bar of a Mac, the window that
  is put away instead of closed, full screen). Games are
  started by their id in the database; an address or a path never comes from the interface.
- **`plugins/`** — the official plugins, compiled into the app and run by the tests.
- **`docs/`** — the guides, and the example themes in `docs/themes/`.
- **`site/`** — the site ([The site](#the-site)).
- **`.github/workflows/`** — `build-windows.yml` (tests on Linux, then tests and installers
  on Windows and, beside it, the Mac's, on every push and pull request), `macos.yml` (the tests
  and the app on a Mac, which the other two call) and `release.yml` (a draft release with the
  files of both systems attached), and `site.yml`, which publishes the site. The Mac app is also
  started once, to see that it stays open.

## Rules the code keeps

These are checked by tests where a test can check them; a change that breaks one needs a very
good reason.

- **No secrets in the repository.** No `.env` files, no API keys. The user's keys live in the
  local `config.json` only.
- **No server, no telemetry.** Kanso talks to the stores' and services' own public addresses,
  from the user's PC, and to nothing of ours.
- **A password never passes through Kanso.** Signing in happens on the store's own page.
- **A theme is data.** Every value is a colour, a number, or a name from a closed list. No
  free CSS, no scripts, no paths, no remote resources.
- **A plugin is a guest.** It runs in a sandbox with no files and no network but the hosts it
  declares; it returns data and Kanso draws it. An official plugin that contacts a site other
  than Steam, adds a part to Home or brings a library is off until the user switches it on.
- **The user's choices win.** Accessibility settings apply on top of any theme; a theme can
  rearrange everything but cannot lock the user out of their games.
- **Four languages.** Every text of the interface exists in Italian, English, Spanish and
  Russian.

## Releasing

1. Set the new version in `package.json`, `src-tauri/Cargo.toml`,
   `src-tauri/crates/kanso-core/Cargo.toml` and `src-tauri/tauri.conf.json` (and the same two
   packages in `package-lock.json` and `src-tauri/Cargo.lock`), and turn the
   `## Unreleased` section of `CHANGELOG.md` into `## <version>`: the release notes are taken
   from the section named after the version.
2. Once that is on `main`, run the **Release** workflow from the Actions tab, on `main`. It
   runs the tests, builds the files of both systems and creates a **draft** release with them
   attached, together with their SHA-256 sums. If one system fails there is no draft. When what
   fails is the Mac and Windows cannot wait, run it again choosing **Windows only**: the notes open
   by saying so, and the copies of Kanso on a Mac are not offered that version.
3. Read the draft, try the installer and the `.dmg`, press *Publish*. Publishing is what creates
   the tag `v<version>`; do not push it by hand.

| File | For |
|---|---|
| `Kanso_<version>_x64-setup.exe`, `Kanso_<version>_x64_en-US.msi` | Windows: people, and the updater |
| `Kanso_<version>_universal.dmg` | Mac: people |
| `Kanso_<version>_universal.app.tar.gz` | Mac: the updater |
| `SHA256SUMS.txt` | The updater, and whoever wants to check |

The copies of Kanso already installed look for these names (their endings: `-setup.exe`, `.msi`,
`_universal.app.tar.gz`), and cut the release notes at the line `### Installing`. Changing either
leaves them without updates, or with notes that are not for them.

Windows and the Mac share `main`, the version number and the release. There is no branch for the
Mac: what differs is chosen in the code ([Two systems](#two-systems)), and CI builds both on every
push. Three things keep the two apart in a release:

- Each Kanso takes only the file of its own system. A version without one is no update for it.
- When the latest release is for the other system alone, it looks among the last twenty for the
  newest that suits it.
- Never publish a version for the Mac alone as the latest release. The copies of Kanso 0.7.1 and
  older look there for the Windows installer, and would say that they did not find it.

The oldest macOS is written in `tauri.macos.conf.json`, and repeated in `macos.yml`, which checks
it, in the README and in the release notes. A Mac that is too old for a new version is told so, and
keeps the one it has.

## The site

<https://spheralcoma441.github.io/Kanso/> is built from `site/`, in English and, under `/it/`, in
Italian.

```bash
npm run site
```

```bash
npx vite preview --outDir dist-site
```

- **The pages are React components turned into plain HTML** by `site/build.mjs`. The browser gets no
  React: two small scripts (`theme.js`, `main.js`), without which the page still says everything and
  the buttons lead to the releases.
- **What the site shows of Kanso is Kanso's own.** The nine themes come from `src/lib/themes.ts`, the
  logo from `KansoMark.tsx`, the fonts from `src/fonts.css`, the pictures from `docs/screenshots/`. A
  change to one of them reaches the site by itself.
- **The window at the top is the real interface**, in the size it opens with: `site/screens.mjs`
  starts the browser preview with an invented library (the covers are in `site/covers/`) and
  photographs it in every theme, in English and in Italian. It adds the window buttons, which only
  the desktop has. Run it again, with the two commands at its top, after a change to the look of the
  library, and for a new built-in theme: the site is not built without its pictures.
- **`social-*.jpg`**, what a link to the site shows in a chat, is a picture of the top of the page,
  made by hand.
- **The words are in `text.en.tsx` and `text.it.tsx`**, with the same parts or it does not compile.
  They say what the two READMEs say: a change there belongs here too.
- **No version is written in it.** The page asks GitHub for the latest release and links its files; if
  the latest is for one system alone, the other gets the newest that has its file.
- **Nothing comes from another site**: no fonts, no scripts, no statistics. The content security
  policy at the top of `Page.tsx` allows only the request for the releases.

`site.yml` publishes it when one of these files changes on `main`. It needs, once, *Settings → Pages →
Source: GitHub Actions* in the repository.

## Signing on a Mac

The app is signed *ad hoc* (`"signingIdentity": "-"`): the signature says that the app is whole, not
who made it. Without one, a Kanso that was downloaded could not be opened at all; with this one
macOS asks the user to approve it the first time ([README](../README.md#on-a-mac)). It also names
one exact build, so macOS forgets with every update the permissions the user gave to Kanso. That is
why nothing may depend on who signed it: the key of the store accounts, for one, is read through
Apple's own `security` (`secrets.rs`).

The way out is a *Developer ID* certificate, which comes with Apple's paid developer program. When
there is one:

1. In `macos.yml`, give the *Bundle* step what Tauri reads from the environment:
   `APPLE_CERTIFICATE` and `APPLE_CERTIFICATE_PASSWORD`; `APPLE_SIGNING_IDENTITY` set to
   `Developer ID Application`, or the `-` of the configuration is looked for in the certificate and
   not found; `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` to have the app notarized. A secret
   that does not exist arrives as an empty variable, which Tauri takes for a certificate: set them
   only when they are not empty. This is what Tauri's source says; nobody has run it yet.
2. Keep the identifier `com.kanso.launcher` and the names of the files.
3. Before publishing, update to that version from the last one signed ad hoc, in `/Applications`.
   macOS protects an app signed by a team from the programs that are not of that team, and the one
   that installs it is the Kanso people already have. `mac_update.rs` is ready for it: it sees that
   the new app has a team and moves it with two renames instead of a swap, as Sparkle does. Should
   macOS refuse all the same, the installed version stays as it was, and the user is told to
   download the new one by hand.
4. Take the steps for the first opening out of the README and of the release notes.
