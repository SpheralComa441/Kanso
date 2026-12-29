<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="">
</p>

<h1 align="center">Kanso</h1>

<h3 align="center">The game launcher that also finds your deals and updates your DLSS.</h3>

<p align="center">
  For Windows and Mac. Your PC games from 11 stores in one library, and your Mac games from 6.<br>
  No Kanso account, no telemetry, nothing to pay, and plugins that run in a sandbox.
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><img src="https://img.shields.io/github/v/release/SpheralComa441/Kanso?label=download&cacheSeconds=300" alt="Latest release"></a>
  <a href="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml"><img src="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml/badge.svg" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><b>Download</b></a> ·
  <a href="#on-a-mac">On a Mac</a> ·
  <a href="#whats-new">What's new</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#big-picture">Big Picture</a> ·
  <a href="#themes-and-plugins">Themes and plugins</a> ·
  <a href="README.it.md">Italiano</a>
</p>

<p align="center"><sub>The Mac version comes with the releases after 0.7.1.</sub></p>

![Kanso on Windows, open on its Home, and in front of it Kanso on a Mac, open on the library under the Aurora theme](docs/screenshots/windows-and-mac.webp)

## Where Kanso does more

<table>
<tr>
<td width="50%" valign="top">

**Your deals, in the launcher**

![The Store page of Kanso: how many deals there are, the free games, the highest discount and what ends soon, tabs for each store and for you, and the deals with old and new price](docs/screenshots/store.webp)

Thousands of discounts from Steam, Epic Games, GOG and the Microsoft Store in one page, with the games Epic gives away. The search asks Steam and GOG themselves, *For you* is worked out on your computer from what you play, and a deal opens in its store's app if you have it.

</td>
<td width="50%" valign="top">

**A newer DLSS, game by game**

![The DLSS page of Kanso's settings: the games that carry DLSS with the versions they have, a button to update those behind and one to restore the original of those already updated](docs/screenshots/dlss.webp)

Kanso sees which version of DLSS each game carries and, when you ask, brings in a newer one: from another of your games, from a file or, if you turn it on, from NVIDIA. It goes in only if Windows confirms that NVIDIA signed it, and the original is always kept. On Windows only; [what is still to be tried](docs/DLSS.md#not-yet-tried-on-windows).

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Your games, before you sign in to anything**

![The library as a grid of covers, each with its store, with Smart Collections, Add .exe, catalog export and sort controls; the cover under the pointer shows its genre, the play time and how long it takes to finish](docs/screenshots/library.webp)

Also those you own and have not installed: Kanso reads them from the files that Steam, Epic Games, GOG Galaxy and, on Windows, Ubisoft Connect keep on your computer. From Steam's come your play time, your achievements and what reaches you through your Steam family, with no sign-in and no API key.

</td>
<td width="50%" valign="top">

**Plugins you do not have to trust blindly**

![The Plugins page of Kanso's settings: each plugin has a switch and, under its description, the sites it contacts](docs/screenshots/plugins.webp)

Each runs in a sandbox and in a process of its own: no access to your files or your settings, and only the sites written under its name. A theme carries no code at all.

</td>
</tr>
<tr>
<td width="50%" valign="top">

**A Big Picture for the TV, included**

![The Library in Big Picture under the Aurora theme: six covers in a line, over the whole screen and behind the see-through bars with the pages, the number of games, the filters and the buttons, and the focus on a game](docs/screenshots/big-picture-library.webp)

Your library, the deals and the statistics from the sofa, with a controller and in the theme you use. When you cannot decide, three cards face down do it for you.

</td>
<td width="50%" valign="top">

**The same Kanso on a Mac**

![The Store page of Kanso on a Mac, under the Kanso Viola theme, with the discounts of the four stores](docs/screenshots/mac-store.webp)

The library, the Store, the themes, the plugins and Big Picture are those of Windows, with the six stores that have an app there and without DLSS, in one file for Apple silicon and Intel. A backup carries your library from one system to the other. [What changes on a Mac](#on-a-mac).

</td>
</tr>
</table>

**Nothing to pay.** Kanso is free software, and there is no paid version: Big Picture, themes,
plugins and statistics are all in the one you download.

**Nobody in the middle.** There is no Kanso account to create, no server of ours and no telemetry:
[every request it makes is listed](PRIVACY.md), and the code is here to check it.

## What's new

- **Kanso on the Mac** (in the releases after 0.7.1): Steam, Epic Games, GOG, the EA app,
  Battle.net and the Riot Client in one library, with the Store, the themes, the plugins and Big
  Picture, from macOS 14. [How to install it, and what changes](#on-a-mac).
- **A backup that changes system** (in the releases after 0.7.1): play time, statuses, favourites,
  notes and edits go from a PC to a Mac and back, in one file with no keys in it.
- **Epic's new launcher** (in the releases after 0.7.1): a preview for now, it writes down the
  games it installs in a new place, and Kanso finds them there too. With that launcher alone, the
  games you have not installed are listed once you sign in to Epic.
- **Deals in the store's own app** (0.7.1): with Steam, the Epic Games Launcher, GOG Galaxy or the
  Microsoft Store installed, a deal opens on the game's page inside the app; otherwise in the
  browser.
- **Big Picture, over the whole screen** (0.7.0): larger covers, a Store whose filters stay
  out of sight until you call them, *What should I play tonight?*, *Now playing*, Statistics and News, the
  volume and the network of the PC.
- **A Store that goes on as you scroll** (0.6.0): the discounts of the four stores page after page,
  in place of a showcase of a few dozen, and the prices of [GG.deals](https://gg.deals) as a plugin.

Everything, version by version: [CHANGELOG.md](CHANGELOG.md).

## What it does

![The Home page of Kanso with the page tabs at the top and the side panel with the collections, the statuses and the stores: what to pick up again and what to play next](docs/screenshots/home.webp)

- **One library.** Kanso finds the games of Steam, Epic Games, GOG, Ubisoft Connect, EA app,
  Battle.net, the Xbox app, Amazon Games, Rockstar Games Launcher, Riot Client and HoYoPlay on
  your PC, plus the folders and individual `.exe` executables of loose games you point it at
  (with individual scanner toggles in Settings). Of Steam, Epic Games, GOG and Ubisoft Connect it
  also lists what you own but have not installed. Once you sign in, on the store's own page, it does
  so for the EA app and Battle.net too, and for Xbox it lists the games you have started at least
  once on a PC. On a Mac it works with the stores that have an app there: see
  [On a Mac](#on-a-mac).
- **Yours to restyle.** A theme is a single `.json` file that changes colours, fonts, shapes
  and motion, and rearranges the side panel, the navigation tabs (position, style, colours and
  animations) and the Home, Store, News and Statistics pages. It carries no scripts, no CSS and
  no web addresses, and Kanso checks every value before using it: you can try a stranger's theme
  without running anything of theirs.
- **Yours to extend.** Plugins add sections to a game's sheet, labels to the covers, commands,
  parts of the Home page, and whole libraries of games from other services.
- **Light.** A native window, an installer of about 8 MB on Windows, and a library of thousands of games that
  scrolls as easily as one of twenty.

| | |
|---|---|
| ![A game's sheet: Play with its launch profile, play time, last session, achievements, status, description, personal Markdown notes and, at the bottom, the version of DLSS with an update available](docs/screenshots/game.webp) | ![Statistics: 365-day annual activity heatmap, streaks, year-over-year comparison, platform and genre filters, most played games and hours by platform](docs/screenshots/statistics.webp) |

![The same library under four of the built-in themes](docs/screenshots/themes.webp)

![Switching between Home, Store, News, Statistics and Emulators from the top navigation bar, with hover tint, soft wave frame and fade transitions](docs/screenshots/navigation-demo.gif)

The pictures on this page show the interface of Kanso in the preview that `npm run dev` opens, with
an invented library in place of its sample one; those of the Mac have the three window buttons of
macOS drawn in.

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
- **It steps aside for the game** and comes back to the front when the game closes. If you go
  back to Kanso before that, it asks: back to the game, or close it? With an Xbox controller its own button
  can take you there and back (experimental, off until you turn it on; Windows only).
- **The PC, from the sofa**: volume, network, battery, sleep, restart and shutdown. It has sounds
  and a screensaver, and both can be turned off.

| | |
|---|---|
| ![A game's sheet in Big Picture under the Kanso Menta theme, with the description and the genres, Play, a launch profile, favourite, status, Up next, and one line with play time, last session, achievements, time to finish, Steam reviews and compatibility](docs/screenshots/big-picture-game.webp) | ![The Store in Big Picture under the Kanso Viola theme: discounts with old price, new price and when they end, over the whole screen, and the focus on a deal](docs/screenshots/big-picture-store.webp) |
| ![What should I play tonight, in Big Picture under the Kanso OLED theme: three cards, two of them face down and the one in the middle turned, with the picture of its game behind](docs/screenshots/big-picture-tonight.webp) | ![Now playing, in Big Picture: the picture of the open game fills the screen, with its logo and, below, Back to the game and Close game](docs/screenshots/big-picture-now.webp) |
| ![The Statistics in Big Picture under the Aurora theme: hours played, last 30 days, games played, achievements, the hours of the last twelve weeks and the covers of the games played most](docs/screenshots/big-picture-stats.webp) | ![The search in Big Picture under the Kanso Ambra theme, with the letters typed so far, how many games match them and the keyboard on screen](docs/screenshots/big-picture-search.webp) |

Every command, how to start it with Windows and how it behaves beside Steam:
[docs/BIG-PICTURE.md](docs/BIG-PICTURE.md).

## Features

- **Store**: the discounts of Steam, Epic Games, GOG and the Microsoft Store, loaded as you
  scroll (up to a hundred pages for each store, thousands of games), plus the free games and a
  choice of deals from other shops, with a search that asks Steam and GOG themselves, filters by
  discount and price, and picks close to what you play. A deal opens in its store's app when you
  have it. Like one to keep it aside, and be told when it is about to end.
- **DLSS** (on Windows): a game's sheet shows the versions it carries of Super Resolution, Frame
  Generation and Ray Reconstruction. On request Kanso updates them, keeping the originals and
  accepting only libraries signed by NVIDIA. How it works, and what is still to be tried on a real
  PC: [docs/DLSS.md](docs/DLSS.md).
- **Library**: a grid of covers or a compact list, flexible sorting (title, recent activity,
  playtime, launches, achievements), instant search, **Smart Collections** that fill
  themselves from your rules, matching all of them or any (platforms, statuses, genres, tags,
  playtime ranges and keywords, to include or to leave out, shared as
  `.kanso-collections.json`), up to 8 per-game **launch profiles** (alternate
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
  move from one item to the next with a connected controller.
- **Portable local backup & automatic snapshots**: export and import settings, Smart
  Collections, favourites, statuses, notes, play sessions and user themes in a single secret-free
  `.kanso-backup.json` file that works on Windows and on a Mac, whichever it comes from, and enable
  periodic background snapshot rotation (configurable interval, retention limit and folder, with
  one-click restore).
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
- **News** about PC games and hardware, from the sites' own public feeds.
- **Emulators**: more than twenty are recognised (RetroArch, Dolphin, PCSX2, DuckStation, RPCS3,
  PPSSPP and others), with the games in the folders their own settings list or, for the few whose
  settings Kanso does not read, in those you add. Kanso starts
  the emulator with the game and downloads nothing. See [docs/EMULATORS.md](docs/EMULATORS.md) (in Italian).
- **In-app updates**: Kanso finds, checks and installs its new versions, when you say yes: see
  [Updates](#updates).
- **Navigation**: a bar at the top for **Home**, **Store**, **News**, **Statistics** and
  **Emulators**; a theme can change its place, its style, its colours and its animations.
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

The Mac version comes with the releases after 0.7.1. Get `Kanso_…_universal.dmg` from the
[Releases page](https://github.com/SpheralComa441/Kanso/releases), from the most recent release that
has it (a release can be for Windows alone): one file for Apple silicon and Intel, for macOS 14 or
later. Open it and drag Kanso to the *Applications* folder; from there it can also update itself.

The Mac version is new. Its automated tests pass on a Mac, but nobody has seen it yet with the
real store clients, a controller or a TV: [tell us](https://github.com/SpheralComa441/Kanso/issues)
how it goes on yours.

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

What this page says of the PC holds for the Mac too, except for this:

| | On a Mac |
|---|---|
| **Stores** | Steam, Epic Games, GOG, EA app, Battle.net and Riot Client. Ubisoft Connect, the Xbox app with Game Pass, Amazon Games, Rockstar Games Launcher and HoYoPlay have no client for the Mac, so Kanso does not offer them there |
| **Not installed yet** | Of the games you own on Epic Games, GOG, EA and Battle.net, those made for the Mac, and the few for which Kanso cannot tell. What Kanso reads of Steam does not say which are, so its games are all listed, also those made only for Windows |
| **Loose games** | Apps (`.app`), or the folders they are in, in place of `.exe` files |
| **Emulators** | Those that are made for the Mac too |
| **Not there** | DLSS, whose files belong to Windows games, and going back to Kanso with the Xbox button |

| | |
|---|---|
| ![The library of Kanso on a Mac under the Aurora theme: the games of Steam, Epic Games, GOG, EA app, Battle.net and Riot Client in one grid, with Add app in place of Add .exe](docs/screenshots/mac-library.webp) | ![A game's sheet on a Mac, with Show in Finder in place of Open folder](docs/screenshots/mac-game.webp) |

![The Home of Big Picture on a Mac, with the battery beside the clock and the signs of a PlayStation controller at the bottom](docs/screenshots/mac-big-picture.webp)

### Updates

Once installed, Kanso checks GitHub Releases automatically on startup (configurable in
*Settings → General*) and offers to download, SHA-256 verify and install new versions directly
in the app, in a dialog styled to match your active theme. Windows and Mac normally
come out together, with the same version number: each Kanso takes its own file, and does not offer
you a version made for the other system alone.

![The in-app update dialog styled to match the active theme, showing the release notes of Kanso 0.7.1 and SHA-256 verification](docs/screenshots/updater.webp)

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

![The same Home page under eight themes: five built in and three from theme files, one of which puts the page tabs at the bottom](docs/screenshots/themes-demo.gif)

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
tried on very few PCs, and on even fewer Macs. About 800 automated tests cover the store
parsers, the local SQLite library and portable JSON backups, Smart Collections, the in-app
updater, the theme validator and every official plugin, while the installers for Windows and
the app for the Mac are built and tested automatically on every release — yet much of what
talks to a real store client or a live web service has still been exercised mostly against
recorded or constructed data. Among what is still to be seen on a real computer are the update of
DLSS in a game, and the Mac version with the stores' real apps. What nobody has seen working yet is listed, line by line, in
[docs/MANUAL-TESTS.md](docs/MANUAL-TESTS.md) (in Italian). If something does not work on your PC or Mac,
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
