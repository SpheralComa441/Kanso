# Big Picture

A full-screen view of Kanso for a controller and a TV: one game at a time fills the screen, and
one row of games is in sight below it. It wears the theme in use, whichever it is.

## Opening it

- **F11** (`⇧⌘F` on a Mac), or the button with the screen in the top bar, or *Big Picture* in the
  quick palette (`Ctrl+K`, `⌘K` on a Mac).
- Holding **☰** on the controller, where *Settings → General* leaves the controller on.
- *Settings → General → Big Picture → Start Kanso in Big Picture*, to find it at every start.
- From outside, by starting Kanso with the argument `--big-picture`. If Kanso is already open,
  its window comes to the front in Big Picture.

Big Picture opens on the screen Kanso's window is on. To use the TV, move the window there
first. **F11** again, or *Menu → Back to the desktop view*, leaves it: the window goes back to
the size and place it had.

What is different on a Mac, beyond the keys, is [at the end](#on-a-mac).

### Starting it with Windows

1. In the Start menu, find Kanso, right-click it and choose *Open file location*: a folder opens
   with Kanso's shortcut. Copy it.
2. Right-click *Start*, choose *Run*, type `shell:startup` and press Enter
   ([Microsoft's instructions](https://support.microsoft.com/en-us/windows/configure-startup-applications-in-windows-115a420a-0bff-4a6f-90e0-1934c844e473)).
   Paste the shortcut in the folder that opens.
3. Right-click the pasted shortcut, choose *Properties*, and at the end of *Target* add a space
   and `--big-picture`, after the closing quotation mark if there is one.

## Commands

| Controller | Keyboard | What it does |
|---|---|---|
| Left stick, directional pad | Arrows | Move |
| A | Enter, Space | Choose, play |
| B | Esc | Back |
| X | F, `Ctrl+K` (`⌘K` on a Mac) | Search |
| Y | I | On Home, details of a game; in the Library, the filters; on a deal, *Like* |
| ⧉ (View) | R | In the Library, the filters; in the Store, the tabs of the stores and the filters; in News, topics and sites |
| LB, RB | Q, E | Page before, page after |
| LT, RT | Page Up, Page Down | In the Library, another letter; in the Store, another store; in News, a screenful |
| ☰ | M | Menu |

The buttons are named here as on an Xbox controller. The line at the bottom of the screen shows
the signs of the controller last used (Xbox, PlayStation or Nintendo), or the keys when it was
the keyboard. The mouse works too.

X, or F, opens the search: type on the keyboard on screen (Y is the space, X deletes) or on a real
one. ☰, Enter or the *Search* key show what is found in the page itself: from Home and the Library
in the Library, whatever its filters were, from the Store in the Store. The words are at the top,
beside the clock. X again changes them; B takes them away and goes back to where you were.

From anywhere in a long list, the button of the filters goes to them without moving the list.
B, down, or the same button again go back to the game that was selected. In the Store they are
there only meanwhile: the button makes them appear, and going back takes them away.

On Home, down and up go from one row to the next and back; each row keeps the game that was
selected in it. The line at the bottom says, on the left, which row comes next. Up from the
first row goes to the pages and to the search and the volume at the top.

At the top right are the search, the volume of the PC, how it is connected (cable, Wi-Fi, or *No
internet*), the battery where there is one, and the time. In very large text only what fits is
there. The volume opens the menu on its line: left and right change it by five, A mutes it, and
the mouse drags it.

## The pages

- **Home**: a row at a time: the games played last, the ones in *Up next*, the favourites, the
  most played and, last, the deals for you: the ones the Store picks by the games you play. A row
  with nothing in it is not there, nor are the ones switched off for the desktop's Home in
  *Settings* (the deals go with *For you*); in a small library, one more has the other
  games. *All games*, at the end of each row of games, opens the Library; after it are the
  commands of the plugins in use, such as *What should I play tonight?*.
- **Library**: every game, how many they are, and filters by collection, platform and genre,
  *Installed only* and the order. A filter shows its name until it is set, then what it is set to;
  in very large text, its sign alone. *Menu → Big Picture settings → Compact Library*, also in *Settings → General*,
  makes the covers smaller, with more of them in sight.
- **A game's sheet**: play or install, the launch profiles, the favourite, the status, *Up next*
  (when its five places are taken, Kanso asks which game gives up its own), the description and
  the genres, and one line of figures: play time, last session, achievements and,
  from each plugin in use that has a short label for the covers, that label (how long the story
  takes from *HowLongToBeat*, the share of good reviews on Steam from *Review scores*). Below, down
  goes to the achievements, with the easiest one left and the rarest you have where the store says
  how many players have each (Steam does), and to the panels of the plugins in use.
- **Store**: the same discounts as the Store of the desktop view. ⧉ (View), or R, opens the tabs
  of the stores and, under them, the filters: lowest discount, highest price and order; up and
  down go from one line to the other. LT and RT change store also while they are closed, and the
  tabs show for two seconds. *Filters*, in the line at the bottom, has a number when some are set
  and a warning sign when a store did not answer: *Retry* is beside the filters. The page of a
  deal opens in the store's app when it is installed (Steam, Epic Games Launcher, GOG Galaxy,
  Microsoft Store) and in the browser otherwise: either way it takes a mouse and a keyboard.

- **News** and **Statistics** are in the menu: B, or another page, leaves them, and B goes back to
  the page you came from. News has the articles of the sites left on in the desktop's News page:
  A shows what one is about, and from there it opens in the browser. Statistics has the figures of
  the library, the hours of the last twelve weeks, a week at a time, the games played most and the
  hours by genre and by platform.

*What should I play tonight?*, and any other command of a plugin, is at the top of the menu too.
Its cards lie face down: A turns one, and pressed again plays the game (or opens its sheet, if it is
not installed); Y turns them all, and on a card already turned opens the sheet; X asks for other
cards; B closes.

In the Library and in the Store the covers take the whole height of the screen: they go on, dimmed,
behind the bar at the top, the filters of the Library and the line at the bottom. What is selected stops between
them, where nothing covers it. *High contrast*, in *Settings*, makes what is behind the words
almost solid.

Emulators, the links of the plugins, the News sites, editing a game and the other settings are in
the desktop view.

## While a game is open

Going to Kanso without closing the game, with `Alt+Tab` (`⌘Tab` on a Mac) for instance, opens
**Now playing**:

![Now playing: the picture of the open game fills the screen, with its logo and, below, Back to the game and Close game](screenshots/big-picture-now.webp)

- **Back to the game** puts it in front again.
- **Close game** asks first, then tells the game to close as the cross of its window does, and
  waits up to eight seconds: the game can save, or ask something. If it is still open Kanso says so,
  and only then is there *Force it to close*, which stops the game at once, after another question.
- **B** stays in Kanso, with the game open behind. *Menu → Now playing*, or *Play* on that game,
  opens the page again.

Kanso finds the game by its program, as it does to measure the play time: a game whose program it
does not recognise has no such page. For an emulated game, what is closed is the emulator.
Windows does not let Kanso close a game that runs as administrator: that one is closed from the
game.

### With the Xbox button

This is an experiment, on Windows only, off until you turn on *Menu → Big Picture settings → Return
to Kanso with the Xbox button*, also in *Settings → General*. Then a short press of the button with
the Xbox logo (*Guide*), while something else is in front of Big Picture, brings Kanso back: with a
game open, on **Now playing**. Pressed again, it goes back to the game.

- **Others answer to it too.** In Windows a short press opens Game Bar: turn that off in *Windows
  Settings → Gaming → Game Bar*. In Steam it opens the overlay or Steam itself: look for *Guide
  button focuses Steam* in *Settings → Controller*. Kanso cannot keep the button for itself, and
  changes neither setting.
- **Held down**, or pressed with another button, it is left to Windows, to Steam and to the
  controller, which switches off that way.
- **The game goes on** behind Kanso, and may still hear the controller: pause it first. One in
  exclusive full screen goes to the taskbar until you return to it.
- **It may not work** with a game that runs as administrator, which Windows may keep in front, and
  it does not in the *Xbox mode* of Windows 11, which
  [keeps the button for itself](https://docs.xbox.com/build/gdk-and-engines/handheld/handheld-launchers).
- **Xbox controllers only**, and those that pass for one. The PS button of a PlayStation
  controller and the Home button of a Nintendo one are not read.

Kanso stays behind the game, with no animation and no picture on screen, and hardly reads the
controller. When the game closes it comes back to the front. That works for the games started
from Big Picture whose program Kanso can recognise, the same it can measure the play time of;
for an emulated game, what it waits for is the emulator. A game open for less than three minutes
is given 45 seconds to come back before it counts as closed: some start their publisher's
launcher, end, and are started again by it.

## Pictures

The wide pictures and the logos come from Steam and, with your own key, from
[SteamGridDB](https://www.steamgriddb.com). A game of another store takes them from the Steam
page that has exactly its title. Where there are none, the cover, blurred, and the title take
their place; so they do for a logo with nothing drawn in it, such as the plain grey box Steam
serves for Battlefield 6. They are looked for only while Big Picture is open, for the games in
sight, and kept in the folder `art` of Kanso's data; what each request carries is in
[PRIVACY.md](../PRIVACY.md).

## Power, volume, sounds, screensaver

- **Menu → Power** puts the PC to sleep, restarts it or shuts it down, always after a question.
  Kanso asks Windows without closing anything by force: a program with unsaved work can hold the
  shutdown up, as it does from the Start menu. *Sleep* is there only on a PC that has it.
- **The volume** is the one of the PC, for the speakers or the TV in use at that moment: what
  Windows shows changes too. Turning it up also takes the mute away.
- **The network** says only whether there is internet and by which way. The name and the strength
  of a Wi-Fi are not shown: Windows and macOS give them only to
  the programs allowed to know where the PC is.
- **Sounds** accompany moving and choosing. Turn them off in *Menu → Big Picture settings*, or
  in *Settings → General*.
- **The screensaver** shows the pictures of the games on Home and the time after five minutes
  without a command, or after as many as you choose, or never. It does not start while a game is
  open. The first button only wakes the screen up.

## If the controller does something odd

- **It moves the mouse, or a press does something else as well**: on the desktop, Steam can turn
  a controller into a mouse and a keyboard. In Big Picture, Kanso ignores the keys and the clicks
  that arrive together with a press of the controller, whichever they are; the desktop view does
  not. To switch it off in Steam: *Settings → Controller → Desktop Layout → Edit → Disable Steam
  Input*, or quit Steam.
- **Nothing happens**: Kanso listens only while its window is the one in front, but for the
  [Xbox button](#with-the-xbox-button). Click it once.

## On a Mac

Nobody has tried Big Picture yet in full screen on a Mac, nor with a TV or a real controller there:
what remains to be seen is in the [manual tests](MANUAL-TESTS.md#su-mac) (in Italian). This is what
is meant to be different.

- **Keys**: `⇧⌘F` opens Big Picture and leaves it, as does *View → Big Picture* in the menu bar, and
  `⌘K` opens the search. The other keys are the ones above. Those of macOS go on working: `⌘Q` quits
  Kanso, `⌘H` hides it.
- **Full screen** is the one of macOS, with a space of its own. Leaving it as in any other app, with
  the green button of the window, leaves Big Picture too.
- **From outside**, the command is `open -n -a Kanso --args --big-picture`. To find Big Picture when
  the Mac starts, turn on *Start Kanso in Big Picture* and add Kanso to *System Settings → General →
  Login Items*.
- **Power**: the first time you restart the Mac or shut it down from here, macOS asks you to let
  Kanso control `loginwindow`, which is what does it. After a no, it is allowed again in *System
  Settings → Privacy & Security → Automation*. Sleep needs no permission.
- **The volume** is the one of the output in use. Many TVs and screens on the HDMI port keep theirs
  to themselves: then Kanso shows none.
- **No internet** means here that the Mac is on no network: one that does not reach the internet is
  not told apart.
- **Close game** asks the game as *Quit* in its menu does. *Force it to close* is the same as on
  Windows.
- **The Xbox button** does not bring Kanso back: macOS keeps that button for itself.
- **A Nintendo controller**: A, B, X and Y are the buttons with those letters, because macOS names
  them so. On Windows they are the ones in the places of an Xbox controller, and the line at the
  bottom shows the letter each of them has.
