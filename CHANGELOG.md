# Changelog

What changes from one release of Kanso to the next, most recent first.

## Unreleased

- **Backups: the hours of two PCs add up.** Restoring a backup on a PC where you had already played kept, for each game, the larger of the two totals: 14 hours in the backup and 2 on the new PC stayed 14. Now they are 16, and no hour is counted twice, however many times you restore it. If it has already happened to you, make a new backup and restore it at once: the totals are put right and nothing else changes. Only for a game whose hours GOG Galaxy counts too does it take the old backup, which also brings back the notes, the statuses and the settings of that day. Steam's games were never affected, because their hours are Steam's own.
- **Backups: a game that changed its id does not come back twice.** A store's account and its launcher can know the same game by two ids, and when you install it Kanso keeps the launcher's. Restoring a backup made before that brought back the old entry too, as not installed, and its play sessions were in the statistics twice. Now everything the backup has of it goes to the game you have, its place among the next games to play included, and the same goes for a new PC that knows the game by another id. Kanso recognises it by the sessions the two have in common, by its title in the same store or, if it is an emulated game, by where its file is. When that is not enough to be sure, as with two editions that are both installed or both played, the second entry still comes back rather than mixing two games up. One that an earlier restore left in your library stays there: if its hours are the same ones, hide it, and they leave the statistics.
- **Statistics: a streak across New Year counts whole.** The longest streak of the year stopped at January 1st while the current one went on, so in January the current streak could be longer than the longest. Now a streak has all its days in both years.

## 0.8.1

- **Backups: every one that Kanso writes can be restored.** A backup over 32 MB was saved without a word and then refused as not valid: two themes with all the fonts they may carry were enough. Kanso now restores backups of up to 512 MB, those already saved included. A larger one is not written, because it would be of no use: Kanso says so when you ask for it, and skips the automatic one. Kanso 0.8.0 and older still refuse the ones over 32 MB.
- **Backups: the whole library comes back.** Restoring stopped at 10,000 games, 100,000 play sessions and 64 themes, and left out the others without saying so. There is no such limit any more. Two readings of Steam's counter with the same start and the same length are no longer taken for one.
- **Backups: a session keeps its longer time.** A backup made while a game was running has only the first part of that session. Restoring a later one now brings the session to its full length, where before it was skipped because it was already there; an older backup never makes a session shorter.
- **Statistics: up to date while they are open.** The hours, the weeks, the calendar and the streaks follow the game that is running, a restored backup and the day that changes, without leaving the page and coming back. Steam's games have their hours from Steam's own counter, which Kanso reads at each scan: for them the page changes then. The same goes for Statistics in Big Picture and for the activity of the last month in a game's sheet.

## 0.8.0

- **Kanso on the Mac.** One app for Apple silicon and Intel, from macOS 14, with the same library, Store, News, statistics, themes, plugins and Big Picture as on Windows, in the same four languages. Apple has not checked it (*notarized* it), so the first time macOS has to be told to open it: the steps, and the reason, are in the [README](https://github.com/SpheralComa441/Kanso/blob/main/README.md#on-a-mac). It is new: its automated tests pass on a Mac, but nobody has seen it yet with the stores' real apps, a controller or a TV. What is still to be tried is in the [manual tests](https://github.com/SpheralComa441/Kanso/blob/main/docs/MANUAL-TESTS.md).
- **On a Mac: the six stores that have an app there.** Steam, Epic Games, GOG (from GOG Galaxy or from GOG's own installers), the EA app, Battle.net and the Riot Client. Of the games you own and have not installed, those of Epic, GOG, EA and Battle.net are listed only if they are made for the Mac, as far as the store or Kanso can tell; those of Steam are all listed, because what Kanso reads of them does not say it. Ubisoft Connect, the Xbox app with Game Pass, Amazon Games, Rockstar Games Launcher and HoYoPlay are not offered: none of them exists for the Mac.
- **On a Mac: your own games are apps.** *Add local game* takes an `.app`, and a games folder lists the apps in it, up to five levels down. In *Applications* only the apps that say they are games are taken, and the others can be added by hand. *Open folder* is *Show in Finder*. Games for Windows (`.exe`) do not start on a Mac, so they are refused.
- **On a Mac: emulators.** The emulators made for the Mac too are found in *Applications*, and in *Desktop*, *Documents* and *Downloads* when you press *Search this Mac*, with the games folders in their own settings. One made only for Intel on a Mac without Rosetta says so, instead of not starting without a word. See [docs/EMULATORS.md](https://github.com/SpheralComa441/Kanso/blob/main/docs/EMULATORS.md) (in Italian).
- **On a Mac: the store accounts.** Epic Games, GOG, EA and Battle.net. The sessions are encrypted with a key that is made at the first sign-in and stays in your keychain; what is kept and where is in [docs/ACCOUNTS.md](https://github.com/SpheralComa441/Kanso/blob/main/docs/ACCOUNTS.md).
- **On a Mac: a window, a menu bar and keys as macOS has them.** The red button puts the window away and the Dock, or Kanso's icon in the menu bar, brings it back; `⌘Q` quits. `⌘K` opens the palette, `⌘,` the settings, `⇧⌘F` Big Picture.
- **On a Mac: Big Picture** uses the full screen of macOS, and shows and changes the volume, says how the Mac is connected and how much battery it has, and puts it to sleep, restarts it or shuts it down. The first time it restarts it or shuts it down macOS asks you to allow it. See [docs/BIG-PICTURE.md](https://github.com/SpheralComa441/Kanso/blob/main/docs/BIG-PICTURE.md).
- **On a Mac: what is not there.** DLSS, whose libraries are files of Windows games, and going back to Kanso with the Xbox button, which macOS keeps for itself.
- **On a Mac: updates.** Kanso puts the new version in its own place, after checking its SHA-256 sum, its signature and its version, and opens again. It never asks for an administrator's password: where your account may not replace it, it says so and changes nothing.
- **One version for both systems.** A release has the files of Windows and those of the Mac, and each Kanso updates from its own. A version that comes out for one system alone is not offered to the other, on Windows too: before, Kanso would have said that it found no installer.
- **A backup goes from a PC to a Mac, and back.** The games of the other system come in as not installed, with their play time, statuses, favourites and edits. The folders and the programs of the other system are not added to the settings, and a launch profile that names one is not used.
- **The new Epic Games Launcher.** Epic's new launcher, a preview for now, writes down its games in a place of its own: Kanso now finds them, on Windows and on a Mac. On Windows a game that Kanso already finds in another way stays as it is.
- **Teamfight Tactics has its name**, on Windows too. It was listed as *Teamfighttactics*.
- **Launch profiles: a few more variables are refused**, on every system: every one whose name begins with `DYLD_`, `LD_` or `__XPC_`, and `TMPDIR`, `CFFIXED_USER_HOME` and `ZDOTDIR`. They change which code a program loads, or where it keeps its files.
- **Themes and plugins: hidden files are not read.** What a Mac leaves beside the files it copies or compresses (`._theme.json`, `__MACOSX`) no longer shows as a broken theme or plugin.

## 0.7.1

- **Store: a deal opens in the store's app.** With Steam, the Epic Games Launcher, GOG Galaxy or the Microsoft Store installed, a deal of theirs opens on the game's page inside the app; without the app, and for the other shops, it opens in the browser as before. It is so on the Store page, on Home and in Big Picture.

## 0.7.0

- **Big Picture: more room.** On Home the picture of the selected game fills the whole screen, its logo is at the top and the covers, larger, at the bottom, with nothing in between; *Play* and *Details* are no longer buttons, since the line at the bottom already says which button does what. The Library shows six larger covers in a line instead of eight, and only the selected one has its title below; its filters are on one line beside the number of games, which takes the place of the heading. *Compact Library*, in *Menu → Big Picture settings* and in *Settings → General*, makes the covers smaller and shows more of them.
- **Big Picture: covers over the whole screen.** The Library and the Store go on behind the bar at the top, the filters of the Library and the line at the bottom, up to the edges of the screen; on Home the picture does. What is written there lies on see-through glass, with the covers behind it dimmed, and is still pressed with the mouse; what is selected always stops clear of it. With *High contrast* in *Settings* the glass is almost solid.
- **Big Picture: a search that shows what it finds on the page.** The search is now only the words and a keyboard, larger and in the middle of the screen. Enter, ☰ on the controller or the *Search* key show the results in the Library or in the Store themselves, with their covers, filters and order: in the Library the titles that begin with the words come first. The words stay at the top, beside the clock; B takes them away and goes back to where you were, page, game or deal and point of the list included. The Store no longer asks the stores at every pause in typing, but once. Left and right go round the ends of the rows of the keyboard.
- **Big Picture: a Store with only the deals in sight.** The tabs of the stores and the filters appear over the list when you press ⧉ (View) on the controller or R on the keyboard, with the focus already on the first filter; B closes them and goes back to the deal you were on, with the list where it was. LT and RT change store also while they are closed: the tabs then show for two seconds. While they are out of sight, *Filters* in the line at the bottom says how many are set, and has a warning sign when a store did not answer.
- **Big Picture: "What should I play tonight?" with cards to turn.** What the plugins' commands propose now fills the screen: the cards lie face down, A turns one and then plays it, Y turns them all or opens the sheet, X asks for others, and behind them is the picture of the game just turned. The commands are at the top of the menu and at the end of the rows of Home.
- **Big Picture: Statistics and News.** Two new pages, in the menu. Statistics has the figures of the library, the hours of the last twelve weeks (each week says its own when selected), the games played most and the hours by genre and platform. News has the articles of the sites left on in the News page, with topics and sites behind ⧉ (View) or R. B goes back to the page you came from.
- **Big Picture: "Now playing".** When you go to Kanso while a game is open, a page asks what to do with it: *Back to the game*, *Close game*, or B to stay in Kanso. It is at the top of the menu too, and *Play* on that game opens it. Closing is asked of the game as the cross of its window does, after a question, so that it can save; only if it is still open after eight seconds is there *Force it to close*, with a question of its own.
- **Big Picture: back to Kanso with the Xbox button (experimental).** With *Return to Kanso with the Xbox button*, in *Menu → Big Picture settings* and in *Settings → General*, a short press of the button with the Xbox logo during a game brings Kanso in front, on "Now playing", and another one goes back to the game. It is off until you turn it on, and works with Xbox controllers only. Windows' Game Bar and Steam answer to that button too: [docs/BIG-PICTURE.md](https://github.com/SpheralComa441/Kanso/blob/main/docs/BIG-PICTURE.md) says how to take it away from them.
- **Big Picture: volume and network at the top.** Beside the search are the volume of the PC and how it is connected, by cable or Wi-Fi, or that there is no internet. The volume is changed in the menu, with left and right; A mutes it.
- **Big Picture: what the plugins know, in a game's sheet.** Below the achievements are the panels of the plugins in use (how long it takes to finish, reviews, ProtonDB, the game's news, prices). Above the list of the achievements are the easiest one left and the rarest you have, for the games whose store says how many players have each. A button beside *Play* adds the game to *Up next* or takes it off; when the five places are taken, it asks which game gives up its own.
- **Big Picture: deals for you, on Home.** The last row has the deals chosen for your library, as the desktop's Home does: A for the details, Y for *Like*. It is off where *For you* is switched off for the desktop's Home.
- **Big Picture: more rows on Home.** Down goes from the games played last to *Up next*, to the favourites and to the most played, one row in sight at a time, and each row keeps its place. The rows switched off for the desktop's Home are off here too. *All games*, at the end of each row, opens the Library.
- **Big Picture: a game's figures in one line.** The sheet shows, beside *Play*, the play time, the last session, the achievements and what the plugins in use say in a word, such as how long the story takes from HowLongToBeat. The achievements are below, one press down.
- **Big Picture: large text.** At 160% text the filters of the Library no longer push the covers out of sight, and with a theme that enlarges the text as well the title on Home is no longer squashed.
- **Big Picture: opening the menu no longer moves the page.** It left everything 32 pixels to the left until Big Picture was closed.
- **Big Picture: the search has a button** beside the clock, for the mouse and for who does not know X.

## 0.6.0

- **Big Picture: Kanso on a TV, with a controller.** A full-screen view in the theme in use: the selected game fills the screen with its wide picture and its logo, the others wait in a row below. It has the Home, the Library with its filters, a game's sheet (play or install, launch profiles, favourite, status, description, achievements), a search with a keyboard on screen (Latin, and Cyrillic in Russian) and the Store. It opens with **F11**, from the button in the top bar, from `Ctrl+K`, by holding ☰ on the controller, at every start if you choose so in *Settings → General*, or with the argument `--big-picture`, also when Kanso is already open. From anywhere in a long list, Y in the Library and ⧉ (View) in the Store go to the filters, and B back to the same place. A game started from there leaves Kanso behind it, at rest, and Kanso comes back to the front when the game closes. The menu can put the PC to sleep, restart it or shut it down, always after a question and never by force. Moving has quiet sounds, and after five minutes without a command a screensaver shows the games' pictures and the time; both can be changed or switched off. The guide: [docs/BIG-PICTURE.md](https://github.com/SpheralComa441/Kanso/blob/main/docs/BIG-PICTURE.md).
- **Big Picture: wide pictures and logos.** They come from Steam's own artwork, from SteamGridDB with your key, and for the games of other stores from the Steam page that has exactly the same title. A logo with nothing drawn in it (Steam serves a plain grey box for Battlefield 6) is left out. They are looked for only while Big Picture is open, for the games in sight, and kept in the folder `art` of Kanso's data; the library's database does not change. What leaves the PC: [PRIVACY.md](https://github.com/SpheralComa441/Kanso/blob/main/PRIVACY.md).
- **Store: every discount of Steam and GOG, a page at a time.** The Store no longer reads only the stores' showcases (about 30 Steam deals, 24 of GOG's): Steam is read through its store search filtered on discounts (with prices, end dates, pictures and genres from its store service, `IStoreBrowseService/GetItems`), GOG through its catalog (`catalog.gog.com/v1/catalog`, discounted games and packs only, in the country's currency), and the next page comes when the end of the list comes into view. After three pages in a row that add nothing to what is shown, a *Load more* button takes over. A search box, a lowest discount, a highest price and a *Featured* order join the orders there were; the search, the price and the orders Steam and GOG can do are sent to them (the lowest discount, and the orders they cannot do, apply to what was read). The tabs count what each store says it has. Each page is kept for 30 minutes; requests to a store are spaced out and asked again after a network error, a 429 or a 5xx; a store that does not answer is named, with *Retry*, and the others stay; when none answers, the page says that, also under a search or a filter. Steam's prices come without their currency, which its featured lists give: if they do not answer, Kanso uses the one it knows Steam sells in there (the euro also in Sweden and Denmark), and where it knows none Steam counts as not answering rather than show its prices as dollars. A liked Steam deal not among the pages read is looked up on Steam when the *Liked* tab opens; a liked GOG deal not read is listed as *Not among the deals loaded*, not as over. Epic's free games and the other shops (CheapShark, prices in USD) are read whole as before. What leaves the PC: [PRIVACY.md](https://github.com/SpheralComa441/Kanso/blob/main/PRIVACY.md).
- **Store: the Microsoft Store's discounts.** A new source and tab: the games on sale in the Microsoft Store for Windows and Xbox, 40 at a time as the list scrolls, in the country's currency, from the same list the store's web site shows (`apps.microsoft.com`); for each, the price paid without Game Pass and the day the sale ends come from Microsoft's product catalog (`displaycatalog.mp.microsoft.com`). The Microsoft Store takes no search: the search box, the price limit and the order apply to the pages read of it, and its tab counts what is shown (with a *+* while it has more). If the catalog does not answer, the deals are listed without their end, in the currency it gave for other games of the same page or else in the country's; where Kanso does not know the country's currency, the store counts as not answering (with *Retry*) rather than show its prices as dollars. A liked Microsoft Store deal not among the pages read is listed as *Not among the deals loaded*. The bundled themes list the new tab after GOG; a theme of yours that names its tabs shows it only once you add `microsoft` (the deals are under *All* in any case). The Settings' descriptions of Steam's and GOG's lists now say that every discount is read.
- **Store: Epic's discounts, not only its free games.** The Epic tab lists, after the games Epic gives away this week and the ones announced, every game on sale in Epic's store (some 2,300 in Italy in December 2026), 40 at a time as the list scrolls, with the price in the country's currency and the day the sale ends, from the search Epic's own store page makes (`store.epicgames.com/graphql`, games on sale only). Bundles, which Epic lists there without a price, are left out; a game given away is listed once, as a gift. Like the Microsoft Store, Epic takes no search: the search box, the price limit and the order apply to the pages read of it. Epic's store answers some networks with a check for browsers (Cloudflare): there, the Epic tab shows its free games as before. A liked Epic deal not among the pages read is listed as *Not among the deals loaded*.
- **Plugin: GG.deals prices.** A new official plugin, off until you switch it on, shows in a Steam game's sheet the lowest price now and the historical low on the official stores, in the region you choose (prices in that region's currency), and, if you tick it, the same on keyshops, from the [GG.deals](https://gg.deals/api/) Prices API (`api.gg.deals/v1/prices/by-steam-app-id`), with a link to the game on GG.deals as its terms ask. It needs your own free key (personal use; the account's email address must be confirmed first, and the plugin says so when GG.deals asks for it). It is an alternative to *Price history* while IsThereAnyDeal does not register new apps. A plugin's request that fails on the network no longer repeats its address in the error shown, so a key in the query stays out of it.

## 0.5.1

- **DLSS.** *Restore the original* no longer puts an older library back over the one an update of the game brought. Kanso now notes beside each library it puts what it put, by version and size (`<name>.kanso-put`). Once another library takes that place (an update or a repair of the game, another program), that one counts as the original: *Restore the original* leaves it in place, and the next *Update* keeps it instead of the old one. Originals kept by Kanso 0.5.0 or earlier have no note and go back as before.

## 0.5.0

- **Plugins in a process of their own.** Each plugin in use runs in a copy of Kanso with no window, which ends about a minute after the plugin's last call, and with Kanso however Kanso ends. A call that has not ended at the 30 s limit is ended with that process, whatever kept it going (one long built-in operation, a promise that swallows the stop, a full memory, a request a host holds): before, it could run on for minutes or until Kanso was quit, and Kanso waited behind it, the background labels of every plugin, the update of the plugins' libraries and installing or removing a plugin among them. Nothing a call answers or stores after its 30 s is kept.
- **Library, metadata & backup integrity.** A background metadata sync can no longer overwrite a manual edit saved while it was in flight on a game that was already customised (`commit_enriched_game_from`); an emulated game renamed on disk has its tags looked up again (`tagsLang` is reset with them); a failed atomic save (`write_bytes_atomic`) leaves the existing file in place instead of deleting it; restoring a backup keeps themes that share a display name apart (a matching id wins over a matching name); the Italian CSV export labels its play time column *Minuti giocati*, which is what it holds; twelve names of Steam's software genres (*Utilities*, *Software Training*, *Video Production*, ...) now follow the store's own spellings in Italian, Spanish and Russian, with the earlier spellings still recognised.
- **Scanners, launching, DLSS & news.** Steam soundtracks get their real `steamapps/music` folder; a loose `.exe` lying straight in a shared folder (*Games*, *Downloads*, ...) no longer takes that whole folder as its install dir; `.iso.gz` and `.bin.ecm` games lose the inner extension from their title. A game that needs administrator rights (the HoYoPlay games) now starts through the Windows shell, which asks for permission, where the launch used to fail with error 740 (a launch profile that sets environment variables keeps the error). A DLSS update or restore checks that every copy and every part can be written before it replaces the first one, and an update from NVIDIA removes the older downloaded versions as *Download* already did. News texts resolve `&middot;` and `&minus;`.
- **Themes & appearance.** On Windows a theme file named like its id in another letter case (`Dracula.json`) is no longer counted twice, which made *Save changes* delete it; a theme with six fonts at the 2 MB limit can be read back (theme files up to 20 MiB); the *Theme Editor* keeps the tab transition a whole number of milliseconds, so saving no longer fails on a fraction; the Home background reads the colours of the theme being applied and follows the date while Kanso stays open; light themes show the Rockstar and HoYoPlay badges and the Store notice about liked deals that are about to end in readable colours; the strong focus ring (*Highlight keyboard focus*, controller) is visible on game cards, and genre, tag and emulator tiles show their focus ring in themes with cut or slanted cards.
- **Plugins.** A text cut in the middle of an emoji no longer makes a plugin's call fail; *Technical details* keeps the newest log lines, not the first sixty; a `plugin.json` saved with a byte order mark is accepted; a load error is cut to 400 characters like any other. `steam-reviews` asks again after 12 hours when the Metacritic score could not be read, `protondb` knows the `moderate` confidence, `pcgamingwiki` treats a refusal (429, or anything above 500) as a failure to retry instead of "no page" for 30 days, and `steam-news` keeps what a title says in square brackets. In *Settings*, removing your own copy of an official plugin keeps the official plugin's choices, and a choice made while an install or removal was pending is not lost. Under an older answer still on screen, *Technical details* also shows why the last attempt failed when the plugin logged nothing.
- **Settings.** *Save settings* is no longer refused without a word because of a number in a panel that is not in view, and a save that ends after *Settings* was closed and opened again leaves the new dialog alone; a typed folder that is not a full local path gets its own message (four languages); Enter in a store's sign-in code field or in the tag search of a Smart Collection no longer saves the dialog; the extensions of a custom emulator follow the saved list after *Cancel*; a feed address the app cannot keep is refused when typed; what was being tried in *Settings* ends when the command palette closes it.
- **Library & navigation.** A Smart Collection on *Hidden* or *Not installed* stays open when it is empty instead of showing the whole library, and one saved under a long name stays the one open (its id no longer ends in a dash the save would strip); Ctrl+K works on keyboard layouts without Latin letters; a tag tile opened from the emulators filter lists its games; exporting from *Hidden* no longer drops games that are not installed; the command palette keeps the keyboard's selection under a still pointer; a note being written survives pinning its card, and the card rail waits while the keyboard or the controller is on it; a second SteamGridDB search cannot start with Enter while one is running; release notes show italics inside bold; the Store asks for the offers again when the language or the stores left out changed meanwhile. The controller is ignored while another window has the focus, and a button or direction still held when Kanso comes back does nothing until it is let go.
- **Guides.** `docs/ACCOUNTS.md` also names the account's identifier and the time of the sign-in among what `accounts.json` holds in clear, `docs/DEVELOPMENT.md` lists every scanner, and `docs/MANUAL-TESTS.md` gains what could not be tried on a real Windows PC (the launch with administrator rights, the controller with another window in front, the new DLSS checks, a plugin call that does not end). `docs/PLUGINS.md` says that plugins run in a process of their own, and its new part *The time limit* when Kanso looks at the time and what becomes of a call that does not let itself be stopped.

## 0.4.10

- **Compact game detail sheet when windowed.** When Kanso is not maximized or fullscreen, opening a game now uses a clean, halo-free compact layout showing only essentials (cover, Play/Install & optional launch profile, symmetrical quick icon buttons, platform/version badges, title, genres, brief summary, playtime, last session, achievements progress or launches, and status), with a one-click button to expand to full details and a *Compact game sheet when windowed* toggle (`compactDetailWindowed`) in *Settings → General*.
- **Home seasonal animations on *Kanso OLED*.** Re-enabled the subtle pixel-art Home background animations (`home.effects: "seasonal"`) on the monochrome pitch-black *Kanso OLED* theme, tinted softly to match the theme palette.
- **Redesigned card shadows & glow (`soft`, `strong`, `glow`).** Calibrated card shadow and hover presets across light, dark, and pitch-black OLED canvases so `soft` and `strong` produce crisp, visibly distinct floating depth (even over `#000000` and dark slate backgrounds) and `glow` uses a clean, directional studio under-glow tucked beneath each card instead of muddy four-sided bloom.

## 0.4.9

- **Redesigned monochrome *Kanso OLED* theme.** Rebuilt `docs/themes/oled.kanso-theme.json` as a calm pitch-black (`#000000`) theme paired with soft white and muted grey tones (`#d6d9e0` / `#a8adb8` / `#c8cdd6`), zero ambient lights, glow, or hover sheen, understated matte pill tabs, and solid dark detail tiles — gentle on the eyes and on OLED pixels. (Optional ambient light, surface glow, and cover sheen remain available in the *Theme Editor* for custom themes.)
- **Seamless game detail view across all themes.** Removed the outer rectangular dialog box-shadow and hairline border that appeared around open game sheets when surface glow was enabled, stripped clipping outer shadows on glass tiles, and removed the outer shadow on the classic single-sheet layout so every game detail view blends cleanly into the blurred cover backdrop.

## 0.4.8

- **Built-in *Kanso OLED* theme.** Added a true-black (`#000000`) theme tailored for OLED displays (`docs/themes/oled.kanso-theme.json`, available out of the box in *Settings → Appearance*), featuring obsidian surfaces, electric cyan & ultraviolet accents, pill wave navigation tabs at full halo glow, obsidian glass detail tiles, and a luminous swatch preview.
- **Customizable light effects for all themes.** Extended `effects` in `.kanso-theme.json` and the live *Theme Editor* (*Cards & layout → Light effects*) with validated `ambientLight` (`none`, `prism`, `aurora`, `halo`), `lightIntensity`, `surfaceGlow` (dual-tone card hover halos, glowing active sidebar filament, luminous top-bar hairline, button/input focus glow, and glass specular highlights), and `cardSheen` (diagonal cover light sweep on hover), all pure GPU-composited CSS that automatically respects *Reduce motion*.

## 0.4.7

- **Cleaner, more concise interface copy.** Simplified verbose descriptions, subtitles, and hints across *Add local game (.exe)*, *Settings* (Library, Emulators, Store Accounts, Appearance, Home, Store, DLSS, News, Plugins, Updates, Backups), *Export*, *Edit game*, *Statistics*, and bundled plugin manifests (`howlongtobeat`, `nexus-mods`, `itch-library`) in all four languages (`it`, `en`, `es`, `ru`).
- **Consistent UNC validation.** Updated *Add local game (.exe)* to use the shared `isUncPath` helper so mixed-slash UNC paths display the dedicated UNC error message.

## 0.4.6

- **Library, metadata & backup integrity.** Fixed *Edit game* so saving title/genre edits never wipes scanner-detected executables or falsely enables `customLaunch`, while still letting users explicitly clear a custom override. Fixed stale background metadata enrichment timestamp guards (`commit_enriched_game_from`), deduplicated incoming scan IDs before merge, validated game existence before modifying cover files on disk, prevented plugin library reconciliation from wiping data on transient DB read errors by committing upserts and deletes in a single SQLite transaction, preserved locally enabled plugins and deduplicated smart collections on backup re-import, and switched all JSON/export/account/theme/backup writes to unique sibling atomic temp files.
- **Security, path & parser hardening.** Blocked mixed-slash UNC paths (`/\host`, `\/host`) consistently across Rust and frontend validators, enforced local-path checks on emulator configs, theme reads, and backup `installDir` values, rejected reserved local/internal TLDs (`.local`, `.localhost`, `.lan`, `.home.arpa`, `.internal`, etc.) and unsafe homepage URLs in plugin manifests, capped VDF/ACF nesting depth, guarded timestamp conversions in Deals against integer overflow, prevented Unix `/` root matching in playtime tracking, fixed UTF-8 truncation in GOG auth checks, fixed HTML attribute and `<script>`/`<style>` tag-boundary parsing in News, and eliminated scanner deduplication-set poisoning across Amazon, Rockstar, Battle.net, Riot, and HoYoPlay plus GOG `LastPlayedDates` ordering.
- **Desktop shell, concurrency & bundled plugins.** Serialized store sign-in window creation and profile lifecycle per store, guarded refused-session marking against racing fresh sign-ins, cleaned up Ubisoft/EA profiles on post-capture failure, flushed play sessions and removed the tray icon on the main thread before exiting for in-app updates, serialized Game Pass catalog sync/toggle and respected Battle.net scanner disablement, added DLSS cache generation checks and partial-restore refresh, moved plugin install/remove off the main thread with safe lock ordering and badge-clear notifications, preserved option flags (`-e`/`-g`/`-dvd_path`) when splicing extra emulator args, improved RetroArch `#` path handling and ROM deduplication, and hardened the bundled `howlongtobeat`, `protondb`, and `steam-reviews` plugins.
- **Frontend stability & UX polish.** Fixed React `StrictMode` Tauri event listener leaks and `completeGameDetails` cancellation/poisoning, patched optimistic game updates without leaking merged custom genres into raw store state, fixed stale `t` closures and plugin command races, synchronized Smart Collection search queries and canonical genre matching in Sidebar and Store Picks, passed full-library genres/tags to the Smart Collection builder, prevented `CommandPalette`, `PluginMenu`, and modal stacking overlaps, localized `0m` heatmap tooltips, fixed `CardRail` observer re-attachment, `DlssTile` game-switch races, `AchievementsSection` reloads, `GameExtras` panel refresh ordering, `PluginBlocks` zero-max meters, browser file-picker cancellation, and gamepad `A` initial focus.

## 0.4.5

- **Themed modal transitions & UX polish.** Updated *Add local game (.exe)* to match Kanso's current theme animation style (`motion-backdrop`, `motion-sheet`, `below-header`), scrollable dialog layout, and backdrop `onMouseDown` dismissal. Kept `GameDetail` mounted after first open so close transitions play smoothly, styled library status notices with auto-dismissing tones (`success` / `info` / `error`), made overlapping modal triggers mutually exclusive, allowed removing uninstalled standalone games from the detail sheet, and fixed Escape/Enter propagation across inline editors, Command Palette buttons, and gamepad navigation.
- **Complete folder cleanup & standalone `.exe` re-adding.** Removing a custom folder or executable in *Settings* now deletes orphaned standalone library entries immediately — including hidden files (`isHidden`), preventing stale hidden records from lingering or triggering "already in library" errors when re-adding the game's single `.exe`. Re-adding an absent or hidden standalone `.exe` cleanly restores it to the visible library.
- **Core, scanner, DLSS & backup fixes.** Guarded background metadata enrichment against overwriting newer manual timestamps while preserving `customLaunch` across sync and ID twin merges, kept literal `#` characters in existing ROM/game paths, populated the DLSS game list when downloading libraries directly, skipped HoYoPlay version containers (`1_0`) during detection, enforced `isAbsoluteLocalPath` validation across Rust and preview settings, serialized `config.json` writes with `config_lock` and unique atomic temp files, preserved `@home`/`@library` plugin cache entries, and added `plugin:*` filters plus key-safe tag toggles in Smart Collections.

## 0.4.4

- **Add individual local games (`.exe`).** Add single game executables directly to your library alongside custom game folders, without scanning an entire directory (also supporting games launched via files such as `Launcher.exe`). Includes a dedicated *Add local game (.exe)* dialog accessible from the Library toolbar (customizable via `library.showAddGame` in themes), the empty-library screen, and the `Ctrl+K` Command Palette (`Add local game (.exe)…`), plus full list management and an independent *Individual games (.exe)* scanner toggle (`customExecutables`) in *Settings → Library*.
- **Safe tracking, title overrides, portable backups & non-destructive removal.** Automatically suggests clean titles while preserving custom display titles across rescans, keeps `installDir` empty when an `.exe` lives in a shared folder (such as *Desktop*, *Downloads*, or *Games*) so playtime tracking and DLSS checks stay scoped, merges existing local executables safely on backup import, and adds a one-click *Remove from library* button on the game detail sheet that never touches files on disk.

## 0.4.3

- **Periodic automatic backups (`autoBackup`).** Scheduled background snapshot rotation keeps up
  to *N* copies of portable `.kanso-backup.json` archives in a configurable folder (defaulting to
  the Kanso config folder), configurable in *Settings → Library* and `config.json` (interval,
  retention count, custom folder picker, live snapshot list, *Backup now*, and one-click *Restore*).
- **Boolean rules in Smart Collections.** Smart Collections now support `ALL` / `ANY` combinators,
  multi-platform include/exclude lists, multi-genre & multi-tag (`ANY`/`ALL`) matching, status
  include/exclude (including unassigned status), playtime range filters, never-played/installed
  flags, and a dedicated modal rule builder (*New Smart Collection* / *Edit rules*) with live
  match counts.
- **Additional read-only Windows scanners & per-scanner toggles.** Added non-invasive Windows
  detectors for **Amazon Games** (`GameInstallInfo.sqlite` + `fuel.json` + Registry), **Rockstar
  Games Launcher** (Windows Registry), **Riot Client** (`RiotClientInstalls.json` +
  `*.product_settings.yaml` + Registry), and **HoYoPlay** (Windows Registry). Every launcher
  scanner can now be toggled individually in *Settings → Library* and via `disabledScanners` in
  `config.json`.
- **Official `protondb` compatibility plugin & richer plugin queue.** Added the bundled
  `protondb` plugin (disabled by default) fetching Linux/Proton tiers and Steam Deck Verified
  statuses with configurable `badgeMode`, `showDeck`, and `minConfidence` plugin settings. Enriched
  the `game_payload` passed to plugins with `version`, `isFamilyShared`, and profile ID/names,
  plus configurable background queue throttling (`pluginBackgroundFill`, `pluginBatchPauseMs`),
  `start_plugin_batch_fill`, and live `plugins:batch-progress` status in *Settings → Plugins*.
- **Annual statistics, 365-day activity heatmap, streaks & filters.** *Statistics* now features an
  interactive timeframe selector (all-time, recent weeks, or specific calendar year), a 365-day
  GitHub-style activity heatmap, current/longest streak metrics, year-over-year delta comparison,
  and platform/genre filtering. Themes can customize defaults via `stats.defaultRange`,
  `stats.showHeatmap`, `stats.showStreaks`, and `stats.heatmapColor` (`--stats-heatmap-color`).
- **Per-game launch profiles (`LaunchProfile`).** Define up to 8 launch profiles per game (custom
  executable path, arguments, environment variables with security blocklist, and working directory)
  in *Edit game*, switch the active profile directly on the game detail sheet, or quick-launch any
  profile from the `Ctrl+K` Command Palette. Playtime tracking automatically monitors profile
  executables.
- **Library export & shareable Markdown game cards.** Export the filtered library or entire
  catalog as Markdown tables, formula-safe CSV (with UTF-8 BOM), or structured JSON via the
  themed Export modal (`library.showExport` in themes and *Export* in Command Palette), with
  default format/columns/notes inclusion configurable in *Settings → Library* (`exportDefaults`)
  and one-click Markdown card copy on game detail sheets.

## 0.4.2

- **Optional independent Genres list expansion.** *Settings → General → Side panel* now includes an
  *Expand genres list on click* toggle (`expandGenresOnClick` in `config.json`). Turning it off lets
  clicking *Genres* open only the Genres tile grid in the main panel without unfolding the sidebar
  list, while keeping a dedicated arrow button beside *Genres* to expand or collapse the list on
  demand.

## 0.4.1

- **Accurate Steam Family switching and active licence sync.** Switching or leaving a Steam Family
  (or switching Steam accounts on the same PC) now immediately removes uninstalled games from the
  previous family that are no longer covered by an active licence in `licensecache`, prevents
  previously played family games from reappearing via `localconfig.vdf` or stale entries in
  `packageinfo.vdf` (while keeping played Free-to-Play games and historical play sessions intact),
  respects `excludefromsharing` flags, selects the active Steam account via `loginusers.vdf`
  (`MostRecent`), and streams the new family's games into the library up front during scan.

## 0.4.0

- **Portable local backup (`.kanso-backup.json`).** *Settings → Library* can now export and import
  settings, Smart Collections, favorites, statuses, custom genres, personal notes, launch
  arguments, play sessions and installed user themes in a single JSON archive. API keys and plugin
  secrets are stripped automatically, and importing merges data idempotently without overwriting
  local credentials.
- **Full live visual theme editor.** The side-panel theme editor now covers four live-preview tabs
  (*Colors*, *Fonts*, *Tabs*, *Cards & layout*) for `nav`, `cards`, `layout`, `detail` and
  `library` options, and lets you export any draft directly as a `.kanso-theme.json` file.
- **Quick command palette (`Ctrl+K`) and gamepad navigation.** Press `Ctrl+K` (or click the
  `Ctrl K` badge in the search bar) to search and launch games, open Smart Collections, jump
  between pages, switch themes or run plugin commands. Connected controllers can navigate cards,
  tabs and dialogs spatially with the D-pad or left stick (toggleable in *Settings → General* and
  `config.json`).
- **Library sorting and JSON Smart Collections.** Sort the library by title, recent activity,
  playtime, launch count or achievements (with themeable defaults under `library.defaultSort` and
  `library.showSort`), save any filtered view as a Smart Collection in the sidebar, and share
  collections via `.kanso-collections.json`.
- **Per-game personal notes and launch arguments.** Write Markdown notes directly on any game's
  sheet without freezing automatic metadata sync, search notes from the header bar, and pass
  quote-aware custom launch arguments straight to a game's executable without invoking a shell.
- **Faster startup and security/reliability fixes.** On-demand code-splitting for secondary views
  and dialogs, async cover decoding, isolated HTTP cookie jars, SSRF hardening for custom RSS
  feeds, stricter CSP, atomic SQLite migrations/indexes, and scanner fixes across Steam, Epic, EA,
  Xbox, standalone folders, RetroArch archives and bundled plugins.

## 0.3.3

- **Customizable page navigation tabs.** *Home*, *Store*, *News*, *Statistics* and *Emulators*
  now sit by default in a horizontal top bar with muted theme-tinted tabs that light up on hover
  and cross-fade in and out with a soft wave-illuminated frame. Every aspect is customizable in
  `.kanso-theme.json` under `nav`: placement (`top`, `bottom`, `sidebarTop`, `sidebarBottom`) and
  alignment, graphics (`tabStyle`, radius, border width, padding, spacing, bar backdrop,
  icon/label/count toggles), custom colors and resting tint, plus highlight animations (`wave`,
  `pulse`, `shimmer`, `none`), speed, glow, and selection transitions (`fade`, `slide`, `none`).

## 0.3.2

- **Translated user categories with no cross-language duplicates.** Genres added by hand from a
  game's sheet or edited manually in *Edit game* now follow interface language switches across
  Italian, English, Spanish and Russian (covering official Steam genres, aliases and common
  sub-genres such as *Shooter* / *Sparatutto* or *Pixel Art* / *Пиксельная графика*), normalize
  into the active language on input, and deduplicate against store genres across languages while
  keeping personal labels untouched.

## 0.3.1

- **Consistent genres, tags and descriptions across language switches.** Switching the interface
  language back and forth (for example Italian → Russian → Italian, or across English and Spanish)
  cancels any previous-language metadata sync in flight, refreshes installed games in batches
  instead of hitting per-app rate limits, and heals any genres left in another language.

## 0.3.0

- **In-app updates.** Kanso checks GitHub Releases automatically at startup (can be toggled or
  triggered manually in *Settings → General*) and proposes new versions in a dialog styled to
  match the active theme. Choosing *Update now* downloads the matching Windows installer
  directly in-app, checks its SHA-256 sum, runs the upgrade and restarts into the new version.

## 0.2.3

- **Emulated games in Favorites.** Emulated games marked with the star are now counted in
  *Favorites* and listed there alongside the rest of the library.

## 0.2.2

- **Accurate counts on the Genres and Tags tabs.** The platform tabs at the top of *Genres* and
  *Tags* (including *Emulators*) now count only the games that actually have at least one genre
  or tag, leaving out entries without any.

## 0.2.1

- **Emulators on the Genres page.** Next to the stores at the top of *Genres*, an *Emulators*
  tab divides the emulated games by genre and opens them on the chosen genre.

## 0.2.0

- **Genres and tags by platform.** The tiles of genres and of tags have a row of platforms
  above them: pick one and the tiles count that platform's games alone, and a tile opens the
  library on that genre and that platform. While the tiles are open, the platforms of the side
  panel do the same instead of leaving the page. A theme can take the row away
  (`categories.platforms`).
- Requests now name the version of Kanso that makes them; they all said 0.1.0.
- New pages in the repository: [PRIVACY.md](https://github.com/SpheralComa441/Kanso/blob/main/PRIVACY.md)
  lists every request Kanso makes, to whom and when, and the guides say how to share a theme
  or a plugin (the GitHub topics `kanso-theme` and `kanso-plugin`).
- The README says that Kanso needs Microsoft's WebView2, which the installer downloads where
  it is missing.

## 0.1.0

The first public release.

- **One library for every store.** Steam, Epic Games, GOG, Ubisoft Connect, EA app,
  Battle.net and the Xbox app are found on the PC, together with the folders of loose games
  you point Kanso at. A game installed through two stores is listed once.
- **The games you own but have not installed**, read from what the store clients keep on the
  PC (Steam, Epic, GOG Galaxy, Ubisoft Connect) with no sign-in, and, if you choose to sign
  in, from the accounts of Epic, GOG, Ubisoft, EA, Battle.net and Xbox. The Game Pass catalog
  for PC is an option of its own. *Install* hands a game to its store's client. The games
  that reach you through Steam family sharing are marked, installed or not.
- **Covers, descriptions, genres and tags** from SteamGridDB (with your own free key) and the
  Steam store, in the language of the interface.
- **Play time, last session, status and statistics.** Steam's own counters are read from its
  local files; games of other stores are timed by Kanso while they run. Each game can be
  marked as backlog, playing, finished or abandoned. Steam achievements are read from the
  client's local cache.
- **Home**, with what to resume, a queue of what to play next, the most played, suggestions
  by genre and the best discounts, over a pixel-art background that follows the season, the
  holidays and, if you like, the weather.
- **Store**: current discounts and free games of Steam, Epic, GOG and other shops, with the
  ones you like kept aside and an alert when they are about to end.
- **News** about PC games and hardware from the sites' own public feeds.
- **Emulators**: about twenty are recognised, each with the games in the folders its own
  settings list.
- **DLSS**: the versions a game carries, and, on request, an update that keeps the original
  and accepts only libraries signed by NVIDIA.
- **Themes**: eight built in, an editor for colours and fonts, and theme files that can
  restyle and rearrange the whole interface without carrying any code.
- **Plugins**, run in a sandbox: sections in a game's sheet, labels on the covers, commands,
  parts of the Home page and whole libraries of games. Nine official ones are included.
- **Accessibility**: text size, high contrast, reduced motion, legible fonts, stronger focus,
  on top of any theme.
- Italian, English, Spanish and Russian.
