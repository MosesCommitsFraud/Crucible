# Portierung von T3 Code und DevBench

Stand 22.12.2026. Dieser Plan gilt vor [plan.md](plan.md) und den [Entscheidungen](entscheidungen/) 0001 bis 0011, wo sie ihm bei Aussehen, Umfang oder Reihenfolge widersprechen. Architektur, Protokoll, Sicherheit und Qualität aus plan.md gelten weiter.

## Ziel

Crucible kann, was T3 Code und DevBench können, und sieht zuerst auch genauso aus. Es bleibt eine native App in Rust mit Rune. Erst wenn das steht, wird das Aussehen umgebaut. Auch das Backend entsteht vollständig in Rust. Eine zweite Fassung in Blood steht daneben, kein Schritt wartet darauf ([0013](entscheidungen/0013-blood.md)).

Der Stand davor liegt im Branch `zwischenstand`. Auf `main` geht es weiter.

## Vorlagen

| Vorlage | Fester Stand | Wofür |
|---|---|---|
| T3 Code | `21ade2d3701` | Aussehen und Funktionen |
| DevBench | `1699841f` und der Branch `feat/background-work-rows` (`6f4a2aab`) | alles, was DevBench hinzugefügt oder bewusst geändert hat |
| kladde-gpui | `1e32051`, Chat im Branch `devbench/chat-panel-rebuild` | Rust-Code für Eingabefeld, OpenCode und Updates der CLIs |
| RuneBench | `54df993` | Rust-Code für Claude, Codex, Maschinen und GitHub |

Der Stand ist fest, weil sich T3 Code täglich ändert. Neueres kommt erst nach der Portierung dazu.

DevBench ist ein Fork von T3 Code. Die verglichenen Grundwerte für Farben, Radien und Maße sind gleich. Deshalb gibt es eine gemeinsame Vorlage und nur wenige Stellen, an denen sich beide widersprechen.

## Wo sich beide widersprechen

Regel: Was DevBench bewusst geändert hat, gewinnt. Sonst gilt T3 Code, weil es dort neuer ist.

| Stelle | Vorschlag | Anders in der anderen App |
|---|---|---|
| Seitenleiste | DevBench: Projektordner, Threads mit zwei Zeilen | T3 Code: flache Liste mit Angeheftet, Aktiv, In Arbeit |
| Kopf der Seitenleiste | DevBench: Logo in der Mitte, Pfeile rechts | T3 Code: Logo links, Pfeile daneben |
| Aufteilung der Einstellungen | DevBench, dazu die neue Seite „Tools“ aus T3 Code | T3 Code: eigene Seiten für Labs und Wartung |
| Schrift für Code | DevBench: OpenMono | T3 Code: Schrift des Systems |
| Hintergrundarbeit im Chat | DevBench: eine Zeile je Aufgabe | T3 Code: eine Zeile, die sich aufklappt |
| Git-Aktionen in den Infos zum Thread | DevBench: sichtbar | T3 Code: ausgeblendet |
| Zustände der Threads, Freigaben, Gruppen von Werkzeugen | T3 Code | DevBench: älterer Stand |

Name, Logo und Icon bleiben die von Crucible. Die Marken von T3 Code werden nicht übernommen.

## Umfang

**Dabei** ist alles, was in einer der beiden Apps am Desktop geht, außer den Punkten hier:

| Bleibt vorerst draußen | Warum |
|---|---|
| T3 Connect, Gastlinks, Push aufs Handy, gehostete Web-App | brauchen die Cloud von T3 |
| Apps für iOS und Android | nicht der Desktop |
| Spracheingabe, geplante Aufgaben, Bildschirmaufnahme, Vorschlag für die nächste Nachricht, Import von Cookies, Telemetrie | DevBench hat sie bewusst entfernt |
| Labs von T3 Code: Workflows, Broadcast, Simlock, Gruppen von Threads, eigene Fenster und andere | dort selbst noch Versuche |
| Cursor Origin, GitCafe, TanStack Source, Anmeldung über eine GitHub-App | Dienste ohne offene Schnittstelle oder mit eigenen Schlüsseln, die Crucible nicht hat |
| Eigene Bilder für Entwicklungs- und Nightly-Ausgaben | solche Ausgaben gibt es von Crucible nicht |
| Eigenes CSS | Rune zeichnet ohne CSS. Eigene Farben hat jedes Theme, Schriften stehen unter „Darstellung“ |
| Oberflächen, die MCP-Server in den Chat zeichnen („Show app“) | sie brauchen eine Webansicht mitten im Gespräch, und bisher liefert sie kaum ein Server |
| Mitglieder eines Workflows als eigene Zeilen bei den Subagenten, der Dialog „Subagent work“ | gehören zu den Workflows aus den Labs. Was ein Subagent tat, steht in seinem Thread. |
| Hinweis „Reclaim database space“, Schalter „Local environment off“ | erst nötig, wenn die Datenbank im Alltag zu groß wird. Und ohne den eigenen Daemon hat das Fenster nichts anzuzeigen |
| Schalter für ein WSL-Backend | Crucible richtet auf einem Rechner nichts von selbst ein und startet unter Windows keinen zweiten Daemon in WSL. Ein Linux in WSL, das per SSH erreichbar ist, lässt sich wie jeder andere Rechner hinzufügen. |

**Was Crucible schon mehr kann**, etwa Projektleiste, Teams, Actions, Releases, Posteingang und die Steuerung lokaler Modelle, bleibt im Daemon erhalten. In der neuen Oberfläche bekommt es erst nach der Portierung wieder einen Platz.

## Was bleibt und was neu gebaut wird

| Teil | Vorgehen |
|---|---|
| Daemon, Protokoll, Kommandozeile, alle `crates/` | bleiben. Sie kennen die Oberfläche nicht. Fehlende Funktionen kommen dazu. |
| `ui/theme` | Werte und Namen aus der `index.css` von T3 Code. Acht Grundfarben je Theme reichen dafür nicht. |
| `ui/kit` | neu und größer: jeder Baustein aus `components/ui` von T3 Code, der gebraucht wird |
| Ansichten in `ui/features` und `apps/desktop` | neu. Dabei trennt jede Datei Zustand und Darstellung, die heute oft gemischt sind. |
| Tests | Tests für Verhalten bleiben. Tests für das alte Layout werden mit ihrer Ansicht ersetzt. |

### Code von anderswo

| Herkunft | Übernehmen | Nicht übernehmen |
|---|---|---|
| kladde-gpui | `crates/composer` (Markdown im Eingabefeld, Menüs für `/`, `@` und `$`, abgelegte Entwürfe), Updates der CLIs, Modellkatalog, OpenCode über HTTP mit Fragen und Abzweigen | Chat-Laufzeit, Speicher und die Claude-Brücke. Crucible hat dafür den Daemon. |
| RuneBench | aus `agent-claude` und `agent-codex`: Rückfragen von MCP-Servern und was uns sonst fehlt | Oberfläche, sie gehört zu OpenCode |
| T3 Code | Verhalten der übrigen Anbieter | |

kladde-gpui kennt Claude, Codex und OpenCode. Diese drei hat Crucible auch schon. Alle weiteren Anbieter gibt es bisher nur in TypeScript.

Übernommener oder nachgebauter Code kommt mit Stand und Lizenztext in `THIRD_PARTY_NOTICES.md`. T3 Code, DevBench und RuneBench stehen unter MIT. kladde-gpui hat keine eigene Lizenzdatei und nennt T3 Code als Herkunft einzelner Teile. Das ist vor der Übernahme zu klären.

## Schritte

Jeder Schritt endet in einer App, die startet und mit der man arbeiten kann. Gearbeitet wird in kleinen Pull Requests, die gleich gemergt werden.

### 1. Vergleichsbilder

- [x] T3 Code und DevBench am festen Stand mit eigenem Datenordner starten. Beide verlangen Node 26.
- [x] Jede Ansicht in festen Größen aufnehmen, hell und dunkel, mit denselben Beispieldaten wie in `demo.rs`
- [x] `cargo xtask bilder --beside <Ordner>` zeigt Vorlage und Crucible nebeneinander, `--size` legt die Größe fest. Verglichen werden die Szenen `harbor-*`, die dieselben Beispieldaten haben.

### 2. Theme und Bausteine

- [x] Farben, Schriften, Radien, Schatten und Maße
- [x] Knöpfe, Felder, Schalter, Auswahl, Menüs, Dialoge, Popover, Hinweise, Reiter, Tastenkürzel, Meldungen
- [x] Themes Grove, Ocean, Ember und Iris, Kontrast, eigene Themes
- [x] Im Theme-Editor eine Farbe aus dem Fenster wählen und sehen, wo eine Farbe verwendet wird. Das liest Crucible aus dem letzten Bild, ohne etwas doppelt zu zeichnen. Rollen mit genau derselben Farbe lassen sich so nicht unterscheiden, und der Rest des Fensters wird nicht abgedunkelt.

### 3. Fenster und Seitenleiste

- [x] Fensterleiste, Kopf, Vor und Zurück, Seitenleiste in der Breite ziehen und ausblenden. Das Fenster öffnet dort und so groß, wie es zuletzt stand, auch maximiert; ist sein Bildschirm nicht mehr da, wählt das System den Platz. Unter Wayland verrät das System weder Platz noch Größe, dort öffnet es wie beim ersten Mal
- [x] Terminals unter dem Chat, bis zu vier in einer Gruppe, alle gleich groß wie im Vorbild. In `CRUCIBLE_PROJECT` steht der Ordner des Projekts und in `CRUCIBLE_WORKTREE` der des Worktrees. Nach einem Neustart des Daemons kommen sie mit ihrem Text und einer neuen Shell wieder. Ist etwas markiert, kopiert Strg+C, erst das nächste hält das Programm an, und unter Windows fügt Strg+V ein. Umschalt mit Bild auf und ab blättert im Verlauf, Alt mit den Pfeilen geht Wort für Wort, außer in Programmen, die den ganzen Bildschirm füllen
- [x] Projektordner, Threads mit zwei Zeilen, Zustände, Karte am Zeiger, Menüs, Anheften, Zurückstellen, Erledigen, Seite der erledigten Threads. Die Karte sagt, wenn im Ordner inzwischen ein anderer Branch liegt, Terminals laufen, etwas fehlschlug oder ein Limit erreicht ist. Weggelassen: „Übergeben von …“, denn ein Thread merkt sich seine früheren Anbieter nicht, und mehrere Pull Requests in der Karte, denn die weiteren stehen unter „Verknüpftes“
- [x] Einen Thread aus der Seitenleiste oder der Palette in die Nachricht ziehen nennt ihn dort, mit allen markierten. In der Ansicht nach Projekten fragt er auf dem Ordner eines anderen Projekts, ob er dorthin soll
- [x] Threads in ein anderes Projekt verschieben, Projekte aus ihrem Menü anheften, das Letzte mit Strg+Z zurücknehmen
- [x] Threads ohne Projekt in ein Projekt umwandeln: Ihr Ordner wird zu dem des Projekts.
- [x] Ordner auf die Seitenleiste ziehen macht sie zu Projekten. Dateien, die auf einer Zeile abgelegt werden, kommen in die nächste Nachricht dieses Threads
- [x] Karte mit den Infos zum Thread, mit den Schritten von Git, auch während ein Agent arbeitet. Der Pull Request zeigt seine Checks in einer Liste und gibt Konflikte und Fehlgeschlagenes ins Eingabefeld. Bei wenig Höhe zeigt die Karte weniger. Weggelassen: die Sitzung eines Agenten von Hand trennen, denn Crucible beendet ruhende Sitzungen selbst
- [x] Den Branch eines Threads auch im eigenen Worktree wechseln, dorthin gehen, wo ein Branch schon ausgecheckt ist, und auf dem Branch eines Threads einen neuen beginnen
- [x] Die Suche in Nachrichten nutzt einen Index in der Datenbank und findet auch ohne Akzente. Was gelöscht wurde, gibt den Platz nach und nach frei
- [x] Die letzten zehn Suchen neben dem Suchfeld der Seitenleiste, und ein Kreuz zum Leeren
- [x] In der Seitenleiste umbenennen mit Doppelklick oder F2, Treffer der Suche mit den Pfeilen wählen, und ein Treffer in einer Nachricht öffnet die Suche im Thread mit den Wörtern. Ein anderer Filter vergisst, was markiert war, und beginnt oben. Nach dem Erledigen kommt der nächste Thread, nach dem letzten der erste
- [x] War die Verbindung zu einem Rechner weg, meldet das Fenster danach, welche Threads inzwischen fertig sind oder etwas wollen, außer wenn sie schon woanders gelesen wurden. Dass eine Verbindung fehlt, steht erst nach zwei Sekunden in der Seitenleiste und über dem Eingabefeld
- [x] Ruht der Zeiger kurz auf einer Zeile oder drückt sie, lädt der Verlauf schon vor dem Klick. Ändert sich die Reihenfolge von selbst, gleiten die Zeilen an ihren Platz, und eine halbe Sekunde lang tut ein Druck auf eine verschobene Zeile nichts. Wer den Knopf einer Zeile über andere zieht, erledigt, öffnet oder weckt alle dazwischen
- [x] Angefangene neue Threads stehen als eigene Zeilen über den Threads, mit Projekt und erster Zeile, und lassen sich verwerfen und zurückholen. „Neuer Thread“ lässt sie stehen und beginnt einen weiteren. Ein Thread, in dem etwas Ungesendetes steht, trägt einen Stift. Weggelassen: die Zeile für ein Terminal ohne Text, denn Terminals ohne Thread gehören hier zum Projekt.
- [x] Hinweis unten in der Seitenleiste, wenn ein Rechner zu wenig Arbeitsspeicher oder Platz hat oder überlastet ist. Unter Windows meldet er wie im Vorbild nur den Platz. Weggelassen: die größten Agenten darin und an ihren Threads, denn der Daemon misst nicht je Agent. Unter macOS färbt sich nur der Balken für den Arbeitsspeicher.
- [x] Rechte Seite mit Reitern, auch für jede Datei und jede Seite des Browsers, und Geschlossenes mit Strg+Umschalt+T wieder öffnen. Anders als im Vorbild gehören die Seiten des Browsers zum Projekt und nicht zum Thread: Es gibt einen Browser je Projekt, jeder Thread, der ihn zeigt, hat alle seine Seiten als Reiter, und wer eine schließt, schließt sie für alle. Der Reiter zeigt das Bild der Webseite. „Reiter stumm schalten“ fehlt, weil die Seiten hier nie Ton haben
- [x] Wer neu für einen Thread arbeitet und sein Pull Request öffnen sich neben dem Chat von selbst, wenn „Subagenten, Pull Requests und Änderungen proaktiv öffnen“ an ist. Ein Punkt am Tab zeigt, ob dort jemand arbeitet oder wartet. Was von Pull Requests bekannt ist und welche Fächer offen sind, bleibt über einen Neustart, und die Seite der erledigten Threads filtert danach
- [x] Teile einer Thread-Zeile anordnen, in den Einstellungen unter „Darstellung“
- [x] Weitere Wege, die noch fehlten: „Aufgeweckt“ mit einem Druck wegnehmen, sehen, dass der Rechner eines arbeitenden Threads gerade nicht erreichbar ist, den Browser gleich in einem Profil öffnen, einen Thread, der für diesen arbeitet, aus der Karte stoppen, und das Tempo eines Limits unter dem Zeiger. Weggelassen: Threads, die für einen auf einem anderen Rechner arbeiten, denn die Rechner kennen einander nicht
- [x] Blöcke der Karte mit den Thread-Details ziehen, und in den Einstellungen wählen, was sie zeigt

### 4. Chat

- [x] Zuerst ein Versuch: Eingabefeld mit Markdown und Chips in Rune. Davon hängt der Rest des Eingabefelds ab.
- [x] Verlauf: Nachrichten, Gedanken, Gruppen von Werkzeugen, geänderte Dateien, Plan, Tabellen, Formeln, Mermaid, Hinweiskästen, Bilder, Videos und Ton (Player in der Antwort, Kacheln für angehängte Videos)
- [x] Eingabefeld: `/`, `@`, `#`, `$`, Anhänge, Warteschlange, Steuern, abgelegte Entwürfe. Unter `@` stehen auch Threads, Rechner, Modelle und Projekte.
- [x] Wer einen Thread öffnet, schreibt sofort in seine Nachricht, oder in das Terminal, aus dem er ihn verlassen hat. Getipptes und Eingefügtes, das sonst niemand nimmt, landet am Ende der Nachricht, und wer ins Fenster zurückkommt, schreibt dort weiter
- [x] Die Tastatur bleibt, wo der Nutzer war: Schließt das Panel oder ein Terminal darin, geht sie zurück, und F6 führt in jedem Bereich zu dem Element, das sie dort zuletzt hatte. Jeder Thread behält, welche Änderungen er zeigt, andere beginnen mit der letzten Wahl. Wer ins Fenster zurückkommt, sieht die Änderungen neu gelesen, höchstens alle zehn Sekunden. Escape verlässt die Seiten der Pull Requests und Issues. Strg+B macht nur Markiertes fett, sonst schaltet es die Seitenleiste
- [x] Hängt ein Dokument an einer Nachricht (Word, Excel, PowerPoint, LibreOffice, EPUB, RTF), bekommt der Agent dazu eine Datei mit seinem Text, denn selbst liest er so etwas nicht. Notebooks sind schon Text, und bei Dateien mit Passwort bleibt es beim Namen
- [x] Bilder, die ein Werkzeug zurückgibt, stehen im geöffneten Schritt, etwa ein gelesenes Bild oder die Aufnahme einer Webseite. Das gilt für Claude Code, Codex und Agenten über ACP
- [x] Auswahl von Modell, Aufwand und Rechten, Auswahl von Rechner, Branch und Worktree
- [x] Unter der Maus nennt die Zeile „Kontext“ die genauen Zahlen und, bei Claude Code, ab wann er von selbst komprimiert. Lange Ausgaben von Befehlen lassen sich in der Höhe ziehen. Fragt Claude Code oder Codex einen Anbieter erneut, der nicht antwortet, steht das im Verlauf, mit Zahl, Grund und Wartezeit
- [x] Nach einem Absturz geht nichts verloren: Kann der Agent seine Sitzung nicht fortsetzen, beginnt eine neue mit dem, was gesagt wurde, und der Thread sagt es. Was er nicht mehr gelesen hat, steht wieder in der Warteschlange. Eine offene Frage lässt sich noch beantworten, und er erfährt, welche Arbeit im Hintergrund mit seiner Sitzung endete. Agenten, die ein abgestürzter Daemon zurückließ, beendet der nächste. Geprüft mit nachgestellten Agenten
- [x] Freigaben, Fragen, Subagenten, Seitenchats, Bearbeiten und Abzweigen, Suche im Thread
- [x] Ziele mit `/goal` bei Codex und Claude Code: Der Thread arbeitet weiter, bis das Ziel erreicht ist, und zeigt am Ende des Verlaufs, wie weit es ist. Ein Stopp hält das Ziel von Codex an, „Fortsetzen“ nimmt es wieder auf. Alle Turns für ein Ziel stehen als einer im Verlauf.
- [x] Nachrichten anderer Agenten und solche von Crucible selbst sind als solche zu erkennen, im Verlauf und in der Warteschlange. Lange Nachrichten des Nutzers sind gefaltet
- [x] „Details“ zu Hintergrundarbeit zeigt, was ein Befehl zuletzt geschrieben hat, auch bei Claude Code. Es schreibt das in eine Datei, die Crucible liest, solange das Fenster offen ist

Bewusst weggelassen:

- HEIC-Bilder anhängen: Keiner der Anbieter nimmt sie an, und Rune liest sie nur mit einer Bibliothek (`libheif`), die unter Windows und macOS niemand hat.
- „Stopp erzwingen“: Der Daemon beendet einen Agenten selbst, wenn er zehn Sekunden nach Stopp noch läuft.
- Spracheingabe und Vorlesen, `/feedback` von Codex.
- Lange Gespräche in Teilen laden: Ein Gespräch mit 300 Runden und 3600 Werkzeugaufrufen, zusammen 12 MB, liest der Daemon aus der Datenbank, schreibt es für das Fenster und liest es dort wieder ein, in zusammen rund 50 ms (Release-Build, ohne Übertragung und Zeichnen). Über SSH hängt es von der Leitung ab.
- „Copy request for admin“ bei einem Limit des ChatGPT-Workspace: Diese Limits meldet OpenAI nur Apps, die dort als Partner angemeldet sind. Crucible nutzt die Anmeldung von Codex.
- „Superseded attempt“ und „Cut off by a steer“: Eine Nachricht zum Umlenken kommt in die laufende Runde, es wird keine abgebrochen und neu begonnen.
- „Open composer to compact and send“: gehört zum eingeklappten Eingabefeld schmaler Bildschirme.
- „Attach the interrupted file again or remove it“: Crucible liest Dateien von der Platte und lädt nichts im Browser hoch. „Select at least one model“: Ein Modell bleibt immer gewählt.
- Threads auf verknüpften Rechnern und die Anfragen der Agenten dazu.
- Apps von MCP-Servern im Verlauf. Sie brauchen eine laufende Webseite, Seiten sind in Crucible Bilder.
- „Link zum Prompt kopieren“: Der Link führt auf eine Seite des Anbieters der Vorlage.
- Dateien aus einer Nachricht in andere Programme ziehen: Links im Text sind hier keine eigenen Elemente. Ihr Menü zeigt die Datei stattdessen im Explorer.
- Grenzen für abgelegte Entwürfe und Meldungen über Zwischenablage, Speicher und Hochladen im Browser. Crucible legt Entwürfe als Dateien ab und läuft nicht im Browser.

### 5. Code

- [x] Diffs mit Dateibaum, Kommentaren und Verwerfen. Weggelassen: der Diff eines einzelnen Werkzeugaufrufs neben dem Chat. Dort öffnet sich der Diff des ganzen Turns an derselben Datei.
- [x] Commit, Push, Pull Request, Repository veröffentlichen
- [x] Mehrere Repositories je Projekt: in den Einstellungen des Projekts hinzufügen, in den Infos zum Thread sehen, committen und pushen, ihre Änderungen und Commits rechts. Welche ein Thread geändert hat, steht aus den Datei-Werkzeugen des Agenten fest; was ein Befehl im Terminal ändert, zählt nicht, so ein Repository fügt man dort von Hand hinzu. Weggelassen: ein eigener Worktree je Repository für einen Thread und damit die Wahl des Standard-Branches je Repository (Crucible kennt einen Ordner je Thread), die Änderungen eines einzelnen Turns in den anderen Repositories (ein Turn merkt sich nur den Stand des eigenen), Verwerfen und Zurückholen dort, die Vergleichsbasis dort wählen, und dem Agenten die weiteren Ordner mitgeben.
- [x] Einen Pull Request über Nummer, Adresse oder Befehl aus der Branch-Auswahl eines neuen Threads holen, im Projekt oder in einem eigenen Worktree. Nach dem Klonen sagt ein Hinweis, wie es ausging, mit „Erneut versuchen“ und „Projekt öffnen“. Weggelassen: „Projekt entfernen“ an diesem Hinweis, denn das Projekt entsteht hier erst mit dem fertigen Klon, und die Warnung, dass der neueste Commit nicht bestätigt ist
- [x] Dateien mit Editor und Vorschau, Terminal unten und rechts, Projektaktionen, auch für alle Projekte. Die Suche in allen Dateien achtet auf Wunsch auf Groß- und Kleinschreibung, auf ganze Wörter oder nimmt einen regulären Ausdruck. Sie steht wie bisher im Reiter der Dateien und nicht in einem eigenen Dialog, denn dort bleiben die Treffer neben der Datei stehen. Aktionen, die das Repository in `.crucible/actions.json` vorschlägt, bietet die Seite des Projekts und die Karte des Threads zum Übernehmen an, und eine Datei, die sich nicht lesen lässt, meldet die Seite. Anders als im Vorbild öffnet sich beim Übernehmen erst der Dialog mit dem ganzen Befehl und allem, was von selbst liefe. Bis du ihn speicherst, läuft nichts davon, und Kürzel aus der Datei gelten nicht. Weggelassen: die Dateien, die andere Programme dafür haben
- [x] Lässt sich die Liste der Dateien nicht laden, steht der Grund darüber, und ein Klick versucht es noch einmal; eine ältere Liste bleibt stehen. Eine Datei, die sich nicht lesen lässt, nennt den versuchten Pfad und den Ordner, beides zum Markieren
- [x] SVG, AVIF, BMP und ICO als Bild, SVG auch als Quelltext und mit seiner Schrift. AVIF braucht unter Linux die Bibliothek libdav1d oder libheif und unter Windows die AV1-Erweiterung oder eine der beiden
- [x] Markdown-Dateien, wie sie sich lesen: Bilder und Links gelten ab dem Ordner der Datei, Links öffnen Dateien daneben, ein Häkchen in einer Liste landet in der Datei, und was zwischen `---` darüber steht, ist ausgeblendet. Weggelassen: Bilder aus dem Netz, denn Crucible lädt von sich aus nichts von fremden Servern, und Sprünge innerhalb des Textes
- [x] Bilder in der Dateiansicht und im ganzen Fenster lassen sich mit zwei Fingern oder mit Strg und dem Mausrad vergrößern. Was unter dem Zeiger liegt, bleibt dort
- [x] Filme füllen auf Wunsch den ganzen Bildschirm, Escape führt zurück. Filme und Ton spielen halb bis doppelt so schnell; jeder Druck auf die Geschwindigkeit nimmt die nächste
- [x] Vorschau für Bilder, Tabellen, Markdown, Ton, Video, Schriften, Notebooks, PDF und HTML. PDF zeichnet das System, also Windows und macOS; unter Linux öffnet es ein anderes Programm. HTML ist ein Bild der Seite, mit einem Knopf zum Browser rechts. Von Notebooks sieht man nur gespeicherte Ausgaben, von HTML-Ausgaben den Text. Weggelassen: Office, EPUB, RTF, OpenDocument, Archive und Disk-Images von macOS, SQLite, TIFF und HEIF, denn jedes braucht eine große neue Abhängigkeit, und das Öffnen im eigenen Programm liegt daneben; Suche, Kennwort und Links bei PDF, denn das System gibt dafür unter Windows nichts her; eine Ansicht für sehr große Texte, die Datei sagt stattdessen, dass sie zu groß ist
- [x] Dateien und Ordner aus dem Baum in die Nachricht ziehen, als Erwähnung an ihrem Ende. Im Diff legt „Zitieren“ beim Kommentar die Zeilen gleich in die Nachricht, auch ohne Text; was dort schon steht, kommt dahinter
- [x] Zeilen einer Datei zitieren: Wer etwas markiert, bekommt daneben „Zitieren“. Im Eingabefeld steht der Auszug mit Datei und Zeilen, in der Nachricht als Karte mit farbigem Code, die zur Stelle führt (in der Vorlage öffnet sie den Auszug in einem Fenster). Weggelassen: „Kommentieren“ an derselben Stelle, denn der Editor von Rune kann zwischen seinen Zeilen nichts zeigen; zitieren und daneben schreiben sagt dem Agenten dasselbe. In gerendertem Markdown sucht Strg+F im Quelltext
- [x] Texte der Vorbilder für Diffs, Dateien, Terminal, Git und Branches durchgegangen. Unter anderem Namen da: der Diff eines einzelnen Werkzeugs (im geöffneten Schritt des Chats), ausgeblendete Testdateien, Zeilenumbruch und die meisten Meldungen von Git. Weggelassen: „{n} von {m} Refs“ (die Suche findet den Rest), Meldungen zu fehlenden Rechten einer Verbindung und zum Browser als Fenster der App, denn beides gibt es hier nicht; „In neuem Tab öffnen“ im Dateibaum, denn hier hat jede Datei ihren eigenen Tab; „Nur oberste Ebene“ und eigene Worktrees für weitere Repositories eines Projekts, denn ein Thread hat hier einen Worktree; Adresse kopieren und Speichern bei Bildern aus dem Web, denn Antworten laden keine

### 6. Pull Requests, Issues, Nutzung

- [x] Pull Requests aller Projekte auf einer Seite, mit Suche, Filtern, gespeicherten Ansichten, Links aus Gesprächen und Schnellaktionen mit Shift, auch über mehrere Zeilen gezogen. Jeder steht in einer Zeile, in Gruppen, die sich einklappen lassen: von mir, wartet auf mein Review, andere. Die Labels stehen nur auf seiner Seite. Bilder der Leute, und in Kommentaren zu Pull Requests werden `@` und `#` ergänzt. Verfasser und Labels sucht der Filter auch auf dem Server (Azure DevOps kann das nicht). Worauf der Zeiger oder die Tastatur kurz ruht, wird schon geholt, und was zuletzt offen war, steht beim nächsten Öffnen sofort da, bei Issues genauso
- [x] Ein Pull Request neben der Liste, mit Übersicht, Verlauf, Code, Checks samt Logs und „Beheben“ und den Artefakten auf github.com (offen: Artefakte in HTML gezeigt statt als Quelltext). Ab 672 Punkten Breite stehen Status, Reviewer, Checks, Branch, geänderte Dateien und Labels rechts neben dem Gespräch, sonst darüber. Beim Issue ist es genauso. Unveränderte Zeilen um eine Änderung lassen sich aufklappen, die Datei dafür holt die App erst auf Druck. Weggelassen: Stapel von Pull Requests, denn kein Vergleichsbild zeigt einen.
- [x] Review-Leitfäden (Beta): Ein Coding-Agent liest den Pull Request in einem eigenen Checkout, ohne etwas ändern zu können, und schreibt einen Rundgang mit Halten, Auszügen, Notizen und Fragen. An- und abschalten, Modell und Anweisungen stehen in den Einstellungen unter Versionskontrolle. Claude Code und Codex können sie schreiben. Modell und Anweisungen gibt es auch je Projekt. Verdeckte Zeilen um einen Auszug lassen sich aufklappen. Ein veralteter Leitfaden zeigt den Code, wie er jetzt ist. Wie weit man war, vergisst die Vorlage beim Neustart auch, deshalb bleibt es dabei. Agenten können die Leitfäden ihres Projekts lesen und, wo du sie eingeschaltet hast, bis zu 20 auf einmal schreiben lassen. Offen: gestapelte Pull Requests im Auftrag.
- [x] Issues aller Projekte auf einer Seite, eines neben der Liste, mit Anlegen und „Daran arbeiten“. Threads lassen sich mit Issues und Pull Requests verknüpfen, auch von ihrem Agenten. Weggelassen: mehrere Herkünfte für ein Projekt. Projekt und Nummer benennen in Crucible überall ein Issue, bei mehreren Trackern wäre das nicht mehr eindeutig.
- [x] Beide Listen, ein Pull Request und ein Issue auch als Reiter rechts neben dem Chat, dazu „Verknüpftes“, die Pull Requests und Issues, die zu einem Thread gehören und in seiner Zeile stehen. Verknüpfen geht auch aus dem Menü eines Links im Chat
- [x] Nutzung mit Kosten, Tokens und Limits, dazu eigene Preise für Modelle und eine öffentliche Liste für Modelle, die neuer sind als Crucible. Gelesen werden auch die Verläufe von Grok Build. Kosten auch nach Geschwindigkeit, mit dem Aufpreis für schnelle Antworten. Für Anfragen in Crucible zählt die Geschwindigkeit, auf die ihr Thread gestellt war. Reset-Guthaben von Codex stehen bei den Limits und lassen sich dort nach einer Rückfrage einlösen. Weggelassen: Reset-Guthaben von Claude, denn danach müsste Crucible mit der Anmeldung von Claude Code selbst fragen ([0009](entscheidungen/0009-vorbilder.md))
- [x] „Usage providers“: Server, die sagen, was von Kontingenten übrig ist, unten auf der Seite „Anbieter“ und bei den Limits. Weggelassen: Hubs von CLIProxyAPI, denn sie arbeiten mit den Zugangsdaten der Anbieter, und Crucible fragt nach [0009](entscheidungen/0009-vorbilder.md) nur deren eigene Programme. Ebenfalls weggelassen: eine Quelle aus- statt wegschalten. Das Token kann aus 1Password kommen.

### 7. Einstellungen und Bedienung

- [x] Seiten der Einstellungen: Allgemein, Darstellung, Chat, Diffs und Pull Requests, Tastenkürzel, Tools, Threads, Projekte, Versionsverwaltung, Worktrees, Archiv, Umgebungen, Fernzugriff, Maschinen. Threads, Versionsverwaltung und Worktrees auch je Projekt.
- [x] Die Seiten Anbieter, Browser und Info. Jede Einstellung aus der Suche der Vorlagen gibt es, außer denen für Teile, die [bewusst fehlen](#umfang), wie Geräte, Sprache, SnapShots und Automationen.
- [x] Die Suche der Einstellungen findet auch andere Wörter für dieselbe Sache, deutsch und englisch, und ganze Seiten. Ein Treffer bekommt die Tastatur und leuchtet einmal auf. „Standardeinstellungen wiederherstellen“ nennt vorher jede geänderte Einstellung und setzt auch zurück, was die Daemons sich merken. Ausgenommen sind Fristen zum Aufräumen von Ordnern und Threads.
- [x] Hintergrundaktivität: wie oft Git nachsieht und was bei Akkubetrieb ruht (weggelassen: eigene Abstände für das Nachsehen beim Strom, Pause bei stromsparenden Clients)
- [x] Gehaltene Tasten lösen ein Tastenkürzel nur einmal aus, außer beim Weitergehen und Vergrößern. Was ein Kürzel kopiert hat, sagt eine kurze Meldung
- [x] Frei belegbare Tastenkürzel mit den Befehlen für Bereiche des Fensters, Rechner, Modelle und Browserseiten. Mit eigenen Tasten für „Letzte Threads“ erscheint die Liste der zuletzt benutzten Threads, solange du Strg hältst; wie im Vorbild sind keine vorgegeben. Ohne: Diktieren (keine Spracheingabe) und eigene Befehle je Skript (Aktionen haben ihre Tasten selbst).
- [x] Befehlspalette mit Unterlisten, Suche über alles und in Nachrichten, Projekt hinzufügen und Datei öffnen. „Verweis kopieren“ nimmt, was neben dem Chat steht: Seite, Pull Request, Issue, Datei, Ordner oder Commit. Welche Befehle fehlen, steht [unten](#was-in-der-palette-und-beim-ersten-start-fehlt).
- [x] Worktrees gehen nur weg, wenn dabei nichts verloren geht. Neue Dateien zählen auch, wenn Git sie laut Einstellung nicht zeigen soll oder ihr Pfad für Windows sehr lang ist, und ein eigenes Repository in einem ignorierten Ordner hält den Worktree, solange kein Server alles daraus hat. Der Ordner verschwindet ganz oder gar nicht, und Verknüpfungen darin werden entfernt, ohne ihr Ziel zu leeren. Fehlt der Branch eines Threads hier, geht es auf dem Stand weiter, der zuletzt gepusht wurde.
- [x] Der Stand der Dateien vor und nach jeder Runde wird auch in einem Projekt ohne ersten Commit gesichert und schließt ausgecheckte Submodule ein: ihre Änderungen stehen in der Runde und lassen sich verwerfen und zurücksetzen. Er übersteht einen Stromausfall und ist ganz oder gar nicht da. Eine Nachricht wartet höchstens zehn Sekunden darauf. Reicht das nicht, beginnt die Runde ohne, der Verlauf sagt es, und Git liest die Dateien im Hintergrund zu Ende, damit es beim nächsten Mal schneller geht. Was nur ein Branch-Wechsel, Pull, Merge oder Rebase mitgebracht hat, zählt nicht als Änderung der Runde. Git-Aufrufe, die hängen, enden nach zehn Minuten, beim Holen von Dateien nach zwei Stunden. Commit und Push haben keine Grenze, denn auf die Hooks wartet man sichtbar. Weggelassen: Submodule in einem Worktree, der bei einer früheren Nachricht abzweigt, denn sie sind dort noch nicht ausgecheckt; ein Ordner je Stand, in dem neue Objekte erst liegen, denn ohne die Referenz am Ende stören sie nicht.
- [x] Die Seite eines Projekts: Name, Symbol aus einer Bilddatei des Projekts, eigene Aktionen statt der Standardaktionen, eigene Namen für Branches, die Befehle für Worktrees mit Genehmigung. Weggelassen: eigene Befehle, die einen Worktree anlegen und entfernen. Crucible legt Worktrees mit Git an, damit es weiß, wo sie liegen, und keinen mit ungesicherter Arbeit löscht. Was danach und davor laufen soll, steht in `.crucible/worktree.json`. Bei Projekten auf anderen Rechnern fehlt die Wahl einer Bilddatei, denn dieses Fenster kann sie nicht zeichnen.
- [x] Benachrichtigungen, auch nur dann, wenn ein Thread dich braucht
- [x] Erster Start mit Agenten, gefundenen Projekten und ihren Gesprächen aus Claude Code und Codex. Andere Verläufe liest auch die Vorlage nicht

#### Was in der Palette und beim ersten Start fehlt

| Befehl oder Schritt der Vorlage | Warum er fehlt |
|---|---|
| Link zu einem Prompt kopieren | Crucible müsste sich im System für eigene Links anmelden und einen Link an das Fenster geben, das schon offen ist. Ein Link von außen füllt dann ein Eingabefeld, dafür braucht es eine Rückfrage. Das lohnt erst, wenn Crucible verteilt wird. |
| Mit einem Gast teilen | braucht die Cloud von T3 |
| WSL-Ordner öffnen | Crucible behandelt WSL als eigenen Rechner |
| Eigene Oberfläche laden | gehört zur Web-Oberfläche der Vorlage |
| T3 Code in einer anderen App benutzen (MCP) | braucht eine Adresse, unter der der Daemon zu erreichen ist, und er öffnet keinen Port. DevBench hat den Befehl nicht |
| Ein Problem von einem Agenten untersuchen und melden lassen | gilt nur Fehlern von T3 Code selbst: Der Befehl holt dessen Quelltext und dessen Anleitung. DevBench hat ihn nicht |
| Repositories bei GitHub und anderen auflisten | auch die Vorlage listet keine, sie schlägt nur den geschriebenen Namen nach. Crucible fragt dafür mit Git den Server, bevor es nach dem Ordner fragt. |
| Erster Start: Karte zum Einrichten von Codex | sie wählt zwischen einem Codex, das die Vorlage selbst mitbringt und verwaltet, und dem installierten. Crucible nimmt immer das installierte |
| Erster Start: Zeile für den Befehl im Terminal, Telefon koppeln, Hinweis auf eine abgebrochene Suche | der Befehl liegt den Paketen bei, ein Telefon gehört nicht dazu, und die Suche nach Projekten bricht hier nicht ab |
| Erster Start: Anmeldung beim Hersteller der Vorlage, Schritte zum Einrichten je Agent mit eigener Anmeldeseite | ein Konto bei uns gibt es nicht. Installieren und anmelden öffnen dieselben Dialoge wie die Seite „Anbieter“. |
| Meldungen, dass eine Verbindung etwas nicht darf (Ordner ansehen, Projekte anlegen, Terminals, Agenten) | wer mit dem Daemon verbunden ist, darf hier alles |

### 8. Anbieter

- [x] OpenCode ab Version 2 über HTTP: Fragen, Abzweigen, Steuern und Aufwand je Modell. Version 1 läuft weiter über ACP und kann das nicht.
- [x] `crates/acp` für beliebige Agenten über ACP, darauf fx und Kiro. Beide sind nur mit aufgezeichneten Sitzungen geprüft, nicht mit dem echten Programm.
- [x] Agenten aus der ACP-Registry und eigene, die der Nutzer mit Befehl oder ID einträgt, im Dialog mit drei Schritten. Crucible lädt das Programm, vergleicht seine Prüfsumme, wo die Registry eine nennt, und legt es in den eigenen Datenordner. Geprüft nur mit nachgestellten Archiven und Agenten. Es fehlen die Symbole der Agenten aus dem Netz, das Aktualisieren von selbst und Variablen schon im Dialog.
- [x] Sitzungen, die ein solcher Agent selbst aufbewahrt: je Projekt auflisten, als Thread übernehmen und dort löschen, dazu Abmelden über das Protokoll. Das steht nur da, wo der Agent es anbietet. Wiederholt er beim Laden nicht, was gesagt wurde, sagt der Thread das. Geprüft nur mit einem nachgestellten Agenten.
- [x] Antigravity über `agy acp`, nur gegen nachgestellte Nachrichten geprüft. Meldet es einen Fehler des Servers, steht er wie bei ihm selbst als Antwort im Chat: Die Ursache liegt nur in seiner eigenen Datenbank.
- [x] Pi über seinen RPC-Modus. Rückfragen vor Werkzeugen und die Werkzeuge von Crucible bringt eine kleine Erweiterung mit, die Crucible beim Start mitgibt. Geprüft mit aufgezeichneten Sitzungen und die Erweiterung in Node, nicht mit dem echten Programm.
- [x] Muse Code über `muse serve`, geprüft mit vier aufgezeichneten Sitzungen, nicht mit dem echten Programm. Abzweigen kann es nicht.
- [x] Grok Build über ACP mit dem CLI `grok` von xAI, nur gegen nachgestellte Nachrichten geprüft. T3 Code nutzt inzwischen das SDK von Cursor, ein geschlossenes Paket für Node, und damit den Zugang von Cursor. Das bleibt weg. Wer nur einen Zugang von Cursor hat, bräuchte dessen eigenes CLI, das auch ACP spricht (`cursor-agent acp`).
- [x] Claude Code und Codex nennen ihre Modelle und Grenzen schon vor dem ersten Thread. Aufwand je Modell, Tempo, Nachdenken aus und großer Kontext, soweit das Modell es anbietet.
- [x] Lange Unterhaltungen mit Claude, die ruhten, werden vor der nächsten Nachricht zusammengefasst, auf Wunsch schon kurz bevor der Anbieter sie vergisst. Weggelassen: eine eigene Einstellung je Konto.
- [x] Werkzeuge von Crucible in einem Projekt für immer erlauben, wo Codex danach fragt, und das auf der Seite „Tools“ einzeln oder ganz widerrufen. Bei Claude Code bestimmen weiter dessen eigene Regeln.
- [x] Claude Code und Codex nennen sich nicht mehr als Autor in Commits und Pull Requests, solange „Agenten-Credits beim Mergen entfernen“ für das Projekt an ist. Claude Code schaltet es über die Einstellungen der Sitzung ab. Codex hat keine Einstellung dagegen und bekommt es gesagt, neben den eigenen Anweisungen des Nutzers. Dateien des Nutzers ändert Crucible dafür nicht.
- [x] Agenten erfahren in wenigen Sätzen, dass sie in Crucible laufen: was der Chat zeigt, wie sie Dateien des Projekts verlinken, dass sie Pull Requests und Issues mit dem Thread verknüpfen und dass sie in Commits nicht genannt werden wollen. Claude Code hängt es an seine Anweisungen an, Codex bekommt es neben der Nachricht, OpenCode 2, Pi und Antigravity auf ihrem eigenen Weg, die anderen über Crucibles MCP-Server. Eigene Anweisungen des Nutzers bleiben immer erhalten.
- [x] Agenten lesen andere Threads ihres Projekts seitenweise, auf Wunsch mit Werkzeugen und Gedanken, suchen in ihnen und warten auf ihr Ende. Aufgaben geben sie mit Konto, Modell, Denkaufwand und Modus weiter, aber nie mit mehr Rechten, als ihr eigener Thread hat. Schreibt ein Agent einem Thread, der mehr darf als er, wirst du vorher gefragt. Weggelassen: Rollen (die Art der Aufgabe wählt das Modell), ein Planmodus und weitere Modelloptionen beim Start einer Aufgabe.
- [x] Agenten starten neue Threads, benennen sie um, heften sie an, stellen sie zurück, erledigen, archivieren und stoppen sie, wechseln ihr Modell, zweigen sie ab, führen sie zurück und ändern die Warteschlange. Bei Threads, die weder ihr eigener noch ihre Aufgabe sind, wirst du immer gefragt, ebenso vor jedem neuen Thread, jedem Modellwechsel und jeder Änderung an einer Warteschlange. Den Modus eines Threads ändert kein Agent.
- [x] Agenten öffnen, ändern, prüfen und mergen Pull Requests, beantworten und erledigen Diskussionen, lassen Checks neu laufen und beobachten den Pull Request ihres Branches. Issues legen sie mit Labels und Zuständigen an, ändern, schließen und öffnen sie wieder. Alles nur, wenn „Issues und Pull Requests ändern“ an ist, und vor jedem Schritt, den andere sehen, wirst du gefragt. Prüfen und Mergen verlangen den Commit, den der Agent gelesen hat. Weggelassen: gestapelte Pull Requests auf einmal mergen, private Pull Requests und Listen Seite für Seite (eine Liste gibt bis zu 100 auf einmal). Ein Issue entsteht immer dort, wo das Projekt seine Issues hat.
- [x] Agenten listen, legen an, klonen, benennen um, archivieren und entfernen Projekte. Vor jeder Änderung wirst du gefragt, und einem neuen Projekt musst du selbst vertrauen. Weggelassen: weitere Einstellungen eines Projekts, die nur du änderst.
- [x] Agenten bringen ihren Thread am Ende ihres Zugs in einen eigenen Worktree oder zurück und machen dort von selbst weiter, wenn sie sich das notieren.
- [x] Agenten schicken einander Dateien aus ihrem Ordner, zeigen dir mitten im Zug eine Nachricht Wort für Wort und richten MCP-Server für ihr Projekt ein. Das Letzte ist aus, bis du es einschaltest, geht nur aus Threads mit Vollzugriff und fragt dich jedes Mal. Weggelassen: MCP-Server für alle Projekte und die Anmeldung bei einem, das bleibt in den Einstellungen.
- [x] Rückfragen von MCP-Servern bei Claude Code und Codex, als Fragen oder als Freigabe. Eine Seite, die der Nutzer öffnen soll, lehnt Crucible noch ab.
- [x] Schickst du Claude Code eine Nachricht, während ein langer Befehl oder ein Subagent läuft, geht der nach drei Sekunden in den Hintergrund, und Claude liest sie.
- [x] Kurze Texte schreibt ein günstiges Modell im Hintergrund: Claude Code, Codex und OpenCode 2 ohne Werkzeuge und ohne Unterhaltung zu hinterlassen. So entstehen Titel von Threads (auch aus bis zu zwei Issues oder Pull Requests des Projekts, deren Adresse in der Nachricht steht), Branch-Namen neuer Worktrees, Commits und Pull Requests; Modell, Anweisungen und Stil stehen in den Einstellungen. Auch ein Dienst mit eigenem Schlüssel kann sie schreiben, der wie OpenAI oder Anthropic antwortet (OpenRouter, Ollama), geprüft gegen einen nachgestellten Server. Modell, Anweisungen, Stil und wie Branches heißen kann jedes Projekt für sich festlegen. Ob es Leitfäden gibt, gilt wie im Vorbild für alle.
- [x] Die Seite „Tools“: MCP-Server für alle Agenten einrichten, ändern und ausschalten, mit Umgebungsvariablen oder Headern, deren geheime Werte der Daemon nicht zurückgibt, und Server aus den Konfigurationen von Claude, Codex, Kiro, Antigravity und fx übernehmen. Bei Servern über HTTP meldet Crucible selbst mit OAuth an und ab, auch mit einem Client, den der Nutzer registriert hat. Das Token geht beim Öffnen einer Sitzung mit; wird es erneuert, öffnet die nächste Nachricht sie neu. Was bei einem Agenten nicht startet oder eine Anmeldung braucht, steht oben unter „Erfordert Aufmerksamkeit“, sobald eine Sitzung es gemeldet hat. Einen Server aus den eigenen Konfigurationen lässt Crucible auf Wunsch bei allen Agenten weg und schaltet ihn dort auch wieder ein; das geht bei Claude, Codex und OpenCode, bei Codex nicht mit einem Punkt im Namen. Es fehlt Grok Build.
- [x] Für einzelne Besitzer und Repositorys auf GitHub ein anderes Konto als für den Rest des Servers, in den Einstellungen für alle Projekte oder für eines. Andere Dienste kennen ein Konto je Server.
- [x] CLIs aus der App installieren, anmelden und aktualisieren, auf der Seite „Anbieter“ der Einstellungen. Crucible zeigt den Befehl vorher und fragt. Auf Wunsch aktualisiert der Daemon sie auch von selbst, solange kein Agent arbeitet. Eigene Modelle, ihre Reihenfolge, Favoriten und ausgeblendete Modelle merkt sich der Daemon je Konto, sodass sie in jedem Fenster gleich sind. Ein Codex-Konto kann mit einem Schatten-Home nur seine Anmeldung getrennt halten und alles andere mit einem anderen Ordner teilen. Ein Projekt kann andere Konten benutzen als die übrigen. Jedes Konto kann eine eigene Akzentfarbe haben, die auch an seinen Threads und in den Balken der Nutzung steht. Die Seite sagt, auf welchem Rechner ein Anbieter läuft und ob sein Programm da ist. Fragt Claude Code einen anderen Server als den von Anthropic, steht dort dessen Name, nie der Schlüssel. Es fehlt noch die Wahl, womit man sich anmeldet (Abo oder API-Schlüssel). Seine Mailadresse ist bis zu einem Klick verschleiert, und Claude Code, Codex und Kiro lassen sich auch wieder abmelden.
- [x] GitLab über `glab`, auch auf eigenen Servern: Merge Requests, Issues, Pipelines und Releases. Nur gegen ein nachgestelltes `glab` geprüft. Es fehlen der Posteingang und die Notizen für ein Release, Entwürfe und Vorabversionen kennt GitLab nicht.
- [x] Azure DevOps mit der Anmeldung von `az` oder dem Schlüssel in `AZURE_DEVOPS_EXT_PAT`: Pull Requests mit den Regeln des Zielbranches, Work Items als Issues, Builds. Geprüft gegen einen nachgestellten Server, Builds und Work-Item-Arten auch an öffentlichen Projekten. Releases gibt es dort nicht, der Server im eigenen Haus fehlt.
- [x] 1Password: geheime Variablen eines Anbieters, die Schlüssel der Dienste für kurze Texte, die Passwörter für die Bildschirme von Maschinen und die Tokens der Versionsverwaltung und der „Usage providers“ liest der Daemon über `op`, statt sie zu speichern. Geprüft nur gegen einen Ersatz für `op`. Weggelassen: die Werte von MCP-Servern, denn aus 1Password liest sie auch das Vorbild nicht. Bei Maschinen, die ein anderer Rechner verwaltet, fehlt die Wahl, weil das Fenster dessen Konten nicht kennt.
- [x] Hinweise zu Anbietern im Chat: Über der Unterhaltung steht, wenn der Agent des Threads fehlt, abgemeldet ist oder nicht startet, mit dem Weg zu seiner Einrichtung. Braucht ein MCP-Server eine Anmeldung, sagt es der Thread und meldet dich von dort an. Das Pluszeichen der Modellauswahl öffnet gleich den Dialog für einen neuen Anbieter. Fehlt einer Installation ein Teil, bietet Crucible an, sie neu zu installieren.
- [x] Eingefügte Schlüssel: Erkennt das Eingabefeld einen API-Schlüssel, wartet er unter der Nachricht, statt im Text zu stehen. Gesichert liegt er 24 Stunden in einer Datei, die nur der Nutzer lesen kann, auf dem Rechner, auf dem der Agent läuft, und in der Nachricht steht nur ihr Pfad. Mit `/secret` oder über die Büroklammer kommt einer auch absichtlich dazu, getippt oder aus 1Password. Bis er gesichert ist, steht er nur im Speicher: Wird das Fenster vorher geschlossen, ist er weg. Es fehlt das Feld der Seitenchats.
- [x] Bittet ein Agent um ein Passwort oder einen Schlüssel, erscheint eine Karte in der Unterhaltung, mit einem Feld je Wert und bei einem einzelnen auch mit 1Password als Quelle. Der Agent bekommt nur den Pfad einer Datei, die seine Befehle 24 Stunden lang lesen können. Beim Einfügen ins Nachrichtenfeld landet ein Schlüssel gleich in der wartenden Karte. Nach zehn Minuten ohne Antwort endet die Anfrage.

Bei den Anbietern weggelassen:

| Teil der Vorlage | Warum er fehlt |
|---|---|
| „Continue with ChatGPT“, die Wahl eines ChatGPT-Kontos, „Manage usage“ und „Copy request for admin“ am Limit eines Workspace | Das ist eine Anmeldung für Partner von OpenAI: Die App ist dort selbst als Client eingetragen, und nur für so angemeldete Nutzer meldet OpenAI diese Limits. Crucible ist nicht eingetragen. Codex meldet sich mit seinem eigenen Zugang an. |
| Codex und Antigravity als eigene Kopie der App | Crucible installiert und aktualisiert das normale CLI, das auch im Terminal gilt. |
| Warnung vor Versionen, die als kaputt oder zu alt bekannt sind | Dafür müsste jemand laufend eine Liste im Netz pflegen. Crucible sagt nur, wenn eine Version neuer oder älter ist als die geprüfte. |
| Anmeldeart, Google-Projekt und Gemini-Schlüssel für Antigravity, Anmeldelink kopieren und Code einfügen | Die Anmeldung läuft im Terminal des Programms, das danach selbst fragt. Schlüssel gehen als Variablen des Anbieters. |
| Adresse und Passwort eines laufenden OpenCode-Servers | Crucible startet den Server selbst, weil Rechte und Werkzeuge eines Threads beim Start mitgehen. |
| Modellanbieter eines ACP-Agenten umstellen (`providers/list`, `providers/set`) | Dieser Teil von ACP ist als Entwurf gekennzeichnet und kann sich jederzeit ändern. Adresse und Schlüssel gehen als Variablen des Anbieters. |
| Eigene Optionen an eigenen Modellen | Crucible kennt Aufwand, Tempo, Nachdenken und Kontext, andere Optionen könnte es an kein CLI weitergeben. |

Nicht gewollt und deshalb wieder ausgebaut: Bitbucket, Forgejo und Gitea sowie Issues aus Linear und Jira. Die Seite „Issues“ zeigt, was bei GitHub, GitLab und Azure DevOps steht.

Ebenfalls nicht gewollt: die Nutzung von Pi, Muse, OpenCode und Antigravity außerhalb von Crucible.

### 9. Maschinen, Browser, Updates

- [x] Umgebungen als Karte und Liste mit eigenem Namen und Symbol, zum Ausschalten, und die Seite „Fernzugriff“. Weggelassen, weil der Daemon keinen Port öffnet und keinen anderen Daemon kennt: Netzwerkzugriff, Tailscale, Links zum Koppeln, autorisierte Clients, die MCP-Adresse und Verknüpfungen zwischen Rechnern. Einen älteren Daemon auf einem anderen Rechner aktualisiert Crucible über SSH, einzeln oder alle zusammen. Sobald ein Agent oder ein anderer Rechner alt ist, aktualisiert der Knopf unten in der Seitenleiste alles zusammen. Der Dialog davor nennt je Rechner, was neu wird, was übersprungen wird und welche Threads und Terminals abbrechen. Anders als dort startet Crucible vor den anderen Rechnern neu, denn deren Daemon kommt mit der App und wird danach übertragen. Einen Agenten, mit dem gerade ein Thread arbeitet, lässt er aus. Es fehlt der Hinweis über dem Eingabefeld, denn er führt nur zu denselben Knöpfen. Auch weggelassen: mehrere Rechner auf der Karte zugleich wählen, denn außer dem Aktualisieren gäbe es mit ihnen nichts zu tun, und wann ein Rechner zuletzt erreichbar war, denn in seiner Zeile steht, warum er es gerade nicht ist, und auf der Karte ab dreizehn Rechnern die abgeschalteten und nicht erreichbaren zusammenzufalten, denn dafür gibt es die Liste. Den Port eines Servers, der auf einem anderen Rechner nur dort erreichbar ist, leitet Crucible über SSH hierher weiter, wenn man es will: aus der Karte des Threads, aus der Palette, oder wenn man eine solche Adresse im eigenen Browser öffnet. Er ist dann nur auf diesem Rechner erreichbar und endet mit einem Klick, mit dem Trennen des Rechners und mit der App. Geprüft gegen ein nachgestelltes `ssh`. Weggelassen: der Schalter für den Tunnel in den Einstellungen, denn ohne Klick entsteht keiner, und dass nur Programme desselben Nutzers ihn benutzen dürfen, denn auch ein Port von `ssh -L` steht allen Nutzern dieses Rechners offen.
- [x] Antwortet ein Rechner nicht, zeigt seine Zeile, woran es liegt, was du versuchen kannst, und eine Diagnose zum Kopieren. Anders als im Vorbild zählt sie nicht herunter, wann der nächste Versuch kommt. Weggelassen: mehrere Wege zu einem Rechner mit einer Reihenfolge, denn der eine führt über SSH, und andere Adressen und Umwege stehen in `~/.ssh/config`; die Abfrage von Passwort oder Bestätigungscode für SSH, denn Crucible fragt nie danach und meldet sich nur mit Schlüsseln an; und das Abschalten des eigenen Rechners, denn der Daemon hier hält auch die Einstellungen, die für alle Rechner gelten.
- [x] Neue Threads in Projekten, die es auf mehreren Rechnern gibt, starten auf dem mit dem meisten Platz, wenn du es einschaltest. Entschieden wird beim Öffnen des Threads, nicht noch einmal beim Senden. Weggelassen: Pull Requests über die Anmeldung eines anderen Rechners lesen. Jeder Rechner fragt nur mit seiner eigenen.
- [x] Die Seitenleiste zeigt auf Wunsch nur bestimmte Rechner, unten im Filter der Projekte. Dort lassen sich Projekte auch anheften und einstellen, und ein Zeichen sagt, auf welchen Rechnern sie liegen.
- [x] Dasselbe Repository auf mehreren Rechnern oder in mehreren Ordnern ist ein Projekt: ein Ordner in der Seitenleiste, ein Eintrag im Filter, in der Projektwahl und in der Befehlspalette. Unter dem Eingabefeld wählst du den Rechner. Abschalten geht für alle oder je Checkout auf der Seite des Projekts. Von dort kommt ein Projekt auch auf einen weiteren Rechner: Der klont es, und die Dateien, die Git ignoriert und du ausgewählt hast, gehen mit. Die weiteren Repositories des Projekts klont er danach, wenn du sie nicht abwählst. Ihre ignorierten Dateien bleiben hier, denn gezeigt und bestätigt werden nur die des Projekts selbst. In den Einstellungen steht weiter jeder Checkout für sich, weil Crucible Einstellungen je Projekt speichert, und auch entfernt wird jeder für sich, in seiner Zeile oder unten auf seiner Seite. Crucible fragt vorher und nennt Ordner und Rechner. Anders als im Vorbild müssen seine Threads dafür archiviert sein, denn mit einem Projekt löscht Crucible keine.
- [x] Einen Thread an einen anderen Rechner übergeben, auch während der Agent arbeitet: Dann geht er, wenn der Turn endet, außer du schreibst vorher noch etwas. Anders als im Vorbild zeigt Crucible auch dann zuerst, welche Dateien mitgehen, und wartet damit, bis du den Thread offen hast. Fehlt das Projekt dort, führt der Dialog zu dem, der es holt. Das Übergeben danach startest du selbst. Weggelassen: der Hinweis auf einen Thread, der über eine eingeschränkte Verknüpfung kam, denn Verknüpfungen gibt es nicht.
- [x] Dateien eines Threads auf einem anderen Rechner: Bilder, Filme, Töne, PDF und Schriften zeigt Crucible wie die von hier, unter den Dateien, in den Antworten und über dem ganzen Fenster, und „Datei speichern“ kopiert jede hierher. Sie kommen Stück für Stück über dieselbe Verbindung, höchstens drei zugleich, und nur aus dem Ordner des Threads. Von selbst holt es Bilder bis 32 MB und in den Antworten Filme und Töne bis 64 MB, unter den Dateien alles bis 512 MB. Sie liegen dafür in einem Ordner von Crucible, zusammen höchstens 512 MB, und verschwinden, wenn du den Thread verlässt. Anders als im Vorbild spielt ein Film erst, wenn er ganz da ist. Weggelassen: Dateien, die an Nachrichten auf dem anderen Rechner hängen, denn sie liegen nicht im Ordner des Threads.
- [x] Die Seite „Geheimnisse“ mit den Konten von 1Password. Vor dem Entfernen nennt sie, was daraus liest.
- [x] Die Seite „Maschinen“: Server, die der Daemon per SSH aufweckt, prüft und herunterfährt, mit ihren VMs und Bildschirmen. Ein Bildschirm lässt sich in ein eigenes Fenster holen, das auch den ganzen Monitor füllt. Weggelassen: der Hinweis, dass ein anderes Fenster ihn gerade steuert, denn auch das ist deines. Bedient ihn ein Agent, steht es da.
- [x] Maschinen für Agenten freigeben, je Maschine einzeln: sehen, Befehle ausführen, ein- und ausschalten, Maus und Tastatur. Bilder von VMs ohne VNC-Server macht `virsh screenshot`. Maus und Tastatur brauchen einen.
- [x] Der Überblick über die Maschinen in der Seitenleiste und die Auswahl „Arbeiten auf“ für neue und offene Threads.
- [x] Die Umgebung im Satz über den Einstellungen, auf der Seite „Threads“ für das, was jeder Daemon von selbst tut. Alles andere dort ist eine Einstellung dieses Rechners und gilt überall. Auf den anderen Seiten fehlt sie, weil Crucible dort nur die eigenen Einstellungen liest und schreibt.
- [x] Browser mit Profilen, Größen, die sich auch an den Kanten der Seite ziehen lassen, Anmeldungen, schwebender Vorschau, Aufnahmen und den Werkzeugen für Agenten. Seiten bekommen auch die mittlere Taste und Strg oder Umschalt beim Klicken, die Seitentasten der Maus blättern in ihnen und sonst im Verlauf des Fensters, und wer eine Seite schließt, die eine andere geöffnet hat, ist wieder dort. Die Suche sagt, beim wievielten Treffer sie steht, eine neue Vergrößerung steht kurz in der Ecke, und ein leerer Tab bietet die Seite an, die eine Aktion des Projekts nennt. Die Kamera in der Leiste macht ein Bild der Seite, mit Umschalt eine Aufnahme; beides geht in den Chat oder in eine Datei. Weggelassen: mit zwei Fingern auf dem Trackpad durch den Verlauf wischen, denn das ließe sich nur auf einem Mac abstimmen; dort geht es mit der Wischgeste für drei Finger, die macOS wie die Seitentasten meldet. Weggelassen: Anmerkungen in der Seite, denn DevBench hat sie entfernt, die Vorschau in einem eigenen Fenster und der Import von Cookies.
- [x] Die Seite „Geräte“ ist weggelassen. Sie zeigt iOS-Simulatoren und Android-Emulatoren über zwei fremde Node-Programme, die sie bei Bedarf nachinstalliert, und Geräte in der Cloud von Expo. Das alles gehört zu Apps für Telefone und bräuchte Node, Xcode oder das Android SDK neben Crucible.
- [x] Updates der App und die Seite „Über“: Kanal, Hinweis unten in der Seitenleiste, geprüfter Download, Neustart. Es fehlen noch ein Schlüssel und eine Veröffentlichung, bis dahin sucht kein Build nach Updates. Was zu entscheiden ist, steht in [0012](entscheidungen/0012-updates.md). Der Kanal „Nightly“ heißt „Vorschau“, weil Crucible keine täglichen Builds veröffentlicht. Weggelassen: die Willkommensseite zum Wiederöffnen, denn Crucible hat keine: Die Agenten stehen in den Einstellungen, das erste Projekt auf der ersten Seite, ein Telefon gehört nicht dazu, und Projekte anderer Programme übernimmt Crucible nicht; der Befehl für das Terminal, denn `crucible` liegt den Paketen bei, und den Pfad des Systems ändert die App nicht; „Diagnose“, eine Seite für Entwickler von T3 Code über Spuren und Prozesse mit einem eigenen Messprogramm.

## Wann ein Schritt fertig ist

1. Jede Ansicht liegt neben ihrem Vergleichsbild, hell und dunkel. Maße und Farben stimmen. Text darf leicht abweichen, weil Rune Schrift anders zeichnet als ein Browser.
2. Die Funktionen sind in der laufenden App ausprobiert.
3. Für jeden Punkt der Vorlage in diesem Bereich steht fest: da oder bewusst weggelassen. Grundlage sind `rpc.ts` und `settings.ts` in `packages/contracts` und `settingsSearch.ts` in `apps/web` von T3 Code.

## Risiken

| Risiko | Umgang |
|---|---|
| Das Eingabefeld von T3 Code blendet Markdown-Zeichen aus. | Rune kann das auch. Nur die Zeilen eines Codeblocks sind so hoch wie die anderen. |
| Vorschau von Office, PDF und EPUB hängt an Web-Bibliotheken | zuletzt in Schritt 5, notfalls im Browser öffnen |
| Milchglas hinter Flächen | in Schritt 2 prüfen, sonst deckende Farbe |
| Der Umfang ist sehr groß. Allein die Oberfläche von T3 Code hat rund 1.600 Dateien. | Reihenfolge nach täglichem Nutzen, ab Schritt 4 im Alltag benutzen |
