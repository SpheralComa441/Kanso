<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="">
</p>

<h1 align="center">Kanso</h1>

<h3 align="center">Il launcher che ti trova anche le offerte e ti aggiorna i DLSS.</h3>

<p align="center">
  Tutti i tuoi giochi PC da 11 store in un'unica libreria, e quelli per Mac da 6.<br>
  Nessun account Kanso, nessuna telemetria e plugin isolati in una sandbox.
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><img src="https://img.shields.io/github/v/release/SpheralComa441/Kanso?label=download&cacheSeconds=300" alt="Ultima versione"></a>
  <a href="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml"><img src="https://github.com/SpheralComa441/Kanso/actions/workflows/build-windows.yml/badge.svg" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="Licenza: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="https://github.com/SpheralComa441/Kanso/releases/latest"><b>Scarica per Windows e Mac</b></a> ·
  <a href="#che-cosa-fa">Che cosa fa</a> ·
  <a href="#big-picture">Big Picture</a> ·
  <a href="#temi-e-plugin">Temi e plugin</a> ·
  <a href="README.md">English</a>
</p>

## Che cosa ha di diverso

<table>
<tr>
<td width="50%" valign="top">

**Le offerte, dentro il launcher**

![La pagina Store di Kanso: quante offerte ci sono, i giochi gratis, lo sconto più alto e che cosa sta per finire, le schede di ogni store e quella per te, e le offerte con prezzo vecchio e nuovo](docs/screenshots/store.webp)

Tutti gli sconti del momento di Steam, Epic Games, GOG e Microsoft Store in una pagina sola, con i giochi gratis, una ricerca, i filtri per prezzo e una scheda *Per te* scelta da quello che giochi.

</td>
<td width="50%" valign="top">

**Il DLSS più recente, gioco per gioco**

![La pagina DLSS delle impostazioni di Kanso: i giochi che contengono DLSS con le versioni che hanno, un pulsante per aggiornare quelli indietro e uno per ripristinare l'originale di quelli già aggiornati](docs/screenshots/dlss.webp)

Kanso vede quale versione di DLSS contiene ogni gioco e, quando glielo chiedi, ne mette una più recente: da un altro tuo gioco, da un file o, se lo accendi, da NVIDIA. Solo librerie firmate da NVIDIA, e l'originale è sempre conservato. Solo su Windows.

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Plugin di cui non devi fidarti alla cieca**

![La pagina Plugin delle impostazioni di Kanso: ogni plugin ha un interruttore e, sotto la descrizione, i siti che contatta](docs/screenshots/plugins.webp)

Girano in una sandbox: nessun accesso ai tuoi file o alle impostazioni, e solo i siti scritti sotto il loro nome. Un tema non contiene proprio codice.

</td>
<td width="50%" valign="top">

**Una Big Picture per la TV, inclusa**

![La Libreria in Big Picture con il tema Aurora: sei copertine per riga, a tutto schermo e dietro le barre trasparenti con le pagine, il numero di giochi, i filtri e i tasti, e un gioco selezionato](docs/screenshots/big-picture-library.webp)

La libreria, le offerte e le statistiche dal divano, con il controller e nel tema che usi.

</td>
</tr>
</table>

**Nessuno in mezzo.** Non c'è un account Kanso da creare, né un nostro server, né telemetria:
[ogni richiesta che fa è elencata](PRIVACY.md), e il codice è qui per controllarlo.

## Che cosa fa

![La Home di Kanso con le schede delle pagine in alto e il pannello laterale con le collezioni, gli stati e gli store: i giochi da riprendere e i prossimi](docs/screenshots/home.webp)

- **Una sola libreria.** Kanso trova sul PC i giochi di Steam, Epic Games, GOG, Ubisoft
  Connect, EA app, Battle.net, app Xbox, Amazon Games, Rockstar Games Launcher, Riot Client
  e HoYoPlay (con ogni scanner attivabile o disattivabile nelle impostazioni), più le cartelle
  e i singoli eseguibili (`.exe`) di giochi sfusi che gli indichi. Elenca anche quelli che
  possiedi ma non hai installato, e quando vuoi installarne uno lo passa al client del suo store.
  Su Mac fa lo stesso con gli store che lì hanno un client: vedi [Su Mac](#su-mac).
- **Nessuna registrazione.** Quasi tutto quello che Kanso sa lo legge dai file che i client degli
  store tengono già sul PC. Accedere a uno store è facoltativo e avviene sulla pagina dello store
  stesso.
- **Da ridisegnare.** Un tema è un solo file `.json` che cambia colori, font, forme e
  animazioni, e ridisegna il pannello laterale, le schede di navigazione (posizione, stile,
  colori e animazioni) e le pagine Home, Store, News e Statistiche. Non contiene codice:
  importare il tema di uno sconosciuto è sicuro.
- **Da estendere.** I plugin aggiungono sezioni alla scheda di un gioco, etichette alle
  copertine, comandi, parti della Home e intere librerie di giochi di altri servizi.
- **Leggero.** Una finestra nativa, un installer piccolo, e una libreria di migliaia di giochi
  che scorre come una di venti.

| | |
|---|---|
| ![La libreria come griglia di copertine, ognuna con il suo store, con Collezioni dinamiche, aggiunta rapida .exe, ordinamento ed esportazione; la copertina sotto il puntatore mostra il genere, le ore di gioco e quanto dura](docs/screenshots/library.webp) | ![La scheda di un gioco: Gioca con il suo profilo di avvio, ore, ultima sessione, obiettivi, stato, descrizione, appunti personali in Markdown e le versioni di DLSS, con un aggiornamento disponibile](docs/screenshots/game.webp) |
| ![Statistiche: heatmap annuale di 365 giorni, serie consecutive, confronto anno su anno, filtri, giochi più giocati e ore per piattaforma](docs/screenshots/statistics.webp) | ![La stessa libreria con quattro dei temi inclusi](docs/screenshots/themes.webp) |

![Passaggio tra Home, Store, News, Statistiche ed Emulatori dalla barra di navigazione in alto, con tinta al passaggio del mouse, riquadro ad onda soft e transizioni fade](docs/screenshots/navigation-demo.gif)

Le schermate sono in inglese; l'interfaccia è anche in italiano, spagnolo e russo.

## Big Picture

![La Home della Big Picture: il gioco scelto riempie lo schermo con la sua immagine larga e il suo logo, sotto ci sono le ore e gli obiettivi, e in basso una fila con gli ultimi giochi avviati](docs/screenshots/big-picture.webp)

Una vista a schermo intero per controller e TV, nel tema in uso, qualunque sia. Si apre con
`F11` (`⇧⌘F` su Mac), con il pulsante nella barra in alto o tenendo premuto **☰** sul
controller, e Kanso può anche avviarsi direttamente così.

- **Il gioco scelto riempie lo schermo** con la sua immagine larga e il suo logo, e si vede una
  fila di giochi alla volta: ultimi avviati, prossimi, preferiti, più giocati, sconti per te. La
  scheda di un gioco ha i profili di avvio, la descrizione, i suoi numeri, gli obiettivi e quello
  che sanno i plugin: quanto dura, recensioni, compatibilità.
- **Cosa gioco stasera?** Tre carte coperte: ne giri una e ci giochi, o ne chiedi altre. Ci sono
  anche Statistiche e Notizie, fatte per essere lette dal divano.
- **Tutto è a portata di tasto**: i filtri della Libreria e dello Store da qualunque punto di una
  lista lunga, la lettera dopo, lo store dopo, una ricerca con la tastiera sullo schermo. La riga
  in basso mostra i simboli del controller che hai in mano: Xbox, PlayStation o Nintendo.
- **Si fa da parte per il gioco** e torna davanti quando si chiude. Se ci vai prima, ti chiede:
  torni al gioco o lo chiudi? Con un controller Xbox, il suo tasto può portarti avanti e indietro
  (sperimentale, spento finché non lo accendi; solo su Windows).
- **Il PC, dal divano**: volume, rete, batteria, sospensione, riavvio e spegnimento. Ha suoni e
  salvaschermo, che si possono spegnere.

| | |
|---|---|
| ![La scheda di un gioco in Big Picture con il tema Kanso Menta, con la descrizione e i generi, Gioca, preferito, stato, Prossimi giochi, e una riga con tempo di gioco, ultima sessione, obiettivi, durata della storia e gradimento su Steam](docs/screenshots/big-picture-game.webp) | ![Lo Store in Big Picture con il tema Kanso Viola: gli sconti con prezzo vecchio, prezzo nuovo e scadenza, a tutto schermo, e un'offerta selezionata](docs/screenshots/big-picture-store.webp) |
| ![Cosa gioco stasera, in Big Picture con il tema Kanso OLED: tre carte, due coperte e quella in mezzo girata, con l'immagine del suo gioco dietro](docs/screenshots/big-picture-tonight.webp) | ![In gioco ora, in Big Picture: l'immagine del gioco aperto riempie lo schermo, con il suo logo e, sotto, Torna al gioco e Chiudi gioco](docs/screenshots/big-picture-now.webp) |
| ![Le Statistiche in Big Picture con il tema Aurora: ore giocate, ultimi 30 giorni, giochi giocati, obiettivi, le ore delle ultime dodici settimane e le copertine dei più giocati](docs/screenshots/big-picture-stats.webp) | ![La ricerca in Big Picture con il tema Kanso Ambra, con le parole scritte finora, quanti giochi le hanno e la tastiera sullo schermo](docs/screenshots/big-picture-search.webp) |

Tutti i comandi, come avviarla insieme a Windows e come convive con Steam:
[docs/BIG-PICTURE.md](docs/BIG-PICTURE.md) (in inglese).

## Funzioni

- **Navigazione**: barra superiore per **Home**, **Store**, **News**, **Statistiche** ed
  **Emulatori**, con schede opache in tinta col tema che si illuminano al passaggio del mouse,
  riquadro ad onda soft sulla scheda selezionata e transizioni fade — ogni dettaglio
  personalizzabile nei file di tema.
- **Libreria**: griglia di copertine o elenco compatto, ordinamento flessibile (titolo,
  attività recente, ore giocate, avvii, obiettivi), ricerca immediata e filtri che si
  combinano: preferiti (inclusi i giochi emulati preferiti), giocati di recente, non
  installati, piattaforma, stato, generi e tag di Steam — salvabili come **Collezioni
  dinamiche** booleane (`E`, `O`, `NON`) in JSON (`.kanso-collections.json`). Generi e tag
  si aprono anche come pareti di copertine, contate su tutte le piattaforme o su quella che
  scegli. *Solo installati* lascia fuori tutto il resto in un colpo, e i giochi della
  condivisione familiare di Steam sono contrassegnati, installati o no. Ogni scheda gioco
  supporta appunti personali in Markdown, copia rapida della scheda in Markdown, fino a 8
  profili di avvio personalizzati, aggiunta rapida di singoli file `.exe` oltre alle cartelle
  personalizzate ed esportazione del catalogo.
- **Palette rapida e supporto controller**: premi `Ctrl+K` (`⌘K` su Mac) ovunque per cercare e
  avviare giochi o profili di avvio, aggiungere un gioco locale (`.exe`), aprire collezioni,
  cambiare pagina o tema ed eseguire azioni rapide e comandi dei plugin, oppure muoviti nello
  spazio con un controller / gamepad collegato.
- **[Big Picture](#big-picture)**: Home, Libreria, ricerca, Store, Notizie e Statistiche sulla
  TV, con il controller. Vedi [docs/BIG-PICTURE.md](docs/BIG-PICTURE.md) (in inglese).
- **Backup locale portabile**: esporta e importa impostazioni, collezioni, preferiti, stati,
  appunti, sessioni di gioco e temi utente in un singolo file `.kanso-backup.json` privo di
  chiavi segrete, con supporto agli snapshot automatici in background.
- **Copertine e dettagli** da [SteamGridDB](https://www.steamgriddb.com) (con la tua chiave
  gratuita) e dallo store di Steam, nella tua lingua. I giochi di Steam hanno la copertina
  anche senza chiave.
- **Ore di gioco, stato e statistiche**: i contatori di Steam sono letti dai suoi file
  locali; i giochi degli altri store li cronometra Kanso mentre sono in esecuzione. Segna un
  gioco come da giocare, in corso, finito o abbandonato e analizza i tuoi dati nella pagina
  **Statistiche** con heatmap annuale di attività, serie consecutive (*streak*), confronto
  anno su anno e filtri dedicati. Gli obiettivi di Steam sono letti dalla cache locale del
  client.
- **Home**: i giochi da riprendere, una coda dei prossimi, i più giocati, suggerimenti per
  genere e le offerte migliori, su uno sfondo in pixel art che segue la stagione, le festività
  e, se lo accendi, il meteo.
- **Store**: tutti gli sconti del momento di Steam, Epic Games, GOG e Microsoft Store, caricati
  mentre scorri, più i giochi gratis e una scelta di offerte di altri negozi, con una ricerca,
  filtri per sconto e prezzo e proposte vicine a quello che giochi. Un «mi piace» tiene da parte
  un'offerta e ti avvisa quando sta per finire.
- **News** su giochi per PC e hardware, dai feed pubblici dei siti.
- **Emulatori**: ne riconosce una ventina (RetroArch, Dolphin, PCSX2, DuckStation, RPCS3,
  PPSSPP e altri), ciascuno con i giochi delle cartelle elencate nelle sue impostazioni. Kanso
  avvia l'emulatore con il gioco e non scarica nulla. Vedi [docs/EMULATORS.md](docs/EMULATORS.md).
- **DLSS** (su Windows): la scheda di un gioco mostra le versioni di DLSS che contiene. Su
  richiesta Kanso le aggiorna, conservando gli originali e accettando solo librerie firmate da
  NVIDIA. Vedi [docs/DLSS.md](docs/DLSS.md).
- **Aggiornamenti in app**: controlla automaticamente le release su GitHub all'avvio (o su
  richiesta in *Impostazioni → Generale*) e propone le nuove versioni in una finestra
  coordinata con il tema attivo, con download diretto e verifica SHA-256.
- **Accessibilità**: dimensione del testo, alto contrasto, meno movimento, font ad alta
  leggibilità e fuoco da tastiera più evidente, sopra qualunque tema.
- **Quattro lingue**: italiano, inglese, spagnolo e russo — inclusa la traduzione automatica
  e la rimozione dei doppioni per generi e categorie personalizzate al cambio lingua.

## Scaricare

### Su Windows

L'installer è nella [pagina delle Release](https://github.com/SpheralComa441/Kanso/releases/latest)
(`Kanso_…_x64-setup.exe`). Windows 10 o 11, 64 bit.

Kanso disegna la sua interfaccia con WebView2 di Microsoft, che Windows 11 e un Windows 10
aggiornato hanno già. Dove manca lo scarica l'installer, quindi quella prima installazione
richiede una connessione.

L'installer **non è ancora firmato con un certificato di editore**, quindi Windows SmartScreen
dice di non riconoscere l'app: scegli *Ulteriori informazioni*, poi *Esegui comunque*. Ogni
release elenca le somme SHA-256 dei suoi file, per controllare che quello che hai scaricato
sia quello costruito qui. La firma è in arrivo: vedi la
[politica di firma del codice](#politica-di-firma-del-codice).

### Su Mac

Scarica `Kanso_…_universal.dmg` dalla
[pagina delle Release](https://github.com/SpheralComa441/Kanso/releases), dalla più recente che lo
contiene: un solo file per Apple Silicon e Intel, da macOS 14 in poi. Aprilo e trascina Kanso nella cartella *Applicazioni*;
da lì può anche aggiornarsi da solo.

**La prima volta macOS non lo apre.** Dice che non ha potuto controllare se Kanso contiene
malware, non che ne ha trovato. Apple controlla (*autentica*) le app di chi paga il suo programma
per sviluppatori, 99 dollari americani l'anno, e Kanso per ora non ne fa parte. Se ti fidi di
quello che è costruito qui:

1. Apri Kanso e chiudi il messaggio con cui macOS lo ferma, senza spostarlo nel Cestino.
2. Apri *Impostazioni di Sistema > Privacy e sicurezza*, scorri fino a *Sicurezza* e scegli
   *Apri comunque* accanto al nome di Kanso. Il pulsante resta lì per circa un'ora dopo il punto 1.
3. macOS ti chiede conferma, e la tua password. Da quel momento Kanso si apre come ogni altra app.

Apple [sconsiglia di farlo](https://support.apple.com/it-it/guide/mac-help/mh40617/mac) con un'app
di cui non hai motivo di fidarti, e ha ragione. Prima puoi controllare che il file sia quello
costruito qui: `shasum -a 256` seguito dal suo nome, nel Terminale, dà la somma che la release
elenca in `SHA256SUMS.txt`.

Quello che questa pagina dice del PC vale anche per il Mac, tranne questo:

| | Su Mac |
|---|---|
| **Store** | Steam, Epic Games, GOG, EA app, Battle.net e Riot Client. Ubisoft Connect, l'app Xbox con il Game Pass, Amazon Games, Rockstar Games Launcher e HoYoPlay non hanno un client per Mac, quindi lì Kanso non li propone |
| **Non ancora installati** | Dei giochi che possiedi su Epic Games, GOG, EA e Battle.net, quelli fatti per Mac, e i pochi di cui non si sa. Quello che Kanso legge di Steam non dice quali sono, quindi i suoi ci sono tutti, anche quelli fatti solo per Windows |
| **Giochi sfusi** | Le app (`.app`), o le cartelle in cui sono, al posto dei file `.exe` |
| **Emulatori** | Quelli fatti anche per Mac |
| **Non ci sono** | Il DLSS, i cui file sono di giochi per Windows, e il ritorno a Kanso con il tasto Xbox |

La versione per Mac è nuova. I suoi test automatici passano su un Mac, ma nessuno l'ha ancora
vista con i veri client degli store, un controller o una TV:
[raccontaci](https://github.com/SpheralComa441/Kanso/issues) come va sul tuo.

### Aggiornamenti

Una volta installato, Kanso controlla automaticamente le nuove versioni su GitHub all'avvio
(disattivabile in *Impostazioni → Generale*) e propone di scaricare, verificare tramite
SHA-256 e installare gli aggiornamenti direttamente in app, con una finestra in linea con il
tema attivo.

![La finestra di aggiornamento in app coordinata con il tema attivo, con le novità di Kanso 0.7.0 e verifica SHA-256](docs/screenshots/updater.webp)

## Temi e plugin

- **Temi**: nove sono inclusi (tra cui il nero assoluto **Kanso OLED**), e *Impostazioni → Aspetto*
  ha un editor visuale con anteprima dal vivo per colori, font, schede di navigazione, effetti di
  luce (luce ambientale, bagliore sulle superfici e riflesso sulle copertine), forme delle card e
  opzioni di layout per Libreria, Statistiche e heatmap annuale, con esportazione diretta in
  `.json`. Per l'organizzazione avanzata — ordine delle sezioni, icone, font incorporati e pieno
  controllo tramite file — si scrive o si importa un file `.kanso-theme.json`:
  [docs/THEMES.md](docs/THEMES.md), con esempi in [docs/themes/](docs/themes/).
- **Plugin**: undici ufficiali sono inclusi (quanto dura un gioco, recensioni e notizie di
  Steam, PCGamingWiki, compatibilità ProtonDB e Steam Deck, Nexus Mods, prezzi di GG.deals,
  storico dei prezzi, cosa giocare stasera, il gioco di oggi, la libreria di un account itch.io), eseguibili anche
  in blocco tramite una coda in background configurabile. Quelli che contattano un sito diverso
  da Steam sono spenti finché non li accendi. Per scriverne uno:
  [docs/PLUGINS.md](docs/PLUGINS.md).

![La stessa Home con otto temi: cinque inclusi e tre da file di tema, con le schede delle pagine in alto, in basso, a sinistra e nel pannello laterale](docs/screenshots/themes-demo.gif)

Temi e plugin parlano con Kanso solo attraverso i formati descritti in quelle guide. Sono
lavoro tuo: pubblicali dove vuoi, con la licenza che scegli.

**Fatti da altri.** Qui nessuno li approva né li ospita: ognuno sta nel repository del suo
autore, elencato su GitHub sotto i topic
[`kanso-theme`](https://github.com/topics/kanso-theme) e
[`kanso-plugin`](https://github.com/topics/kanso-plugin). Aggiungi il topic al tuo e compare
nell'elenco. Domande, idee e «guardate che cosa ho fatto» vanno nelle [Discussions](https://github.com/SpheralComa441/Kanso/discussions).

## Riservatezza e sicurezza

- **Nessun server, nessuna telemetria.** Le richieste partono dal tuo PC e vanno direttamente
  agli store e ai servizi che Kanso legge, e a niente di nostro. Ogni richiesta, a chi va,
  quando e che cosa porta con sé: [PRIVACY.md](PRIVACY.md) (in inglese).
- **La tua password non passa mai da Kanso.** Accedere a uno store è facoltativo e avviene sempre
  sulla pagina dello store (nel tuo browser, o in una finestra separata che mostra la pagina
  dello store): Kanso non legge, non salva e non invia la password né i codici a due fattori. Sul
  PC resta solo la sessione rilasciata dallo store, cifrata per il tuo utente Windows (su Mac,
  con una chiave custodita nel tuo portachiavi) oppure come cookie dello store in un profilo
  usato solo da quella finestra; è usata con quello store e con nient'altro, ed *Esci* la
  cancella. Che cosa viene conservato e dove, store per store, con i file da leggere per
  verificare ogni affermazione: [docs/ACCOUNTS.md](docs/ACCOUNTS.md).
- **Un tema non può contenere codice**, e **un plugin non può raggiungere i tuoi file, le tue
  impostazioni o l'interfaccia**: restituisce dati, e li disegna Kanso.

Il quadro completo, e come segnalare un problema in privato: [SECURITY.md](SECURITY.md).

## Stato

Kanso è giovane ed è in sviluppo attivo (0.7.x); è stato costruito da pochissime persone e
provato su pochissimi PC, e su ancora meno Mac. Oltre 500 test automatici coprono i lettori degli
store, il database SQLite locale e i backup portabili in JSON, le collezioni dinamiche, l'updater
in-app, il validatore dei temi e ogni plugin ufficiale, e gli installer per Windows e l'app per
Mac vengono compilati e testati automaticamente ad ogni release — ma molto di ciò che parla con
un vero client o con un vero servizio web è stato provato soprattutto su dati registrati o
costruiti. Quello che nessuno ha ancora visto funzionare è elencato, riga per riga, in
[docs/MANUAL-TESTS.md](docs/MANUAL-TESTS.md). Se qualcosa non funziona sul tuo PC o Mac, [apri
una segnalazione](https://github.com/SpheralComa441/Kanso/issues): è la cosa più utile che puoi
fare per il progetto.

## Compilare dai sorgenti

Servono Node.js 22 e una toolchain Rust stabile, su Windows 10 o 11, oppure su un Mac con
macOS 14 o successivo e gli strumenti a riga di comando di Apple (`xcode-select --install`).

```bash
npm install
```

```bash
npx tauri build
```

`npm run dev` apre un'anteprima nel browser con una libreria di esempio, su qualunque sistema.
Com'è fatto il codice, i controlli da eseguire e come si fa una release:
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) (in inglese). Per contribuire:
[CONTRIBUTING.md](CONTRIBUTING.md).

## Politica di firma del codice

Gli installer non sono ancora firmati. Kanso sta chiedendo la firma gratuita che la SignPath
Foundation offre ai progetti open source; questa è la politica che le release firmate
seguiranno.

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/).

- **Che cosa viene firmato**: solo il programma e gli installer costruiti dai sorgenti di
  questo repository dal [workflow Release](.github/workflows/release.yml), sulle macchine di
  GitHub. Niente di costruito sul PC di qualcuno viene firmato.
- **L'app per Mac** è fuori da questa politica: ha una firma *ad hoc*, che dimostra che l'app è
  integra e non chi l'ha fatta (vedi [Su Mac](#su-mac)).
- **Chi può modificare il codice e chi lo rivede** (*Committers and reviewers*):
  [SpheralComa441](https://github.com/SpheralComa441)
- **Chi approva una firma** (*Approvers*): [SpheralComa441](https://github.com/SpheralComa441)
- Kanso ha un solo manutentore, che ricopre ogni ruolo. Le modifiche di chiunque altro
  arrivano come pull request e sono lette dal manutentore prima di essere unite, e ogni
  release è approvata a mano.
- **Privacy**: [PRIVACY.md](PRIVACY.md). Kanso non ha un server suo a cui mandare qualcosa;
  che cosa chiede agli altri servizi, e quando, è elencato lì.

## Licenza

Kanso è software libero, rilasciato sotto la
[GNU General Public License, versione 3 o successive](LICENSE). I font inclusi sono sotto la
SIL Open Font License ([public/font-licenses.txt](public/font-licenses.txt)).

Kanso non è affiliato a Valve, Epic Games, GOG, Ubisoft, Electronic Arts, Blizzard, Microsoft,
Amazon, Rockstar Games, Riot Games, Cognosphere, NVIDIA, itch.io né ad alcuna altra società di
cui legge lo store o il servizio. Nomi e marchi appartengono ai rispettivi proprietari. Le
schermate mostrano una libreria inventata.
