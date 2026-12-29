import { doc, RELEASES, REPO } from "./links";
import type { SiteText } from "./text";

/** The words of the site in English. They follow the README: a change there belongs here too. */
export const en: SiteText = {
  lang: "en",
  title: "Kanso, the game launcher that also finds your deals",
  description:
    "A free game launcher for Windows and Mac: your PC games from 11 stores in one library, the deals of four stores, a newer DLSS game by game. No Kanso account, no telemetry.",
  otherLanguage: { lang: "it", label: "Italiano" },
  skip: "Skip to the content",
  nav: { label: "Sections", deals: "Deals", dlss: "DLSS", bigPicture: "Big Picture", plugins: "Plugins", privacy: "Privacy", download: "Download", source: "Source code" },

  hero: {
    title: "The game launcher that also finds your deals and updates your DLSS.",
    lede: "Your PC games from 11 stores in one library, and your Mac games from 6. No Kanso account, no telemetry, nothing to pay.",
    windows: "Download for Windows",
    mac: "Download for Mac",
    needs: "Windows 10 or 11, 64-bit. macOS 14 or later.",
    firstTime: "Both ask whether you trust it, the first time: what to do.",
  },
  themes: {
    label: "Theme of this page",
    text: "Nine themes are built in. Pick one, and this page wears it too.",
    guide: <a href={doc("docs/THEMES.md")}>Make your own</a>,
  },
  mini: {
    label: "A small copy of Kanso's library, with invented games",
    search: "Search the library...",
    scan: "Scan",
    tabs: ["Home", "Store", "News", "Statistics", "Emulators"],
    library: "Library",
    all: "All games",
    platform: "Platform",
    playTime: "Play time",
    never: "not yet played",
    play: "Play",
    caption: "A small copy of Kanso's library, with invented games.",
    captionFilter: "Pick a store in its side panel.",
  },

  stores: {
    title: "Your games, before you sign in to anything",
    text: (
      <>
        <p>
          Kanso finds what is installed from every store you use. Of Steam, Epic Games, GOG and, on Windows, Ubisoft
          Connect it also lists the games you own and have not installed, from the files those apps keep on your computer.
        </p>
        <p>
          From Steam&rsquo;s come your play time, your achievements and what reaches you through your Steam family, with no
          sign-in and no API key.
        </p>
      </>
    ),
    both: "On Windows and Mac",
    windows: "On Windows",
    loose: "And what no store gave you",
    looseItems: ["loose .exe games, or apps on a Mac", "more than twenty emulators, with their games"],
  },

  deals: {
    title: "Your deals, in the launcher",
    text: (
      <>
        <p>
          Thousands of discounts from Steam, Epic Games, GOG and the Microsoft Store in one page, with the games Epic gives
          away.
        </p>
        <p>
          The search asks Steam and GOG themselves, <em>For you</em> is worked out on your computer from what you play, and
          a deal opens in its store&rsquo;s app if you have it. Like one to be told when it is about to end.
        </p>
      </>
    ),
    alt: "The Store page of Kanso: how many deals there are, the free games, the highest discount and what ends soon, tabs for each store, and the deals with old and new price",
  },

  dlss: {
    title: "A newer DLSS, game by game",
    text: (
      <>
        <p>
          Kanso sees which version of DLSS each game carries and, when you ask, brings in a newer one: from another of your
          games, from a file or, if you turn it on, from NVIDIA.
        </p>
        <p>
          It goes in only if Windows confirms that NVIDIA signed it, and the original is always kept, one button away.
        </p>
        <p className="quiet">
          On Windows only. It is new: <a href={doc("docs/DLSS.md#not-yet-tried-on-windows")}>what is still to be tried</a>.
        </p>
      </>
    ),
    alt: "The DLSS page of Kanso's settings: the games that carry DLSS with the versions they have, a button to update those behind and one to restore the original of those already updated",
  },

  bigPicture: {
    title: "A Big Picture for the TV, included",
    text: (
      <p>
        Your library, the deals and the statistics from the sofa, with a controller and in the theme you use. It steps aside
        for the game and comes back when the game closes.
      </p>
    ),
    pick: "Pages of Big Picture",
    views: {
      home: { name: "Home", text: "The selected game fills the screen, with one row of games in sight at a time." },
      library: { name: "Library", text: "Covers over the whole screen, and every filter a button away." },
      store: { name: "Store", text: "The discounts of the four stores, with old price, new price and when they end." },
      tonight: { name: "Tonight", text: "When you cannot decide, three cards face down. Turn one and play it." },
      now: { name: "Now playing", text: "Go back to Kanso during a game, and it asks: back to the game, or close it?" },
      stats: { name: "Statistics", text: "Hours, achievements and the games played most, made to be read from the sofa." },
      search: { name: "Search", text: "A keyboard on screen, and the signs of the controller you are holding." },
    },
    guide: <a href={doc("docs/BIG-PICTURE.md")}>Every command, and how it behaves beside Steam</a>,
  },

  plugins: {
    title: "Plugins you do not have to trust blindly",
    text: (
      <>
        <p>
          Each runs in a sandbox and in a process of its own: no access to your files or your settings, and only the sites
          written under its name. A theme carries no code at all.
        </p>
        <p>
          Eleven come with Kanso. Those that contact a site other than Steam are off until you switch them on.
        </p>
      </>
    ),
    items: [
      "How long a game takes",
      "Steam reviews",
      "Steam news",
      "ProtonDB and Steam Deck",
      "PCGamingWiki",
      "Nexus Mods",
      "GG.deals prices",
      "Price history",
      "What to play tonight",
      "Today's pick",
      "itch.io library",
    ],
    guide: <a href={doc("docs/PLUGINS.md")}>Write your own</a>,
    alt: "The Plugins page of Kanso's settings: each plugin has a switch and, under its description, the sites it contacts",
  },

  more: {
    title: "What else it does",
    statsAlt: "Statistics: a heatmap of the days played in the year, streaks, the comparison with the year before, the most played games and the hours by platform",
    gameAlt: "A game's sheet: Play with its launch profile, play time, last session, achievements, status, description and personal notes",
    items: [
      ["Statistics", "The year day by day, streaks, hours by store and genre. Kanso times the games of the stores that do not."],
      ["Up next", "What to pick up again and a queue of what to play after it, on a Home that follows the season."],
      ["Smart Collections", "They fill themselves from your rules: stores, genres, statuses, tags, hours."],
      ["Launch profiles", "Up to eight for each game: another executable, its own arguments and variables."],
      ["News", "About PC games and hardware, from the sites' own public feeds."],
      ["Quick palette", "Ctrl+K, or ⌘K on a Mac, to find a game and start it from anywhere."],
      ["A backup that changes system", "Hours, statuses and notes go from a PC to a Mac and back, in one file with no keys in it."],
      ["Accessibility", "Text size, high contrast, less motion and high-legibility fonts, on top of any theme."],
      ["Four languages", "English, Italian, Spanish and Russian."],
      ["Light", "An installer of about 8 MB on Windows, and thousands of games that scroll as easily as twenty."],
    ],
  },

  privacy: {
    title: "Nobody in the middle",
    items: [
      [
        "No server, no telemetry",
        <>
          Requests go from your computer straight to the stores and services Kanso reads, and to nothing of ours.{" "}
          <a href={doc("PRIVACY.md")}>Every one is listed</a>.
        </>,
      ],
      [
        "Your password stays yours",
        <>
          Signing in to a store is optional and happens on the store&rsquo;s own page. Kanso does not read, save or send your
          password. <a href={doc("docs/ACCOUNTS.md")}>What it keeps, and where</a>.
        </>,
      ],
      [
        "Nothing to pay",
        <>
          Kanso is free software, and there is no paid version. <a href={REPO}>The code is there</a> to check all of this.
        </>,
      ],
    ],
  },

  download: {
    title: "Download Kanso",
    windows: {
      name: "Windows",
      needs: "Windows 10 or 11, 64-bit",
      button: "Download the installer",
      steps: [
        "Open the file you downloaded.",
        <>
          Windows SmartScreen says it does not recognise the app: choose <b>More info</b>, then <b>Run anyway</b>.
        </>,
      ],
      why: "It says so because the installer does not have a publisher's certificate yet.",
    },
    mac: {
      name: "Mac",
      needs: "macOS 14 or later, Apple silicon and Intel",
      button: "Download the disk image",
      steps: [
        <>
          Open the file and drag Kanso to <b>Applications</b>.
        </>,
        "Open Kanso. macOS stops it: close the message, without moving Kanso to the Trash.",
        <>
          In <b>System Settings &gt; Privacy &amp; Security</b>, under <b>Security</b>, choose <b>Open Anyway</b> and confirm.
        </>,
      ],
      why: "It says that it could not check Kanso, not that it found something: Apple checks the apps of those who pay for its developer program.",
    },
    check: (
      <>
        Do it only if you trust what is built here. Each release lists the SHA-256 sums of its files, to check that yours is
        the one that was built: <a href={RELEASES}>all the releases</a>.
      </>
    ),
    young: (
      <>
        Kanso is young: very few people have built it, and it has run on very few PCs and on even fewer Macs. The Mac version
        has yet to be seen with the stores&rsquo; real apps. If something does not work on yours,{" "}
        <a href={`${REPO}/issues`}>open an issue</a>: it is the most useful thing you can do for it.
      </>
    ),
  },

  footer: {
    links: [
      ["Source code", REPO],
      ["What's new", doc("CHANGELOG.md")],
      ["Discussions", `${REPO}/discussions`],
      ["Report a problem", `${REPO}/issues`],
      ["Privacy", doc("PRIVACY.md")],
      ["Security", doc("SECURITY.md")],
      ["Code signing policy", doc("README.md#code-signing-policy")],
      ["Licence: GPL-3.0-or-later", doc("LICENSE")],
    ],
    page: "This page has no cookies and no statistics. GitHub serves it, and your browser asks GitHub which release is the latest.",
    marks:
      "Kanso is not affiliated with Valve, Epic Games, GOG, Ubisoft, Electronic Arts, Blizzard, Microsoft, Amazon, Rockstar Games, Riot Games, Cognosphere, NVIDIA, Apple, itch.io or any other company whose store or service it reads. Their names and marks belong to their owners. The screenshots show an invented library.",
  },
};
