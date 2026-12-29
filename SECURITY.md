# Security

## Reporting a problem

Please do **not** open a public issue for something that could put users at risk. Use
GitHub's private report instead: the **Security** tab of this repository, *Report a
vulnerability* (or <https://github.com/SpheralComa441/Kanso/security/advisories/new>).

Say what you found, how to reproduce it and which version of Kanso you used. You will get an
answer as soon as the report is read; Kanso is kept by very few people in their spare time,
so allow a few days. A fix is published with a new release, and you are credited in its notes
unless you prefer not to be.

Only the latest release is supported.

## What Kanso is built to protect

Kanso runs on your PC or Mac, with your own user's rights, and has no server of its own. The
things it is designed never to let happen are these; a way around any of them is a
vulnerability, and we want to hear about it.

- **Your passwords.** Signing in to a store is optional and always happens on the store's own
  page. Kanso does not read, save or send a password or a two-factor code. What stays on the PC
  is the session the store issues (a token encrypted for your Windows user, or on a Mac with a
  key kept in your login keychain; or the store's own cookies in a browser profile used by that
  sign-in window alone); it is used with that store alone and deleted by *Sign out*. Details,
  store by store: [docs/ACCOUNTS.md](docs/ACCOUNTS.md).
- **Your data.** No telemetry, no analytics, no account with us. Requests go from your PC
  straight to the services Kanso reads (the stores and their public catalogues, SteamGridDB
  with your own key, the deal and news sources you keep switched on, a weather service if you
  turn the weather on, NVIDIA's repository if you turn DLSS downloads on, the hosts a plugin
  declares), and nowhere else. The full list, request by request: [PRIVACY.md](PRIVACY.md).
- **Themes are data.** A theme file is validated value by value against closed lists: it
  cannot carry CSS, scripts, paths or addresses of remote resources. Importing a stranger's
  theme can make Kanso ugly, not unsafe. See [docs/THEMES.md](docs/THEMES.md).
- **Plugins are guests.** A plugin runs in a sandbox with no access to files, to the
  interface or to Kanso's settings, and reaches only the `https` hosts its manifest declares,
  which you see before switching it on. What it returns is data that Kanso draws. A game
  brought by a plugin's library can open only a web page or a game client from a closed list
  the plugin declared. See [docs/PLUGINS.md](docs/PLUGINS.md).
- **What is started.** A game is started by its id in the local database; the address or the
  program to run never comes from the interface, a theme or a web page. In-app updates download
  only from this repository's official GitHub Releases over HTTPS (validating every redirect
  hop against GitHub's hosts) and verify the file's SHA-256 sum against `SHA256SUMS.txt` and
  GitHub's asset digest before launching the installer.
- **How Kanso replaces itself on a Mac.** There is no installer: after the same checks Kanso
  unpacks the new app next to its own, makes sure that its signature is whole and that it is Kanso,
  in the version that was announced, and only then exchanges the two. It never asks for an
  administrator's password: where your account may not replace Kanso, it says so and changes nothing.
  The new app does not carry the mark macOS puts on what is downloaded, so you are not asked to
  approve it again: what vouches for it is GitHub and the SHA-256 sum, not a certificate.
- **The camera and the microphone of your Mac.** Kanso uses neither, and gives them to no page it
  shows, a store's sign-in included. macOS may still ask about them in Kanso's name, for an emulator
  Kanso started that wants them: what you allow then holds for whatever Kanso starts directly.
- **Your PC's power.** Putting the PC to sleep, restarting it and shutting it down are three fixed
  actions of Big Picture's menu, asked of the system only while Big Picture is open and after a
  question, and never by force. A theme, a plugin or a web page has no way to ask for them.
- **The game that is open.** Big Picture can close it, after a question: by asking it to, and by
  force only if it stays open and after a second question. The interface names the game, by its id
  in the database, never a process: Kanso ends only the processes of that game's own program, and
  checks each one again just before.
- **The controller during a game.** Kanso reads it behind another window on Windows only, only for
  the Xbox button, only while Big Picture is open and once you turn that on. It looks at whether
  that button, or another together with it, is pressed; it keeps nothing, and takes nothing away
  from the game. To come to the front it sends Windows one movement of the mouse by zero pixels, and
  if that is not enough one press of Alt.
- **Your games' files.** Kanso changes none of them, with one exception you have to ask for:
  updating a game's DLSS libraries, which keeps the original next to the new file and only
  accepts a library Windows confirms as signed by NVIDIA. See [docs/DLSS.md](docs/DLSS.md).

## What is outside

- A plugin you install is code you chose to run in that sandbox, with the network access it
  declares: it can send what Kanso shows it (your list of games, never files or keys) to
  those hosts. Install plugins from people you have reason to trust.
- Kanso cannot protect you from other software on your PC, or from a store's own client.
- The installer is not signed with a publisher certificate yet, so Windows SmartScreen warns
  on first run. Download it only from this repository's Releases page (or via Kanso's in-app
  updater, which checks the published SHA-256 sum automatically), and compare its SHA-256 sum
  with the one published there.
- The Mac app is signed *ad hoc* and not notarized by Apple: its signature shows that it is whole,
  not who made it, and macOS asks you to approve it the first time
  ([how, and why](README.md#on-a-mac)). What tells you that it is ours is where you downloaded it
  from, and the same SHA-256 sums.
