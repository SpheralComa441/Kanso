<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="">
</p>

<h1 align="center">Kanso</h1>

<h3 align="center">The game launcher that also finds your deals and updates your DLSS.</h3>

<p align="center">
  All your PC games from 11 stores in one library, and your Mac games from 6.<br>
  No Kanso account, no telemetry, and plugins that run in a sandbox.
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><img src="https://img.shields.io/github/v/release/SpheralComa441/Kanso?label=download&cacheSeconds=300" alt="Latest release"></a>
  <a href="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml"><img src="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml/badge.svg" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><b>Download for Windows and Mac</b></a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#big-picture">Big Picture</a> ·
  <a href="#themes-and-plugins">Themes and plugins</a> ·
  <a href="README.it.md">Italiano</a>
</p>

## What makes it different

<table>
<tr>
<td width="50%" valign="top">

**Your deals, in the launcher**

![The Store page of Kanso: how many deals there are, the free games, the highest discount and what ends soon, tabs for each store and for you, and the deals with old and new price](docs/screenshots/store.webp)

Every current discount of Steam, Epic Games, GOG and the Microsoft Store in one page, with the free games, a search, filters by price and a *For you* tab chosen from what you play.

</td>
<td width="50%" valign="top">

**The latest DLSS, game by game**

![The DLSS page of Kanso's settings: the games that carry DLSS with the versions they have, a button to update those behind and one to restore the original of those already updated](docs/screenshots/dlss.webp)

Kanso sees which version of DLSS each game carries and, when you ask, brings in a newer one: from another of your games, from a file or, if you turn it on, from NVIDIA. Only libraries signed by NVIDIA, and the original is always kept. On Windows only.

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Plugins you do not have to trust blindly**

![The Plugins page of Kanso's settings: each plugin has a switch and, under its description, the sites it contacts](docs/screenshots/plugins.webp)

They run in a sandbox: no access to your files or your settings, and only the sites written under their name. A theme carries no code at all.

</td>
<td width="50%" valign="top">

**A Big Picture for the TV, included**

![The Library in Big Picture under the Aurora theme: six covers in a line, over the whole screen and behind the see-through bars with the pages, the number of games, the filters and the buttons, and the focus on a game](docs/screenshots/big-picture-library.webp)

Your library, the deals and the statistics from the sofa, with a controller and in the theme you use.

</td>
</tr>
</table>

**Nobody in the middle.** There is no Kanso account to create, no server of ours and no telemetry:
[every request it makes is listed](PRIVACY.md), and the code is here to check it.

## What it does

![The Home page of Kanso with the page tabs at the top and the side panel with the collections, the statuses and the stores: what to pick up again and what to play next](docs/screenshots/home.webp)

- **One library.** Kanso finds the games of Steam, Epic Games, GOG, Ubisoft Connect, EA app,
  Battle.net, the Xbox app, Amazon Games, Rockstar Games Launcher, Riot Client and HoYoPlay on
  your PC, plus the folders and individual `.exe` executables of loose games you point it at
  (with individual scanner toggles in Settings). It also lists what you own but have not
  installed, and hands a game to its store's client when you want to install it. On a Mac it
  does the same with the stores that have a client there: see [On a Mac](#on-a-mac).
- **Nothing to sign up for.** Most of what Kanso knows it reads from the files the store clients
  already keep on your PC. Signing in to a store is optional, and happens on the store's own page.
- **Yours to restyle.** A theme is a single `.json` file that changes colours, fonts, shapes
  and motion, and rearranges the side panel, the navigation tabs (position, style, colours and
  animations) and the Home, Store, News and Statistics pages. It carries no code, so a theme
  from a stranger is safe to import.
- **Yours to extend.** Plugins add sections to a game's sheet, labels to the covers, commands,
  parts of the Home page, and whole libraries of games from other services.
- **Light.** A native window, a small installer, and a library of thousands of games that
  scrolls as easily as one of twenty.

| | |
|---|---|
| ![The library as a grid of covers, each with its store, with Smart Collections, Add .exe, catalog export and sort controls; the cover under the pointer shows its genre, the play time and how long it takes to finish](docs/screenshots/library.webp) | ![A game's sheet: Play with its launch profile, play time, last session, achievements, status, description, personal Markdown notes and the versions of DLSS, with an update available](docs/screenshots/game.webp) |
| ![Statistics: 365-day annual activity heatmap, streaks, year-over-year comparison, platform and genre filters, most played games and hours by platform](docs/screenshots/statistics.webp) | ![The same library under four of the built-in themes](docs/screenshots/themes.webp) |

![Switching between Home, Store, News, Statistics and Emulators from the top navigation bar, with hover tint, soft wave frame and fade transitions](docs/screenshots/navigation-demo.gif)

## Big Picture

![The Home of Big Picture: the selected game fills the screen with its wide picture and its logo, with its hours and achievements below and the games played last in a row at the bottom](docs/screenshots/big-picture.webp)

A full-screen view for a controller and a TV, in whichever theme is in use. Open it with `F11`
(`⇧⌘F` on a Mac), with the button in the top bar, by holding **☰** on the controller, or have
Kanso start in it.

- **The selected game fills the screen** with its wide picture and its logo, and one row of games
  is in sight at a time: played last, up next, favourites, most played, deals for you. A game's
  sheet has the launch profiles, the description, its figures, the achievements and what the
  plugins know: how long it takes, reviews, compatibility.
- **What should I play tonight?** Three cards face down: turn one and play it, or ask for others.
  Statistics and News are there too, made to be read from the sofa.
- **Everything is a button away**: the filters of the Library and of the Store from any point of
  a long list, the next letter, the next store, a search with a keyboard on screen. The line at
  the bottom shows the signs of the controller in hand: Xbox, PlayStation or Nintendo.
- **It steps aside for the game** and comes back to the front when the game closes. Go to it
  before that, and it asks: back to the game, or close it? With an Xbox controller its own button
  can take you there and back (experimental, off until you turn it on; Windows only).
- **The PC, from the sofa**: volume, network, battery, sleep, restart and shutdown. It has sounds
  and a screensaver, both can be turned off.

| | |
|---|---|
| ![A game's sheet in Big Picture under the Kanso Menta theme, with the description and the genres, Play, favourite, status, Up next, and one line with play time, last session, achievements, time to beat and Steam reviews](docs/screenshots/big-picture-game.webp) | ![The Store in Big Picture under the Kanso Viola theme: discounts with old price, new price and when they end, over the whole screen, and the focus on a deal](docs/screenshots/big-picture-store.webp) |
| ![What should I play tonight, in Big Picture under the Kanso OLED theme: three cards, two of them face down and the one in the middle turned, with the picture of its game behind](docs/screenshots/big-picture-tonight.webp) | ![Now playing, in Big Picture: the picture of the open game fills the screen, with its logo and, below, Back to the game and Close game](docs/screenshots/big-picture-now.webp) |
| ![The Statistics in Big Picture under the Aurora theme: hours played, last 30 days, games played, achievements, the hours of the last twelve weeks and the covers of the games played most](docs/screenshots/big-picture-stats.webp) | ![The search in Big Picture under the Kanso Ambra theme, with the words typed so far, how many games have them and the keyboard on screen](docs/screenshots/big-picture-search.webp) |

Every command, how to start it with Windows and how it behaves beside Steam:
[docs/BIG-PICTURE.md](docs/BIG-PICTURE.md).

## Features

- **Navigation**: a clean top bar for **Home**, **Store**, **News**, **Statistics** and
  **Emulators**, with muted theme-tinted tabs that light up on hover, a soft wave-illuminated
  frame around the active tab and smooth fade transitions — every aspect customizable in a
  theme file.
- **Library**: a grid of covers or a compact list, flexible sorting (title, recent activity,
  playtime, launches, achievements), instant search, boolean **Smart Collections** (`ALL` / `ANY`
  rules combining platforms, statuses, genres, tags, playtime ranges and keywords, saved and
  shared via `.kanso-collections.json`), up to 8 per-game **launch profiles** (alternate
  executable, CLI arguments, working directory and filtered environment variables), quick addition
  of individual `.exe` games alongside custom folders, and one-click **catalog export**
  (Markdown, formula-safe CSV, JSON) plus shareable Markdown game cards.
  Genres and tags also open as walls of covers, counted on every platform or on the one you
  pick. *Installed only* leaves everything else out at once, and games that reach you through
  Steam family sharing are marked, installed or not. Each game's sheet supports personal
  Markdown notes and custom launch arguments.
- **Quick palette & controller support**: press `Ctrl+K` (`⌘K` on a Mac) anywhere to search and
  launch games (including individual launch profiles), add a local `.exe` game, switch Smart
  Collections, jump between pages, export the library, change themes or run plugin commands, or
  navigate spatially with a connected controller / gamepad.
- **[Big Picture](#big-picture)**: the Home, the Library, the search, the Store, News and
  Statistics on a TV, with a controller. See [docs/BIG-PICTURE.md](docs/BIG-PICTURE.md).
- **Portable local backup & automatic snapshots**: export and import settings, Smart
  Collections, curations, notes, play sessions and user themes in a single secret-free
  `.kanso-backup.json` file, and enable periodic background snapshot rotation (configurable
  interval, retention limit and folder, with one-click restore).
- **Covers and details** from [SteamGridDB](https://www.steamgriddb.com) (with your own free
  key) and the Steam store, in your language. Steam games get covers without a key.
- **Play time, status & annual statistics**: Steam's counters are read from its local files;
  games from other stores are timed by Kanso while they run (including custom profile executables).
  Mark a game as to play, playing, finished or abandoned, and explore the **Statistics** page
  with weekly charts, an annual 365-day activity heatmap, current/longest streaks,
  year-over-year comparisons, and platform/genre filters. Steam achievements are read from the
  client's local cache.
- **Home**: what to pick up again, a queue of what to play next, your most played games,
  suggestions by genre and the best discounts, over a pixel-art background that follows the
  season, the holidays and, if you turn it on, the weather.
- **Store**: every current discount of Steam, Epic Games, GOG and the Microsoft Store, loaded as
  you scroll, plus the free games and a choice of deals from other shops, with a search, filters
  by discount and price, and picks close to what you play. Like a deal to keep it aside, and be
  told when it is about to end.
- **News** about PC games and hardware, from the sites' own public feeds.
- **Emulators**: about twenty are recognised (RetroArch, Dolphin, PCSX2, DuckStation, RPCS3,
  PPSSPP and others), each with the games in the folders its own settings list. Kanso starts
  the emulator with the game and downloads nothing. See [docs/EMULATORS.md](docs/EMULATORS.md).
- **DLSS** (on Windows): a game's sheet shows the versions of DLSS it carries. On request Kanso
  updates them, keeping the originals and accepting only libraries signed by NVIDIA. See
  [docs/DLSS.md](docs/DLSS.md).
- **In-app updates**: checks GitHub Releases automatically on startup (or manually in
  *Settings → General*) and proposes new versions in a dialog matching your active theme, with
  direct download and SHA-256 verification.
- **Accessibility**: text size, high contrast, reduced motion, high-legibility fonts and a
  stronger keyboard focus, on top of any theme.
- **Four languages**: English, Italian, Spanish and Russian — including automatic translation
  and deduplication of genres and custom categories when you switch language.

## Download

### On Windows

Get the installer from the [Releases page](https://github.com/SpheralComa441/Kanso/releases/latest)
(`Kanso_…_x64-setup.exe`). Windows 10 or 11, 64-bit.

Kanso draws its interface with Microsoft's WebView2, which Windows 11 and an up-to-date
Windows 10 already have. Where it is missing the installer downloads it, so that first
install needs a connection.

The installer is **not signed with a publisher certificate yet**, so Windows SmartScreen says
it does not recognise the app: choose *More info*, then *Run anyway*. Each release lists the
SHA-256 sums of its files, to check that what you downloaded is what was built here.
Signing is on its way: see the [code signing policy](#code-signing-policy).

### On a Mac

Get `Kanso_…_universal.dmg` from the
[Releases page](https://github.com/SpheralComa441/Kanso/releases), from the most recent release that
has it: one file for Apple silicon and Intel, for macOS 14 or later. Open it and drag Kanso to the *Applications* folder;
from there it can also update itself.

**The first time, macOS will not open it.** It says that it could not check Kanso for malware,
not that it found any. Apple checks (*notarizes*) the apps of those who pay for its developer
program, 99 US dollars a year, and Kanso is not in it yet. If you trust what is built here:

1. Open Kanso, and close the message with which macOS stops it, without moving it to the Trash.
2. Open *System Settings > Privacy & Security*, scroll down to *Security* and choose
   *Open Anyway* next to Kanso's name. The button stays there for about an hour after step 1.
3. macOS asks you to confirm, and for your password. From then on Kanso opens like any other app.

Apple [advises against doing this](https://support.apple.com/guide/mac-help/mh40617/mac) with an
app you have no reason to trust, and it is right. Before you do, you can check that the file is
the one built here: `shasum -a 256` followed by its name, in Terminal, gives the sum that the
release lists in `SHA256SUMS.txt`.

What this page says of the PC holds for the Mac too, but for this:

| | On a Mac |
|---|---|
| **Stores** | Steam, Epic Games, GOG, EA app, Battle.net and Riot Client. Ubisoft Connect, the Xbox app with Game Pass, Amazon Games, Rockstar Games Launcher and HoYoPlay have no client for the Mac, so Kanso does not offer them there |
| **Not installed yet** | Of the games you own on Epic Games, GOG, EA and Battle.net, those made for the Mac, and the few for which nothing says it. What Kanso reads of Steam does not say which are, so its games are all listed, also those made only for Windows |
| **Loose games** | Apps (`.app`), or the folders they are in, in place of `.exe` files |
| **Emulators** | Those that are made for the Mac too |
| **Not there** | DLSS, whose files are of Windows games, and going back to Kanso with the Xbox button |

The Mac version is new. Its automated tests pass on a Mac, but nobody has seen it yet with the
real store clients, a controller or a TV: [tell us](https://github.com/SpheralComa441/Kanso/issues)
how it goes on yours.

### Updates

Once installed, Kanso checks GitHub Releases automatically on startup (configurable in
*Settings → General*) and offers to download, SHA-256 verify and install new versions directly
in the app, in a dialog styled to match your active theme.

![The in-app update dialog styled to match the active theme, showing the release notes of Kanso 0.7.0 and SHA-256 verification](docs/screenshots/updater.webp)

## Themes and plugins

- **Themes**: nine are built in (including true-black **Kanso OLED**), and *Settings → Appearance*
  has a four-tab live visual editor for colours, fonts, page navigation tabs, light effects
  (ambient light, surface glow and cover sheen), Statistics defaults and heatmap colours, Library
  toggles (sort, export & Add `.exe`), card shapes and layout, with direct `.json` export.
  For advanced arrangement — custom section ordering, icon packs, embedded fonts and full JSON
  control — write or import a `.kanso-theme.json` file: [docs/THEMES.md](docs/THEMES.md), with
  examples in [docs/themes/](docs/themes/).
- **Plugins**: eleven official ones ship with Kanso (how long a game takes, Steam reviews and
  news, ProtonDB and Steam Deck compatibility, PCGamingWiki, Nexus Mods, GG.deals prices, price
  history, what to play tonight, today's pick, the library of an itch.io account). Those that contact a site
  other than Steam are off until you switch them on, and background batch filling can be toggled
  and throttled in *Settings → Plugins*. To write your own: [docs/PLUGINS.md](docs/PLUGINS.md).

![The same Home page under eight themes: five built in and three from theme files, with the page tabs at the top, at the bottom, on the left and in the side panel](docs/screenshots/themes-demo.gif)

Themes and plugins talk to Kanso only through the formats described in those guides. They are
your own work: publish them wherever you like, under the licence you choose.

**Made by others.** Nobody approves or hosts them here: each lives in its author's own
repository, listed on GitHub under the topics
[`kanso-theme`](https://github.com/topics/kanso-theme) and
[`kanso-plugin`](https://github.com/topics/kanso-plugin). Add the topic to yours and it is
listed too. Questions, ideas and show-and-tell go in the [Discussions](https://github.com/SpheralComa441/Kanso/discussions).

## Privacy and security

- **No server, no telemetry.** Requests go from your PC straight to the stores and services
  Kanso reads, and to nothing of ours. Every request, to whom, when and what it carries:
  [PRIVACY.md](PRIVACY.md).
- **Your password never passes through Kanso.** Signing in to a store is optional and always
  happens on the store's own page (your browser, or a separate window showing the store's
  page): Kanso does not read, save or send your password or your two-factor codes. Only the
  session the store issues stays on your PC, encrypted for your Windows user (on a Mac, with a
  key kept in your keychain) or as the store's own cookies in a profile used by that window
  alone; it is used with that store and nothing else, and *Sign out* deletes it. What is kept
  and where, store by store, with the files to read to check each statement:
  [docs/ACCOUNTS.md](docs/ACCOUNTS.md).
- **A theme cannot carry code**, and **a plugin cannot reach your files, your settings or the
  interface**: it returns data, and Kanso draws it.

The whole picture, and how to report a problem privately: [SECURITY.md](SECURITY.md).

## Status

Kanso is young and in active development (0.7.x); it has been built by very few people and
tried on very few PCs, and on even fewer Macs. Over 500 automated tests cover the store
parsers, the local SQLite library and portable JSON backups, Smart Collections, the in-app
updater, the theme validator and every official plugin, while the installers for Windows and
the app for the Mac are built and tested automatically on every release — yet much of what
talks to a real store client or a live web service has still been exercised mostly against
recorded or constructed data. What nobody has seen working yet is listed, line by line, in
[docs/MANUAL-TESTS.md](docs/MANUAL-TESTS.md). If something does not work on your PC or Mac,
[open an issue](https://github.com/SpheralComa441/Kanso/issues): it is the most useful thing
you can do for the project.

## Building from source

You need Node.js 22 and a stable Rust toolchain, on Windows 10 or 11, or on a Mac with macOS 14
or later and Apple's command line tools (`xcode-select --install`).

```bash
npm install
```

```bash
npx tauri build
```

`npm run dev` opens a browser preview with a sample library on any system. The layout of the
code, the checks to run and how a release is made: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).
To contribute: [CONTRIBUTING.md](CONTRIBUTING.md).

## Code signing policy

The installers are not signed yet. Kanso is applying for the free code signing that the
SignPath Foundation offers to open source projects; this is the policy its signed releases
will keep.

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/).

- **What is signed**: only the program and the installers built from the source in this
  repository by the [Release workflow](.github/workflows/release.yml), on GitHub's own
  runners. Nothing built on somebody's PC is signed.
- **The Mac app** is outside this policy: it has an *ad-hoc* signature, which shows that the app
  is whole and not who made it (see [On a Mac](#on-a-mac)).
- **Committers and reviewers**: [SpheralComa441](https://github.com/SpheralComa441)
- **Approvers**: [SpheralComa441](https://github.com/SpheralComa441)
- Kanso has one maintainer, who holds every role. Changes from anyone else arrive as pull
  requests and are read by the maintainer before they are merged, and each release is
  approved by hand.
- **Privacy policy**: [PRIVACY.md](PRIVACY.md). Kanso has no server of its own to send
  anything to; what it asks other services for, and when, is listed there.

## Licence

Kanso is free software, released under the
[GNU General Public License, version 3 or later](LICENSE). The fonts bundled with it are under
the SIL Open Font License ([public/font-licenses.txt](public/font-licenses.txt)).

Kanso is not affiliated with Valve, Epic Games, GOG, Ubisoft, Electronic Arts, Blizzard,
Microsoft, Amazon, Rockstar Games, Riot Games, Cognosphere, NVIDIA, itch.io or any other
company whose store or service it reads. Their names and marks belong to their owners. The
screenshots show an invented library.
