import { doc, RELEASES, REPO } from "./links";
import type { SiteText } from "./text";

/** Le parole del sito in italiano. Seguono il README.it: una modifica là va fatta anche qui. */
export const it: SiteText = {
  lang: "it",
  title: "Kanso, il launcher che ti trova anche le offerte",
  description:
    "Un launcher di giochi gratuito per Windows e Mac: i tuoi giochi PC da 11 store in un'unica libreria, le offerte di quattro store, un DLSS più recente gioco per gioco. Nessun account Kanso, nessuna telemetria.",
  otherLanguage: { lang: "en", label: "English" },
  skip: "Vai al contenuto",
  nav: { label: "Sezioni", deals: "Offerte", dlss: "DLSS", bigPicture: "Big Picture", plugins: "Plugin", privacy: "Privacy", download: "Scarica", source: "Codice" },

  hero: {
    title: "Il launcher che ti trova anche le offerte e ti aggiorna i DLSS.",
    lede: "I tuoi giochi PC da 11 store in un'unica libreria, e quelli per Mac da 6. Nessun account Kanso, nessuna telemetria, niente da pagare.",
    windows: "Scarica per Windows",
    mac: "Scarica per Mac",
    needs: "Windows 10 o 11, 64 bit. macOS 14 o successivo.",
    firstTime: "La prima volta entrambi chiedono se ti fidi: che cosa fare.",
  },
  themes: {
    label: "Tema di questa pagina",
    text: "Nove temi sono inclusi. Scegline uno: lo indossa anche questa pagina.",
    guide: <a href={doc("docs/THEMES.md")}>Creane uno tuo</a>,
  },
  mini: {
    label: "Una piccola copia della libreria di Kanso, con giochi inventati",
    search: "Cerca nella libreria...",
    scan: "Scansiona",
    tabs: ["Home", "Store", "News", "Statistiche", "Emulatori"],
    library: "Libreria",
    all: "Tutti i giochi",
    platform: "Piattaforma",
    playTime: "Ore di gioco",
    never: "mai giocato",
    play: "Gioca",
    caption: "Una piccola copia della libreria di Kanso, con giochi inventati.",
    captionFilter: "Scegli uno store nel pannello laterale.",
  },

  stores: {
    title: "I tuoi giochi, prima di accedere a qualunque cosa",
    text: (
      <>
        <p>
          Kanso trova quello che è installato da ogni store che usi. Di Steam, Epic Games, GOG e, su Windows, Ubisoft Connect
          elenca anche i giochi che possiedi e non hai installato, dai file che quelle app tengono sul tuo computer.
        </p>
        <p>
          Da quelli di Steam arrivano le ore di gioco, gli obiettivi e ciò che ricevi dalla tua famiglia di Steam, senza
          accesso e senza chiave API.
        </p>
      </>
    ),
    both: "Su Windows e Mac",
    windows: "Su Windows",
    loose: "E quello che non viene da uno store",
    looseItems: ["i giochi .exe sfusi, o le app su Mac", "più di venti emulatori, con i loro giochi"],
  },

  deals: {
    title: "Le offerte, dentro il launcher",
    text: (
      <>
        <p>
          Migliaia di sconti di Steam, Epic Games, GOG e Microsoft Store in una pagina sola, con i giochi che Epic regala.
        </p>
        <p>
          La ricerca interroga direttamente Steam e GOG, <em>Per te</em> è calcolata sul tuo computer da quello che giochi, e
          un&rsquo;offerta si apre nell&rsquo;app del suo store, se ce l&rsquo;hai. Metti «mi piace» a un&rsquo;offerta e
          Kanso ti avvisa quando sta per finire.
        </p>
      </>
    ),
    alt: "La pagina Store di Kanso: quante offerte ci sono, i giochi gratis, lo sconto più alto e che cosa sta per finire, le schede di ogni store e le offerte con prezzo vecchio e nuovo",
  },

  dlss: {
    title: "Un DLSS più recente, gioco per gioco",
    text: (
      <>
        <p>
          Kanso vede quale versione di DLSS contiene ogni gioco e, quando glielo chiedi, ne mette una più recente: da un
          altro tuo gioco, da un file o, se lo accendi, da NVIDIA.
        </p>
        <p>
          Entra solo se Windows conferma che l&rsquo;ha firmata NVIDIA, e l&rsquo;originale è sempre conservato: lo
          ripristini con un pulsante.
        </p>
        <p className="quiet">
          Solo su Windows. È una novità: <a href={doc("docs/DLSS.md#not-yet-tried-on-windows")}>che cosa resta da provare</a>.
        </p>
      </>
    ),
    alt: "La pagina DLSS delle impostazioni di Kanso: i giochi che contengono DLSS con le versioni che hanno, un pulsante per aggiornare quelli indietro e uno per ripristinare l'originale",
  },

  bigPicture: {
    title: "Una Big Picture per la TV, inclusa",
    text: (
      <p>
        La libreria, le offerte e le statistiche dal divano, con il controller e nel tema che usi. Si fa da parte per il
        gioco e torna quando il gioco si chiude.
      </p>
    ),
    pick: "Pagine della Big Picture",
    views: {
      home: { name: "Home", text: "Il gioco scelto riempie lo schermo, e si vede una fila di giochi alla volta." },
      library: { name: "Libreria", text: "Le copertine a tutto schermo, e ogni filtro a portata di tasto." },
      store: { name: "Store", text: "Gli sconti dei quattro store, con prezzo vecchio, prezzo nuovo e scadenza." },
      tonight: { name: "Stasera", text: "Quando non sai decidere, tre carte coperte. Ne giri una e ci giochi." },
      now: { name: "In gioco ora", text: "Torni a Kanso durante una partita, e ti chiede: torni al gioco o lo chiudi?" },
      stats: { name: "Statistiche", text: "Ore, obiettivi e giochi più giocati, fatti per essere letti dal divano." },
      search: { name: "Ricerca", text: "Una tastiera sullo schermo, e i simboli del controller che hai in mano." },
    },
    guide: <a href={doc("docs/BIG-PICTURE.md")}>Tutti i comandi, e come convive con Steam (in inglese)</a>,
  },

  plugins: {
    title: "Plugin di cui non devi fidarti alla cieca",
    text: (
      <>
        <p>
          Ognuno gira in una sandbox e in un processo tutto suo: nessun accesso ai tuoi file o alle impostazioni, e solo i
          siti scritti sotto il suo nome. Un tema non contiene proprio codice.
        </p>
        <p>Undici arrivano con Kanso. Quelli che contattano un sito diverso da Steam sono spenti finché non li accendi.</p>
      </>
    ),
    items: [
      "Quanto dura un gioco",
      "Recensioni di Steam",
      "Notizie di Steam",
      "ProtonDB e Steam Deck",
      "PCGamingWiki",
      "Nexus Mods",
      "Prezzi di GG.deals",
      "Storico dei prezzi",
      "Cosa giocare stasera",
      "Il gioco di oggi",
      "Libreria di itch.io",
    ],
    guide: <a href={doc("docs/PLUGINS.md")}>Scrivine uno tuo</a>,
    alt: "La pagina Plugin delle impostazioni di Kanso: ogni plugin ha un interruttore e, sotto la descrizione, i siti che contatta",
  },

  more: {
    title: "Che cos'altro fa",
    statsAlt: "Statistiche: i giorni giocati nell'anno, le serie consecutive, il confronto con l'anno prima, i giochi più giocati e le ore per piattaforma",
    gameAlt: "La scheda di un gioco: Gioca con il suo profilo di avvio, ore, ultima sessione, obiettivi, stato, descrizione e appunti personali",
    items: [
      ["Statistiche", "L'anno giorno per giorno, le serie, le ore per store e per genere. I giochi che nessuno cronometra li cronometra Kanso."],
      ["Prossimi giochi", "Che cosa riprendere e una coda di che cosa giocare dopo, in una Home che segue la stagione."],
      ["Collezioni Intelligenti", "Si riempiono da sole con le tue regole: store, generi, stati, tag, ore."],
      ["Profili di avvio", "Fino a otto per gioco: un altro eseguibile, i suoi argomenti e le sue variabili."],
      ["News", "Su giochi per PC e hardware, dai feed pubblici dei siti."],
      ["Palette rapida", "Ctrl+K, o ⌘K su Mac, per trovare un gioco e avviarlo da qualunque punto."],
      ["Un backup che cambia sistema", "Ore, stati e appunti passano da un PC a un Mac e viceversa, in un solo file senza chiavi dentro."],
      ["Accessibilità", "Dimensione del testo, alto contrasto, meno movimento e font ad alta leggibilità, sopra qualunque tema."],
      ["Quattro lingue", "Italiano, inglese, spagnolo e russo."],
      ["Leggero", "Un installer di circa 8 MB su Windows, e migliaia di giochi che scorrono come venti."],
    ],
  },

  privacy: {
    title: "Nessuno in mezzo",
    items: [
      [
        "Nessun server, nessuna telemetria",
        <>
          Le richieste vanno dal tuo computer direttamente agli store e ai servizi che Kanso legge, e a niente di nostro.{" "}
          <a href={doc("PRIVACY.md")}>Sono elencate tutte</a> (in inglese).
        </>,
      ],
      [
        "La password resta tua",
        <>
          Accedere a uno store è facoltativo e avviene sulla pagina dello store. Kanso non legge, non salva e non invia la
          password. <a href={doc("docs/ACCOUNTS.md")}>Che cosa conserva, e dove</a>.
        </>,
      ],
      [
        "Niente da pagare",
        <>
          Kanso è software libero, e non c&rsquo;è una versione a pagamento. <a href={REPO}>Il codice è lì</a> per controllare
          tutto questo.
        </>,
      ],
    ],
  },

  download: {
    title: "Scarica Kanso",
    windows: {
      name: "Windows",
      needs: "Windows 10 o 11, 64 bit",
      button: "Scarica l'installer",
      steps: [
        "Apri il file che hai scaricato.",
        <>
          Windows SmartScreen dice di non riconoscere l&rsquo;app: scegli <b>Ulteriori informazioni</b>, poi{" "}
          <b>Esegui comunque</b>.
        </>,
      ],
      why: "Lo dice perché l'installer non ha ancora un certificato di editore.",
    },
    mac: {
      name: "Mac",
      needs: "macOS 14 o successivo, Apple Silicon e Intel",
      button: "Scarica l'immagine disco",
      steps: [
        <>
          Apri il file e trascina Kanso in <b>Applicazioni</b>.
        </>,
        "Apri Kanso. macOS lo ferma: chiudi il messaggio, senza spostare Kanso nel Cestino.",
        <>
          In <b>Impostazioni di Sistema &gt; Privacy e sicurezza</b>, sotto <b>Sicurezza</b>, scegli <b>Apri comunque</b> e
          conferma.
        </>,
      ],
      why: "Dice che non ha potuto controllare Kanso, non che ha trovato qualcosa: Apple controlla le app di chi paga il suo programma per sviluppatori.",
    },
    check: (
      <>
        Fallo solo se ti fidi di quello che è costruito qui. Ogni release elenca le somme SHA-256 dei suoi file, per
        controllare che il tuo sia quello giusto: <a href={RELEASES}>tutte le release</a>.
      </>
    ),
    young: (
      <>
        Kanso è giovane: è stato costruito da pochissime persone e provato su pochissimi PC, e su ancora meno Mac. La versione
        per Mac deve ancora essere vista con le vere app degli store. Se qualcosa non funziona sul tuo,{" "}
        <a href={`${REPO}/issues`}>apri una segnalazione</a>: è la cosa più utile che puoi fare per il progetto.
      </>
    ),
  },

  footer: {
    links: [
      ["Codice sorgente", REPO],
      ["Novità (in inglese)", doc("CHANGELOG.md")],
      ["Discussioni", `${REPO}/discussions`],
      ["Segnala un problema", `${REPO}/issues`],
      ["Privacy (in inglese)", doc("PRIVACY.md")],
      ["Sicurezza (in inglese)", doc("SECURITY.md")],
      ["Politica di firma del codice", doc("README.it.md#politica-di-firma-del-codice")],
      ["Licenza: GPL-3.0-or-later", doc("LICENSE")],
    ],
    page: "Questa pagina non ha cookie né statistiche. La serve GitHub, e il tuo browser chiede a GitHub qual è l'ultima release.",
    marks:
      "Kanso non è affiliato a Valve, Epic Games, GOG, Ubisoft, Electronic Arts, Blizzard, Microsoft, Amazon, Rockstar Games, Riot Games, Cognosphere, NVIDIA, Apple, itch.io né ad alcuna altra società di cui legge lo store o il servizio. Nomi e marchi appartengono ai rispettivi proprietari. Le schermate mostrano una libreria inventata, e sono in inglese; l'interfaccia è anche in italiano, spagnolo e russo.",
  },
};
