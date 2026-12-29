# Account degli store: che cosa fa Kanso con il tuo accesso / Store accounts: what Kanso does with your sign-in

Questa pagina dice, senza giri di parole, che cosa succede quando accedi a uno store da Kanso:
che cosa Kanso vede, che cosa conserva, dove, a chi lo invia e come lo cancelli. Ogni
affermazione rimanda al file del codice in cui la puoi verificare.
*This page says plainly what happens when you sign in to a store from Kanso: what Kanso sees,
what it keeps, where, whom it sends it to and how you delete it. Every statement points to the
source file where you can check it. The English version follows the Italian one.*

---

## In breve

- **La password non passa mai da Kanso.** La scrivi sulla pagina dello store (nel tuo browser, o
  in una finestra che mostra la pagina dello store) e arriva solo allo store. Kanso non la
  legge, non la salva, non la invia a nessuno. Vale anche per i codici a due fattori.
- **Kanso non ha server.** Non esiste un servizio di Kanso a cui possa arrivare qualcosa: niente
  telemetria, niente statistiche, niente copia "nel cloud". Tutto resta sul tuo PC.
- **Sul PC resta solo la sessione** che lo store rilascia dopo l'accesso (un token, oppure i
  cookie del sito dello store). Serve a una cosa sola: chiedere *a quello stesso store* l'elenco
  dei tuoi giochi. Non viene mai inviata ad altri.
- **Accedere è facoltativo.** Kanso funziona senza: l'accesso serve solo a vedere in libreria i
  giochi che possiedi e non hai installato.
- **«Esci» cancella tutto** ciò che riguarda quell'account: la voce in `accounts.json` e, per
  gli store con finestra di accesso, il profilo del browser di quella finestra. I giochi già in
  libreria restano.
- **Su un Mac** valgono le stesse regole; cambiano gli store, i posti e chi custodisce la chiave:
  vedi [Su Mac](#su-mac).

## Store per store

Tutti i file stanno nella cartella dati di Kanso, `%LOCALAPPDATA%\com.kanso.launcher` (per il Mac
vedi [Su Mac](#su-mac)).

| Store | Dove accedi | Che cosa resta sul PC | Dove | A chi viene inviato |
|---|---|---|---|---|
| **Epic Games** | Nel tuo browser, sulla pagina di Epic; alla fine incolli in Kanso il codice mostrato | Il token di rinnovo della sessione | `accounts.json`, cifrato | Solo ai servizi di Epic (`*.ol.epicgames.com`, `*.on.epicgames.com`) |
| **GOG** | Nel tuo browser, sulla pagina di GOG; alla fine incolli l'indirizzo della pagina | Il token di rinnovo della sessione | `accounts.json`, cifrato | Solo a GOG (`auth.gog.com`, `embed.gog.com`) |
| **Ubisoft Connect** | In una finestra di Kanso che mostra la pagina di Ubisoft | I ticket di sessione rilasciati da Ubisoft | `accounts.json`, cifrato | Solo a Ubisoft (`public-ubiservices.ubi.com` per la sessione e l'elenco dei giochi; `api-uplayplusvault.ubi.com` per i giochi dell'abbonamento Ubisoft+) |
| **EA app** | In una finestra di Kanso che mostra la pagina di EA | I cookie del sito di EA | `signin\ea\` (profilo del browser di quella finestra) | Solo a EA: i cookie li usa la finestra con `accounts.ea.com`; il token temporaneo che EA rilascia va a `service-aggregation-layer.juno.ea.com` e non viene salvato |
| **Battle.net** | In una finestra di Kanso che mostra la pagina di Battle.net | I cookie del sito di Battle.net | `signin\battlenet\` (profilo del browser di quella finestra) | Solo a Blizzard: l'elenco dei giochi viene letto nella finestra stessa, da `account.battle.net` |
| **Xbox** | Nel tuo browser, sulla pagina di Microsoft; alla fine Microsoft rimanda il browser a Kanso, su questo PC | Il token di rinnovo della sessione Microsoft | `accounts.json`, cifrato | Solo a Microsoft (`login.live.com` per la sessione; `user.auth.xboxlive.com` e `xsts.auth.xboxlive.com` per entrare in Xbox Live; `titlehub.xboxlive.com` per l'elenco dei giochi) |

- **Cifrato** significa protetto con la *Data Protection API* di Windows per il tuo utente: il
  file non serve a nulla su un altro PC o a un altro utente dello stesso PC
  ([`secrets.rs`](../src-tauri/crates/kanso-core/src/secrets.rs)). Su un Mac la chiave sta nel tuo
  portachiavi.
- In `accounts.json` ci sono anche, in chiaro, il nome dell'account (per mostrare «Collegato
  come ...»), il suo identificativo presso lo store e il momento dell'accesso.
- Per EA e Battle.net, al posto del token il file contiene solo l'annotazione che qualcuno ha
  effettuato l'accesso: questi store non rilasciano nulla da conservare
  ([`accounts.rs`](../src-tauri/crates/kanso-core/src/accounts.rs)).
- Steam non ha accesso in Kanso: la sua libreria viene letta dai file locali del client, senza
  credenziali.
- **Xbox:** l'accesso chiede a Microsoft il solo permesso di entrare in Xbox Live
  (`Xboxlive.signin`, più quello di restare collegati): non la posta, non i file, non il
  profilo dell'account Microsoft. Da Xbox Live Kanso legge il gamertag, per mostrarlo, e la
  cronologia dei titoli. **Che cosa contiene quell'elenco:** i giochi che l'account ha *avviato
  almeno una volta* su un PC. Un gioco comprato e mai avviato non c'è, e Microsoft non dà a un
  programma esterno l'elenco degli acquisti. Nemmeno dice in modo affidabile se l'account ha
  Game Pass: per questo il catalogo Game Pass è un'opzione a parte (vedi sotto).
- **Xbox, come torna la risposta.** Microsoft non vuole che il codice di accesso venga copiato a
  mano (la sua pagina lo cancella dall'indirizzo, per proteggere dalle truffe). Il modo che
  prevede per i programmi desktop è un altro: finito l'accesso, rimanda il browser
  all'indirizzo `http://localhost:42813/xbox`, cioè a Kanso **su questo stesso PC**. Per
  questo, e solo mentre un accesso è in corso (al più dieci minuti), Kanso ascolta su quella
  porta. L'ascolto è legato agli indirizzi locali del computer: **nessun altro dispositivo
  può raggiungerlo**, nemmeno nella tua rete di casa. Risponde a una sola richiesta, quella che
  porta il contrassegno casuale dell'accesso in corso; a tutto il resto risponde «non trovato».
  Non serve file e non esegue nulla, e viene chiuso appena arriva la risposta, annulli o scade
  il tempo. Il codice ricevuto vale pochi minuti e serve solo insieme a un segreto che non
  esce da Kanso (PKCE): letto da un altro programma, è inutile
  ([`browser_signin.rs`](../src-tauri/src/browser_signin.rs)).

**Che cosa viene letto dall'account.** Solo l'elenco dei giochi: titolo, identificativo, e la
copertina dove lo store la dà. Per Ubisoft anche le piattaforme su cui possiedi ogni gioco: un
gioco entra in libreria solo se lo possiedi per PC, e quelli che hai soltanto su console
(PlayStation, Xbox, Switch) restano fuori. Più i giochi dell'abbonamento Ubisoft+ che hai in
libreria. Sotto ogni account collegato le Impostazioni dicono quanti giochi sono stati letti; per
Ubisoft anche quanti vengono da un abbonamento e quanti sono stati lasciati fuori. Nient'altro viene
chiesto: né amici, né acquisti, né dati di pagamento.

## Che cosa Kanso legge dai client installati, senza alcun accesso

Oltre agli account, Kanso legge dal disco ciò che i client degli store già sanno dei tuoi
giochi: l'elenco di Steam, il catalogo di Epic, il database di GOG Galaxy e la cache di
Ubisoft Connect. Sono letture locali: **nessuna richiesta di rete, nessuna credenziale, nulla
viene scritto o modificato** in quei file.

**I giochi della famiglia di Steam.** Per sapere quali giochi di Steam sono tuoi e quali ti
arrivano dalla condivisione familiare, anche quando non sono installati, Kanso legge l'elenco
delle licenze che il client di Steam tiene in `userdata\<numero>\config\licensecache`. Ogni
licenza dice a quale account appartiene: quelle di un altro account sono della famiglia. Il
file è offuscato dal client con il numero del tuo account (il nome di quella cartella); Kanso
lo decodifica in memoria, ne tiene solo «questo gioco è tuo / è della famiglia» e non salva né
invia altro. Se il file manca o non si lascia leggere, vale ciò che dice il gioco installato.

**La cache di Ubisoft Connect merita due righe in più**, perché è l'unico posto in cui si trova
l'elenco completo dei giochi che puoi installare su questo PC, compresi quelli che ti arrivano
da Ubisoft+ o da Xbox Game Pass (l'elenco dell'account su internet non li contiene).

- I client recenti tengono quell'elenco in `configurations.vdat`, cifrato (AES-256-GCM). La
  chiave sta accanto, in `%LOCALAPPDATA%\Ubisoft Game Launcher\store\`, ed è a sua volta
  protetta **da Windows per il tuo utente** (DPAPI: la stessa protezione che Kanso usa per i
  propri token). Windows la consegna a qualunque programma avviato da te, e a nessun altro.
- Kanso chiede a Windows quella chiave, apre l'elenco **in memoria** e ne legge i giochi: nome,
  numero del gioco nel launcher, nome del file della copertina. In quel file non ci sono
  password, sessioni o dati di pagamento.
- La chiave viene usata una volta e scartata: **non viene salvata, mostrata né inviata**. Kanso
  non scrive nulla nella cartella di Ubisoft Connect e non aggira alcuna protezione dei giochi:
  legge un elenco che è tuo, sul tuo PC, con la chiave che Windows custodisce per te.
- Se preferisci che Kanso non lo faccia, il file sorgente è uno solo
  ([`ubisoft_cache.rs`](../src-tauri/crates/kanso-core/src/scanner/ubisoft_cache.rs)) e la
  lettura è indipendente dall'accesso: senza Ubisoft Connect installato non succede nulla.

**Xbox Game Pass su Battle.net: lo dici tu.** Il sito di Battle.net non dice se un account ha
Game Pass e non elenca i giochi che Game Pass rende installabili finché non li avvii una volta.
Nemmeno l'accesso a Xbox lo dice in modo affidabile. Per questo nelle Impostazioni c'è la spunta *«Ho Xbox Game Pass
collegato a Battle.net»*: se la metti, Kanso aggiunge come «non installati» i giochi di un
elenco incluso nel programma ([`battlenet_account.rs`](../src-tauri/crates/kanso-core/src/battlenet_account.rs)),
preso dalla pagina di supporto di Blizzard. È solo una tua dichiarazione salvata in
`config.json`: **non parte alcuna richiesta e nessuno viene informato**. Se un gioco non è
compreso nel tuo piano, Battle.net semplicemente non te lo farà installare.

**Il catalogo di Xbox Game Pass per PC: un'altra spunta, e questa volta una richiesta parte.**
Con *«Aggiungi il catalogo di Xbox Game Pass per PC»* Kanso legge il catalogo **pubblico** di
Microsoft, lo stesso che mostrano l'app Xbox e xbox.com, e ne aggiunge i giochi come «non
installati», con il pulsante che li apre nell'app Xbox
([`gamepass.rs`](../src-tauri/crates/kanso-core/src/gamepass.rs)).

- Le richieste vanno a `catalog.gamepass.com` (l'elenco) e a `displaycatalog.mp.microsoft.com`
  (nome, copertina e pacchetto di ogni gioco). Rispondono a chiunque: **non serve un account e
  non viene inviato nulla che ti riguardi**, nemmeno se hai effettuato l'accesso a Xbox. L'unica
  cosa che Microsoft apprende è ciò che apprende ogni sito: l'indirizzo IP da cui arriva la
  richiesta. Il paese del catalogo è dedotto dalla lingua dell'interfaccia.
- Il catalogo viene letto al più una volta al giorno. Un gioco che ne esce viene tolto dalla
  libreria, se non è installato; togliendo la spunta escono tutti quelli non installati.
- La spunta è spenta finché non la metti tu: senza, nessuna di queste richieste parte.

## La finestra di accesso (Ubisoft, EA, Battle.net)

Questi tre store non hanno un accesso "con codice da incollare": la sessione nasce e resta
dentro la loro pagina. Per questo Kanso apre **la pagina dello store** in una finestra a parte.
Che cosa fa e che cosa non fa quella finestra è scritto, come contratto, in
[`signin.rs`](../src-tauri/crates/kanso-core/src/signin.rs); il codice che la apre è
[`signin_window.rs`](../src-tauri/src/signin_window.rs). In concreto:

1. **Mostra la pagina di accesso dello store, e basta.** Kanso non esegue nulla sul modulo di
   accesso: nessuno script suo, nessun tasto osservato, nessun contenuto letto, nessuna
   richiesta della pagina intercettata. Password e codici vanno dalla pagina allo store, come
   in un normale browser. Per completezza, due cose che invece accadono:
   - Kanso **vede l'indirizzo** di ogni pagina che la finestra apre: gli serve per capire
     quando lo store ha finito e per rifiutare ciò che non è `https`. Gli indirizzi non vengono
     salvati; in un messaggio d'errore possono comparire solo sito e percorso (mai la parte
     dopo il `?`, che può contenere codici);
   - **Tauri**, il framework con cui Kanso è costruito, aggiunge a ogni finestra il proprio
     codice di avvio. Non legge la pagina, e i comandi che servirebbe a chiamare sono rifiutati
     a questa finestra (punto 3).
2. **Dopo che lo store ti ha fatto accedere**, Kanso esegue *uno* di due script, entrambi di
   una riga e scritti per esteso in `signin.rs` (`SCRIPTS`). Mai mentre stai accedendo, e mai
   su una pagina in cui hai scritto qualcosa:
   - per Ubisoft, lo script legge le tre voci in cui il sito stesso tiene la sessione appena
     ottenuta. Non succede nulla finché Ubisoft non manda la finestra al suo indirizzo
     `connect.ubisoft.com/ready`, cosa che fa solo ad accesso completato (lì non c'è niente da
     leggere: oggi risponde «pagina non trovata»). A quel punto Kanso porta la finestra su una
     pagina vuota dello stesso sito, `connect.ubisoft.com/change_domain/`, e legge lì. Solo se
     quella pagina non è leggibile, ricarica da capo l'indirizzo di accesso (una pagina nuova,
     in cui non è stato scritto nulla) e legge **una volta sola**, nell'istante in cui compare;
   - per EA e Battle.net, su un indirizzo che contiene solo la risposta dello store in formato
     JSON (il token temporaneo di EA; l'elenco dei giochi di Battle.net): legge il testo della
     pagina.

   Nessun altro script può essere eseguito: la finestra rifiuta tutto ciò che non è in quell'elenco,
   e un test controlla che quei due script non tocchino moduli, campi, cookie o rete
   (`the_scripts_only_read_what_the_store_handed_out`).
3. **È isolata dal resto di Kanso.** Ha un profilo del browser tutto suo, uno per store
   (`signin\<store>\`): i suoi cookie non sono quelli dell'app né di un altro store. Può aprire
   solo indirizzi `https` (anche nelle finestrelle che la pagina dello store apre da sé, per
   esempio «accedi con...»), non scarica file, e non può chiamare nessun comando di Kanso: i
   comandi sono concessi alla sola finestra principale
   ([`capabilities/default.json`](../src-tauri/capabilities/default.json)) e Tauri li rifiuta
   alle pagine che non sono dell'app. La pagina dello store non può quindi leggere impostazioni,
   chiavi API, libreria o file.
   Per **Battle.net**, se nessuno ha effettuato l'accesso il sito non mostra da solo il modulo:
   Kanso porta la finestra all'indirizzo con cui il sito avvia l'accesso e, solo se nemmeno
   quello mostra il modulo, all'indirizzo di uscita del sito (che al modulo conduce; è la strada
   usata da Playnite). Questo avviene soltanto nella finestra in cui stai accedendo, mai in
   quella nascosta e mai dopo che il modulo è comparso; riguarda comunque solo il profilo di
   quella finestra, non il tuo browser né l'app Battle.net.
4. **Per Ubisoft il profilo del browser viene cancellato subito dopo l'accesso**: la sessione
   sta già, cifrata, in `accounts.json`. Per EA e Battle.net il profilo resta, perché *è* la
   sessione; viene cancellato quando esci.
5. **Rinnovo senza disturbare.** Per EA e Battle.net, quando Kanso aggiorna la libreria riapre
   la stessa finestra senza mostrarla, giusto il tempo di chiedere allo store la risposta di cui
   sopra. Se lo store chiede di nuovo le credenziali, Kanso non fa nulla: segna la sessione come
   scaduta e le Impostazioni ti invitano ad accedere di nuovo.

**Restare collegati.** I cookie di EA e Battle.net sopravvivono alla chiusura di Kanso solo se
sulla pagina dello store spunti l'opzione per restare collegato; il ticket di Ubisoft si
rinnova solo con «Remember me». Senza, i giochi già importati restano in libreria, ma per
vedere i nuovi acquisti dovrai accedere di nuovo.

## Su Mac

Quello che questa pagina dice vale anche su un Mac, con queste differenze.

- **Gli account sono quattro**: Epic Games, GOG, EA e Battle.net. Ubisoft Connect e l'app Xbox non
  esistono per Mac: i loro account, il catalogo Game Pass e la spunta per Battle.net lì non
  compaiono, e nessuna delle richieste descritte sopra per loro viene fatta.
- **Che cosa entra in libreria.** Di Epic, di GOG e di EA solo i giochi che lo store dice fatti per
  Mac; di Battle.net quelli che lo sono secondo un elenco incluso in Kanso, e quelli che Kanso non
  conosce. EA dice fatti per Mac anche vecchi giochi a 32 bit, come *Spore* e *SimCity*, che macOS non
  apre più dalla versione 10.15: Kanso li lascia fuori, e dove EA non dice che sono a 32 bit usa un
  elenco incluso in Kanso. A EA chiede le stesse cose che su Windows e, per ogni gioco, per quali
  sistemi è fatto e se il suo programma è a 32 o a 64 bit. Un gioco che EA vende ma che ha fatto
  qualcun altro può restare tra i *Non installati* anche dopo averlo installato: tra le app installate
  Kanso riconosce solo i giochi di EA. Il numero nelle Impostazioni è quello dei giochi che entrano
  in libreria.
- **La cartella dati** è `~/Library/Application Support/com.kanso.launcher`.
- **I token in `accounts.json` sono cifrati** (AES-256-GCM) con una chiave casuale, creata al primo
  accesso e custodita nel portachiavi *login* del tuo utente, alla voce *Kanso*. Kanso la mette e la
  legge con il programma di Apple `/usr/bin/security`
  ([`secrets.rs`](../src-tauri/crates/kanso-core/src/secrets.rs)). Il file copiato altrove, o letto
  da un altro utente del Mac, non serve a nulla. **Non è una difesa dagli altri programmi che avvii
  tu**: possono chiedere quella chiave come fa Kanso. È così anche su Windows.
- **Se il portachiavi è bloccato** macOS può chiederti la password, e Kanso aspetta fino a un
  minuto. Se resta chiuso nessun account viene scollegato: le Impostazioni lo dicono, e Kanso ci
  riprova dopo dieci minuti, o subito quando accedi a uno store.
- **I cookie di EA e Battle.net li tiene WebKit**, il motore delle pagine di macOS, in
  `~/Library/WebKit/com.kanso.launcher/WebsiteDataStore/`, in una cartella che cambia a ogni accesso.
  In `signin/<store>/` c'è solo il suo identificativo (`web-data-id`). *Esci* cancella l'una e
  l'altro.
- **La finestra di accesso** apre solo indirizzi `https` anche qui, più quelli con cui una pagina
  riempie da sé i propri riquadri (`about:`, `blob:`, `data:`), come fanno i captcha: WebKit chiede
  il permesso anche per quelli. Le finestrelle aperte dalla pagina dello store hanno per titolo il
  sito che mostrano, e si chiudono con l'accesso
  ([`signin_window.rs`](../src-tauri/src/signin_window.rs)).

Il portachiavi vero e le pagine vere degli store non sono ancora stati provati su un Mac: che cosa
resta da vedere è nelle [prove manuali](MANUAL-TESTS.md#su-mac).

## Con che identità Kanso parla agli store

Nessuno di questi store offre un'API pubblica per la libreria di un utente. Come gli altri
launcher liberi che la mostrano (Heroic, Legendary, Lutris, Playnite), Kanso usa i servizi che
usano i client e i siti degli store stessi, presentandosi con gli identificativi di
applicazione che quei progetti pubblicano nel loro codice (l'id e il segreto del launcher di
Epic e di GOG Galaxy, l'id del sito "Club" di Ubisoft, l'id del sito di EA). **Identificano il
programma, non te**: nel codice di Kanso non c'è nulla che riguardi un utente.

**Per Xbox l'identità è quella di Kanso.** Microsoft chiede che ogni programma sia registrato
presso di lei: Kanso si presenta con il proprio id di applicazione, registrato da chi mantiene
il progetto, e la pagina di consenso di Microsoft mostra il nome «Kanso». L'id è pubblico, non
ha un segreto associato e identifica il programma, non te; è una sola costante in
[`xbox_account.rs`](../src-tauri/crates/kanso-core/src/xbox_account.rs). Le richieste che
seguono l'accesso sono quelle che fa Playnite, nello stesso ordine.

Questi servizi non sono documentati e possono cambiare: se uno store cambia qualcosa,
l'accesso a quello store smette di funzionare finché Kanso non viene aggiornato. In quel caso
Kanso lo dice (indicando su quali pagine si è fermato, senza mai mostrare codici o token) e non
tenta altre strade.

## Come cancellare tutto

- **Un account:** Impostazioni → *Account degli store* → **Esci**.
- **Tutto a mano:** chiudi Kanso e cancella `accounts.json` e la cartella `signin` in
  `%LOCALAPPDATA%\com.kanso.launcher`. Su un Mac sono in
  `~/Library/Application Support/com.kanso.launcher`; cancella anche
  `~/Library/WebKit/com.kanso.launcher/WebsiteDataStore` e, in *Accesso Portachiavi*, la voce
  *Kanso*.
- **Dal lato dello store:** ogni store ha una pagina in cui vedere e revocare le sessioni
  attive; revocarle lì rende inutile qualunque cosa sia rimasta sul PC.

## Come verificare da te

| Che cosa | Dove guardare |
|---|---|
| Il contratto della finestra e i due script | [`kanso-core/src/signin.rs`](../src-tauri/crates/kanso-core/src/signin.rs) |
| La finestra: profilo separato, solo `https`, nessun download | [`src-tauri/src/signin_window.rs`](../src-tauri/src/signin_window.rs) |
| I passi di ogni store, e i test che li percorrono | `ubisoft_account.rs`, `ea_account.rs`, `battlenet_account.rs` in [`kanso-core/src/`](../src-tauri/crates/kanso-core/src/) |
| Accesso con codice (Epic, GOG) | `epic_account.rs`, `gog_account.rs` |
| Accesso a Xbox: richieste a Microsoft e ritorno su questo PC | `xbox_account.rs`, [`browser_signin.rs`](../src-tauri/src/browser_signin.rs) |
| Catalogo Game Pass (pubblico, senza account) | [`gamepass.rs`](../src-tauri/crates/kanso-core/src/gamepass.rs) |
| Che cosa finisce in `accounts.json` e come | [`accounts.rs`](../src-tauri/crates/kanso-core/src/accounts.rs), [`secrets.rs`](../src-tauri/crates/kanso-core/src/secrets.rs) |
| I comandi dell'app (accedi, esci, aggiorna) | [`src-tauri/src/accounts.rs`](../src-tauri/src/accounts.rs) |
| I permessi delle finestre | [`src-tauri/capabilities/default.json`](../src-tauri/capabilities/default.json) |

Gli indirizzi contattati per gli account sono tutti scritti come costanti in quei file: non ce
ne sono altri.

---

## In short (English)

- **Your password never passes through Kanso.** You type it on the store's page (in your
  browser, or in a window showing the store's page) and it reaches the store only. Kanso does
  not read it, save it or send it to anyone. The same goes for two-factor codes.
- **Kanso has no server.** There is no Kanso service anything could be sent to: no telemetry,
  no statistics, no "cloud" copy. Everything stays on your PC.
- **Only the session stays on the PC**: what the store issues after the sign-in (a token, or
  the cookies of the store's site). It is used for one thing: asking *that same store* for the
  list of your games. It is never sent to anyone else.
- **Signing in is optional.** Kanso works without it: it only adds to the library the games you
  own and have not installed.
- **"Sign out" deletes everything** about that account: its entry in `accounts.json` and, for
  the stores with a sign-in window, that window's browser profile. Games already in the library
  stay.
- **On a Mac** the same rules hold; what changes is which stores there are, where things are and
  who keeps the key: see [On a Mac](#on-a-mac).

## Store by store

All files are in Kanso's data folder, `%LOCALAPPDATA%\com.kanso.launcher` (for the Mac see
[On a Mac](#on-a-mac)).

| Store | Where you sign in | What stays on the PC | Where | Whom it is sent to |
|---|---|---|---|---|
| **Epic Games** | In your browser, on Epic's page; you paste the code shown at the end | The token that renews the session | `accounts.json`, encrypted | Epic's services only (`*.ol.epicgames.com`, `*.on.epicgames.com`) |
| **GOG** | In your browser, on GOG's page; you paste the address of the last page | The token that renews the session | `accounts.json`, encrypted | GOG only (`auth.gog.com`, `embed.gog.com`) |
| **Ubisoft Connect** | In a window of Kanso showing Ubisoft's page | The session tickets Ubisoft issued | `accounts.json`, encrypted | Ubisoft only (`public-ubiservices.ubi.com` for the session and the list of games; `api-uplayplusvault.ubi.com` for the games of the Ubisoft+ subscription) |
| **EA app** | In a window of Kanso showing EA's page | The cookies of EA's site | `signin\ea\` (that window's browser profile) | EA only: the window uses the cookies with `accounts.ea.com`; the short-lived token EA issues goes to `service-aggregation-layer.juno.ea.com` and is never saved |
| **Battle.net** | In a window of Kanso showing Battle.net's page | The cookies of Battle.net's site | `signin\battlenet\` (that window's browser profile) | Blizzard only: the list of games is read in the window itself, from `account.battle.net` |
| **Xbox** | In your browser, on Microsoft's page; at the end Microsoft sends the browser back to Kanso, on this PC | The refresh token of the Microsoft session | `accounts.json`, encrypted | Microsoft only (`login.live.com` for the session; `user.auth.xboxlive.com` and `xsts.auth.xboxlive.com` to sign in to Xbox Live; `titlehub.xboxlive.com` for the list of games) |

- **Encrypted** means protected with the Windows *Data Protection API* for your user: the file
  is useless on another PC or to another user of the same PC (`secrets.rs`). On a Mac the key is in
  your keychain.
- `accounts.json` also holds, in clear, the account's name (to show "Connected as ..."), its
  identifier at the store and the time of the sign-in.
- For EA and Battle.net, in place of a token the file only notes that someone signed in: these
  stores issue nothing to keep.
- Steam has no sign-in in Kanso: its library is read from the client's local files, with no
  credentials.
- **Xbox:** the sign-in asks Microsoft for the permission to sign in to Xbox Live alone
  (`Xboxlive.signin`, plus the one to stay signed in): not mail, not files, not the profile of
  the Microsoft account. From Xbox Live Kanso reads the gamertag, to show it, and the title
  history. **What that list holds:** the games the account has *started at least once* on a
  PC. A game bought and never started is not in it, and Microsoft gives an outside program no
  list of purchases. Nor does it say reliably whether the account has Game Pass: that is why
  the Game Pass catalog is a separate option (see below).
- **Xbox, how the answer comes back.** Microsoft does not want the sign-in code copied by hand
  (its page removes it from the address, as a protection against scams). The way it provides
  for desktop programs is another: once you have signed in, it sends the browser to
  `http://localhost:42813/xbox`, that is to Kanso **on this very PC**. For that, and only while
  a sign-in is under way (ten minutes at most), Kanso listens on that port. The listener is
  bound to the computer's local addresses: **no other device can reach it**, not even on your
  home network. It answers a single request, the one carrying the random mark of the sign-in
  in progress; everything else gets "not found". It serves no file and runs nothing, and it is
  closed as soon as the answer arrives, you cancel or the time is up. The code received is
  good for a few minutes and only together with a secret that never leaves Kanso (PKCE): read
  by another program, it is useless
  ([`browser_signin.rs`](../src-tauri/src/browser_signin.rs)).

**What is read from the account.** Only the list of games: title, identifier, and the cover
where the store gives one. For Ubisoft also the platforms you have each game on: a game joins
the library only if you own it for PC, and the ones you have on a console only (PlayStation,
Xbox, Switch) are left out. Plus the games of the Ubisoft+ subscription that are in your
library. Under each signed-in account, Settings say how many games were read; for Ubisoft also how
many come from a subscription and how many were left out. Nothing else is asked for: no friends, no
purchases, no payment data.

## What Kanso reads from the installed clients, with no sign-in at all

Besides the accounts, Kanso reads from disk what the stores' clients already know about your
games: Steam's list, Epic's catalog, GOG Galaxy's database and Ubisoft Connect's cache. These
are local reads: **no network request, no credentials, nothing is written or changed** in
those files.

**The games of your Steam family.** To tell which Steam games are yours and which reach you
through family sharing, also when they are not installed, Kanso reads the list of licences
the Steam client keeps in `userdata\<number>\config\licensecache`. Each licence says which
account it belongs to: those of another account are the family's. The client obfuscates the
file with your account's number (the name of that folder); Kanso decodes it in memory, keeps
only "this game is yours / is the family's" and saves or sends nothing else. If the file is
missing or cannot be read, what the installed game says stands.

**Ubisoft Connect's cache deserves a few more lines**, because it is the only place that holds
the full list of the games you can install on this PC, including the ones Ubisoft+ or Xbox
Game Pass give you (the account's list on the internet does not have them).

- Recent clients keep that list in `configurations.vdat`, encrypted (AES-256-GCM). The key is
  next to it, in `%LOCALAPPDATA%\Ubisoft Game Launcher\store\`, itself protected **by
  Windows for your user** (DPAPI: the very protection Kanso gives its own tokens). Windows
  hands it to any program you start, and to nobody else.
- Kanso asks Windows for that key, opens the list **in memory** and reads the games from it:
  name, the game's number in the launcher, the cover's file name. There are no passwords,
  sessions or payment data in that file.
- The key is used once and dropped: **it is never stored, shown or sent**. Kanso writes
  nothing in Ubisoft Connect's folder and gets around no protection of the games: it reads a
  list that is yours, on your PC, with the key Windows keeps for you.
- If you would rather Kanso did not, it is a single source file
  ([`ubisoft_cache.rs`](../src-tauri/crates/kanso-core/src/scanner/ubisoft_cache.rs)) and the
  read does not depend on signing in: without Ubisoft Connect installed nothing happens.

**Xbox Game Pass on Battle.net: you say so.** Battle.net's site does not say whether an account
has Game Pass, and does not list the games Game Pass makes installable until they have been
started once. Signing in to Xbox does not say it reliably either. Hence the *"I have Xbox Game Pass linked to
Battle.net"* tick in Settings: with it, Kanso adds as "not installed" the games of a list that
ships with the program ([`battlenet_account.rs`](../src-tauri/crates/kanso-core/src/battlenet_account.rs)),
taken from Blizzard's support page. It is only your own statement, saved in `config.json`: **no
request is made and nobody is told**. If your plan does not include a game, Battle.net will
simply not let you install it.

**The Xbox Game Pass catalog for PC: another tick, and this time a request is made.** With
*"Add the Xbox Game Pass catalog for PC"* Kanso reads Microsoft's **public** catalog, the one
the Xbox app and xbox.com show, and adds its games as "not installed", with the button that
opens them in the Xbox app ([`gamepass.rs`](../src-tauri/crates/kanso-core/src/gamepass.rs)).

- The requests go to `catalog.gamepass.com` (the list) and `displaycatalog.mp.microsoft.com`
  (name, cover and package of each game). They answer anyone: **no account is needed and
  nothing about you is sent**, not even when you are signed in to Xbox. The only thing
  Microsoft learns is what any site learns: the IP address the request comes from. The
  catalog's country is taken from the language of the interface.
- The catalog is read at most once a day. A game that leaves it is removed from the library,
  unless it is installed; unticking removes all the ones not installed.
- The tick is off until you set it: without it, none of these requests is made.

## The sign-in window (Ubisoft, EA, Battle.net)

These three stores have no sign-in that ends on a code to paste: the session is born and stays
inside their page. So Kanso opens **the store's own page** in a separate window. What that
window may and may not do is written down, as a contract, in `kanso-core/src/signin.rs`; the
code that opens it is `src-tauri/src/signin_window.rs`.

1. **It shows the store's sign-in page, and that is all.** Kanso runs nothing on the sign-in
   form: no script of its own, no key press observed, no content read, no request of the page
   intercepted. Passwords and codes go from the page to the store, as in any browser. For
   completeness, two things that do happen:
   - Kanso **sees the address** of each page the window opens: it needs it to tell when the
     store is done and to refuse anything that is not `https`. Addresses are not saved; an
     error message may show the site and path only (never the part after the `?`, which may
     carry codes);
   - **Tauri**, the framework Kanso is built with, adds its own startup code to every window.
     It does not read the page, and the commands it would be used to call are refused to this
     window (point 3).
2. **After the store has signed you in**, Kanso runs *one* of two scripts, both one line long
   and written out in `signin.rs` (`SCRIPTS`). Never while you are signing in, and never on a
   page you have typed into:
   - for Ubisoft, the script reads the three entries in which the site itself keeps the
     session it just obtained. Nothing happens until Ubisoft sends the window to its
     `connect.ubisoft.com/ready` address, which it does only once the sign-in is complete
     (there is nothing to read there: today it answers "page not found"). Kanso then takes the
     window to a blank page of the same site, `connect.ubisoft.com/change_domain/`, and reads
     there. Only if that page cannot be read does it load the sign-in address afresh (a new
     page, in which nothing has been typed) and read **once**, the moment it shows;
   - for EA and Battle.net, on an address that holds nothing but the store's answer in JSON
     (EA's short-lived token; Battle.net's list of games): it reads the text of the page.

   No other script can run: the window refuses anything not on that list, and a test checks
   that those two scripts touch no form, field, cookie or network call.
3. **It is cut off from the rest of Kanso.** It has a browser profile of its own, one per store
   (`signin\<store>\`): its cookies are neither the app's nor another store's. It may open
   `https` addresses only (also in the small windows the store's page opens by itself, such as
   "sign in with..."), downloads nothing, and cannot call any command of Kanso: commands
   are granted to the main window alone (`capabilities/default.json`) and Tauri refuses them to
   pages that are not the app's own. The store's page therefore cannot read settings, API keys,
   the library or files.
   For **Battle.net**, when nobody is signed in the site does not show its form by itself:
   Kanso takes the window to the address the site starts a sign-in from and, only if that
   shows no form either, to the site's sign-out address (which leads to the form; it is the
   way Playnite takes). This happens only in the window you are signing in through, never in
   the unseen one and never after the form has shown; in any case it concerns that window's
   profile alone, not your browser nor the Battle.net app.
4. **For Ubisoft the browser profile is deleted right after the sign-in**: the session is
   already in `accounts.json`, encrypted. For EA and Battle.net the profile stays, because it
   *is* the session; it is deleted when you sign out.
5. **Renewal without getting in the way.** For EA and Battle.net, when Kanso refreshes the
   library it reopens the same window without showing it, just long enough to ask the store for
   the answer described above. If the store asks for credentials again, Kanso does nothing: it
   marks the session as expired and Settings invites you to sign in again.

**Staying signed in.** The cookies of EA and Battle.net outlive Kanso only if you tick the
option to stay signed in on the store's page; Ubisoft's ticket renews only with "Remember me".
Without it, the games already imported stay in the library, but to see new purchases you will
have to sign in again.

## On a Mac

What this page says holds on a Mac too, with these differences.

- **There are four accounts**: Epic Games, GOG, EA and Battle.net. Ubisoft Connect and the Xbox app
  do not exist for the Mac: their accounts, the Game Pass catalog and the tick for Battle.net are not
  shown there, and none of the requests described above for them is made.
- **What joins the library.** Of Epic, of GOG and of EA only the games the store says are made for the
  Mac; of Battle.net those that are by a list that ships with Kanso, and those Kanso does not know. EA
  also says it of old 32-bit games, such as *Spore* and *SimCity*, which macOS has not opened since
  10.15: Kanso leaves them out, by a list that ships with it where EA does not say that they are
  32-bit. It asks EA what it asks on Windows and, for each game, which systems it is made for and
  whether its program is 32 or 64-bit. A game that EA sells and somebody else made may stay among the
  *Not installed* even once installed: of the installed apps Kanso recognises only EA's own games. The
  number in Settings is that of the games that join the library.
- **The data folder** is `~/Library/Application Support/com.kanso.launcher`.
- **The tokens in `accounts.json` are encrypted** (AES-256-GCM) with a random key, made at the first
  sign-in and kept in your user's *login* keychain, as the item *Kanso*. Kanso puts it there and
  reads it with Apple's own program, `/usr/bin/security`
  ([`secrets.rs`](../src-tauri/crates/kanso-core/src/secrets.rs)). The file copied elsewhere, or read
  by another user of the Mac, is useless. **It is no defence from the other programs you start**:
  they can ask for that key as Kanso does. It is so on Windows too.
- **If the keychain is locked** macOS may ask you for its password, and Kanso waits up to a minute.
  If it stays closed no account is signed out: Settings say so, and Kanso tries again after ten
  minutes, or at once when you sign in to a store.
- **The cookies of EA and Battle.net are kept by WebKit**, which draws the pages on macOS, in
  `~/Library/WebKit/com.kanso.launcher/WebsiteDataStore/`, in a folder that changes at every sign-in.
  In `signin/<store>/` there is only its identifier (`web-data-id`). *Sign out* deletes both.
- **The sign-in window** opens `https` addresses only here too, plus those a page fills its own
  frames with (`about:`, `blob:`, `data:`), as captchas do: WebKit asks about those as well. The
  small windows the store's page opens have the site they show for a title, and close with the
  sign-in ([`signin_window.rs`](../src-tauri/src/signin_window.rs)).

The real keychain and the stores' real pages have not been tried on a Mac yet: what is still to be
seen is in the [manual tests](MANUAL-TESTS.md#su-mac) (in Italian).

## The identity Kanso uses with the stores

None of these stores offers a public API for a user's library. Like the other free launchers
that show it (Heroic, Legendary, Lutris, Playnite), Kanso uses the services the stores' own
clients and sites use, with the application identifiers those projects publish in their code
(the id and secret of Epic's launcher and of GOG Galaxy, the id of Ubisoft's "Club" site, the
id of EA's site). **They name the program, not you**: nothing in Kanso's code concerns a user.

**For Xbox the identity is Kanso's own.** Microsoft wants every program registered with it:
Kanso presents itself with its own application id, registered by the project's maintainer, and
Microsoft's consent page shows the name "Kanso". The id is public, has no secret to go with it
and names the program, not you; it is a single constant in
[`xbox_account.rs`](../src-tauri/crates/kanso-core/src/xbox_account.rs). The requests that
follow the sign-in are the ones Playnite makes, in the same order.

These services are undocumented and may change: if a store changes something, signing in to
that store stops working until Kanso is updated. Kanso then says so (naming the pages it
stopped on, never showing codes or tokens) and tries nothing else.

## Deleting everything

- **One account:** Settings → *Store accounts* → **Sign out**.
- **By hand:** close Kanso and delete `accounts.json` and the `signin` folder in
  `%LOCALAPPDATA%\com.kanso.launcher`. On a Mac they are in
  `~/Library/Application Support/com.kanso.launcher`; delete also
  `~/Library/WebKit/com.kanso.launcher/WebsiteDataStore` and, in *Keychain Access*, the item
  *Kanso*.
- **On the store's side:** every store has a page to see and revoke active sessions; revoking
  them there makes whatever is left on the PC useless.
