<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="">
</p>

<h1 align="center">Kanso</h1>

<p align="center">
  Un launcher di giochi per Windows, pulito e leggero.<br>
  Tutti gli store in una sola libreria, ridisegnata dai temi ed estesa dai plugin, senza nessun account nostro da creare.
</p>

<p align="center"><a href="README.md">English</a></p>

![La Home di Kanso con la barra di navigazione in alto, scorciatoia Ctrl+K, Collezioni dinamiche e i nuovi store nella barra laterale](docs/screenshots/home.webp)

## Che cosa fa

- **Una sola libreria.** Kanso trova sul PC i giochi di Steam, Epic Games, GOG, Ubisoft
  Connect, EA app, Battle.net, app Xbox, Amazon Games, Rockstar Games Launcher, Riot Client
  e HoYoPlay (con ogni scanner attivabile o disattivabile nelle impostazioni), più le cartelle
  e i singoli eseguibili (`.exe`) di giochi sfusi che gli indichi. Elenca anche quelli che
  possiedi ma non hai installato, e quando vuoi installarne uno lo passa al client del suo store.
- **Nessuna registrazione.** Non esiste un account Kanso, né un server, né telemetria. Quasi
  tutto quello che Kanso sa lo legge dai file che i client degli store tengono già sul PC.
  Accedere a uno store è facoltativo e avviene sulla pagina dello store stesso.
- **Da ridisegnare.** Un tema è un solo file `.json` che cambia colori, font, forme e
  animazioni, e ridisegna il pannello laterale, le schede di navigazione (posizione, stile,
  colori e animazioni) e le pagine Home, Store, News e Statistiche. Non contiene codice:
  importare il tema di uno sconosciuto è sicuro.
- **Da estendere.** I plugin aggiungono sezioni alla scheda di un gioco, etichette alle
  copertine, comandi, parti della Home e intere librerie di giochi di altri servizi. Girano
  in una sandbox, in un processo proprio, e raggiungono solo i siti che dichiarano.
- **A suo agio sulla TV.** La [Big Picture](#big-picture) riempie lo schermo con un gioco alla
  volta e si usa dal divano, con il controller.
- **Leggero.** Una finestra nativa, un installer piccolo, e una libreria di migliaia di giochi
  che scorre come una di venti.

| | |
|---|---|
| ![La libreria come griglia di copertine con Collezioni dinamiche, aggiunta rapida .exe, ordinamento ed esportazione; la copertina sotto il puntatore mostra generi, ore, ultima sessione e valutazione ProtonDB / Steam Deck](docs/screenshots/library.webp) | ![La scheda di un gioco: selettore del profilo di avvio, copia scheda in Markdown, appunti personali in Markdown, attività e compatibilità ProtonDB & Steam Deck](docs/screenshots/game.webp) |
| ![Statistiche: heatmap annuale di 365 giorni, serie consecutive, confronto anno su anno, filtri, giochi più giocati e ore per piattaforma](docs/screenshots/statistics.webp) | ![La stessa libreria con quattro dei temi inclusi](docs/screenshots/themes.webp) |

![Passaggio tra Home, Store, News, Statistiche ed Emulatori dalla barra di navigazione in alto, con tinta al passaggio del mouse, riquadro ad onda soft e transizioni fade](docs/screenshots/navigation-demo.gif)

Le schermate sono in inglese; l'interfaccia è anche in italiano, spagnolo e russo.

## Big Picture

![La Home della Big Picture: il gioco scelto riempie lo schermo con la sua immagine larga e il suo logo, sotto ci sono le ore e gli obiettivi, e in basso una fila con gli ultimi giochi avviati](docs/screenshots/big-picture.webp)

Una vista a schermo intero per controller e TV, nel tema in uso, qualunque sia. Si apre con
`F11`, con il pulsante nella barra in alto o tenendo premuto **☰** sul controller, e Kanso può
anche avviarsi direttamente così.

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
  torni al gioco o lo chiudi?
- **Il PC, dal divano**: volume, rete, batteria, sospensione, riavvio e spegnimento. Ha suoni e
  salvaschermo, che si possono spegnere.

| | |
|---|---|
| ![La Libreria in Big Picture con il tema Aurora: sei copertine per riga, a tutto schermo e dietro le barre trasparenti con le pagine, il numero di giochi, i filtri e i tasti, e un gioco selezionato](docs/screenshots/big-picture-library.webp) | ![Lo Store in Big Picture con il tema Kanso Viola: gli sconti con prezzo vecchio, prezzo nuovo e scadenza, a tutto schermo, e un'offerta selezionata](docs/screenshots/big-picture-store.webp) |
| ![La scheda di un gioco in Big Picture con il tema Kanso Menta, con la descrizione e i generi, Gioca, preferito, stato, Prossimi giochi, e una riga con tempo di gioco, ultima sessione, obiettivi, durata della storia e gradimento su Steam](docs/screenshots/big-picture-game.webp) | ![La ricerca in Big Picture con il tema Kanso Ambra, con le parole scritte finora, quanti giochi le hanno e la tastiera sullo schermo](docs/screenshots/big-picture-search.webp) |
| ![Cosa gioco stasera, in Big Picture con il tema Kanso OLED: tre carte, due coperte e quella in mezzo girata, con l'immagine del suo gioco dietro](docs/screenshots/big-picture-tonight.webp) | ![Le Statistiche in Big Picture con il tema Aurora: ore giocate, ultimi 30 giorni, giochi giocati, obiettivi, le ore delle ultime dodici settimane e le copertine dei più giocati](docs/screenshots/big-picture-stats.webp) |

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
- **Palette rapida e supporto controller**: premi `Ctrl+K` ovunque per cercare e avviare
  giochi o profili di avvio, aggiungere un gioco locale (`.exe`), aprire collezioni, cambiare
  pagina o tema ed eseguire azioni rapide e comandi dei plugin, oppure muoviti nello spazio con
  un controller / gamepad collegato.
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
- **DLSS**: la scheda di un gioco mostra le versioni di DLSS che contiene. Su richiesta Kanso
  le aggiorna, conservando gli originali e accettando solo librerie firmate da NVIDIA.
  Vedi [docs/DLSS.md](docs/DLSS.md).
- **Aggiornamenti in app**: controlla automaticamente le release su GitHub all'avvio (o su
  richiesta in *Impostazioni → Generale*) e propone le nuove versioni in una finestra
  coordinata con il tema attivo, con download diretto e verifica SHA-256.
- **Accessibilità**: dimensione del testo, alto contrasto, meno movimento, font ad alta
  leggibilità e fuoco da tastiera più evidente, sopra qualunque tema.
- **Quattro lingue**: italiano, inglese, spagnolo e russo — inclusa la traduzione automatica
  e la rimozione dei doppioni per generi e categorie personalizzate al cambio lingua.

## Scaricare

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

Una volta installato, Kanso controlla automaticamente le nuove versioni su GitHub all'avvio
(disattivabile in *Impostazioni → Generale*) e propone di scaricare, verificare tramite
SHA-256 e installare gli aggiornamenti direttamente in app, con una finestra in linea con il
tema attivo.

![La finestra di aggiornamento in app coordinata con il tema attivo, con le novità di Kanso 0.6.0 e verifica SHA-256](docs/screenshots/updater.webp)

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
- **La tua password non passa mai da Kanso.** Accedere a uno store è facoltativo e avviene
  sempre sulla pagina dello store (nel tuo browser, o in una finestra separata che mostra la
  pagina dello store): Kanso non legge, non salva e non invia la password né i codici a due
  fattori. Sul PC resta solo la sessione rilasciata dallo store, cifrata per il tuo utente
  Windows oppure come cookie dello store in un profilo usato solo da quella finestra; è usata
  con quello store e con nient'altro, ed *Esci* la cancella. Che cosa viene conservato e dove,
  store per store, con i file da leggere per verificare ogni affermazione:
  [docs/ACCOUNTS.md](docs/ACCOUNTS.md).
- **Un tema non può contenere codice**, e **un plugin non può raggiungere i tuoi file, le tue
  impostazioni o l'interfaccia**: restituisce dati, e li disegna Kanso.

Il quadro completo, e come segnalare un problema in privato: [SECURITY.md](SECURITY.md).

## Stato

Kanso è giovane ed è in sviluppo attivo (0.6.x); è stato costruito da pochissime persone e
provato su pochissimi PC. Oltre 500 test automatici coprono i lettori degli store, il database
SQLite locale e i backup portabili in JSON, le collezioni dinamiche, l'updater in-app, il
validatore dei temi e ogni plugin ufficiale, e gli installer Windows vengono compilati e
testati automaticamente ad ogni release — ma molto di ciò che parla con un vero client o con
un vero servizio web è stato provato soprattutto su dati registrati o costruiti. Quello che
nessuno ha ancora visto funzionare è elencato, riga per riga, in
[docs/MANUAL-TESTS.md](docs/MANUAL-TESTS.md). Se qualcosa non funziona sul tuo PC,
[apri una segnalazione](https://github.com/SpheralComa441/Kanso/issues): è la cosa più utile
che puoi fare per il progetto.

## Compilare dai sorgenti

Servono Node.js 22 e una toolchain Rust stabile, su Windows 10 o 11.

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
