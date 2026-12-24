# 0004: Tiefe und Farbe

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

Stand 19.12.2026. Anlass ist die Rückmeldung nach dem ersten Ausprobieren: zu blass, zu spärlich, zu eintönig. Wo dieses Dokument [0001](0001-design.md) oder [0002](0002-ansichten.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Fenster

**Entschieden:** Eine eigene Titelzeile, die zum Rest passt. Nichts im Stil von Liquid Glass: keine runden Glasknöpfe, keine Farbverläufe, keine hellen Kanten, keine Schatten am Eingabefeld, keine Ausblendung beim Scrollen. Keine Funktionen zum Teilen oder für Teams.

**Abgeleitet:**

- Seitenleiste, Chat und Arbeitsfläche sind bündige Spalten über die ganze Höhe. Die Karte mit Abstand zum Rand entfällt.
- Linien sind die Ausnahme. Wo Farbe oder Abstand schon trennt, steht keine, also nicht neben der Seitenleiste und nicht unter Titel, Reitern und Suchfeldern. Es bleiben die Linie zwischen Chat und Arbeitsfläche und die zwischen Zeilen einer Gruppe in den Einstellungen.
- Alle Spalten beginnen mit derselben Zeile von 48 px. In der Seitenleiste stehen dort die Fensterknöpfe, das Einklappen und „Neuer Thread“.
- Der Rahmen deckt 80 % statt 88 %. Schrift bleibt auch vor dem ungünstigsten Hintergrund bei einem Kontrast von 4,5.

**Entschieden** (21.12.2026, #413): Unten steht eine Zeile mit Tastenhinweisen.

**Abgeleitet:**

- Sie liegt auf dem Rahmen unter der Karte, 30 px hoch und ohne Linie. Die Seitenleiste reicht weiter bis ganz unten.
- Sie nennt rechtsbündig die Kürzel für das, was gerade vorne ist, jeweils als Tastenkappen mit einem kurzen Wort: im Thread Änderungen, Terminal und Suchen, bei einer offenen Freigabe Erlauben, Ablehnen und Suchen, in den Einstellungen nur Suchen, sonst Neuer Thread und Suchen.
- Fehlt der Platz, fallen die linken Hinweise weg, und Suchen bleibt. Ein Kürzel, das der Nutzer entfernt hat, wird nicht genannt.
- Für Screenreader ist sie stumm. Die Kürzel stehen in den Einstellungen und in der Befehlspalette.

## Farbe

**Entschieden:** Das einfarbige Aussehen ist nicht mehr der Standard.

**Abgeleitet:**

- Neues Standard-Theme „Crucible“ mit Blau als Akzent, neutralem Grund und etwas kühlerem Rahmen. „Monochrom“ bleibt wählbar.
- Die Akzentfarbe steht für Arbeit, Neues, Auswahl und Fortschritt. Bernstein heißt: wartet auf dich. Rot heißt: fehlgeschlagen.
- Jeder Zustand hat weiterhin eine eigene Form, die Farbe ist nie das einzige Merkmal.
- Flächen kommen in Stufen: Grund, Gruppe, Nachricht, Eingabefeld. Jede ist einfarbig und höchstens von einer Linie umgeben. Das Eingabefeld ist die hellste, Menüs sind so hell wie das Eingabefeld.
- Bedienelemente heben sich durch ihre Füllung von ihrer Fläche ab, nicht durch einen Umriss. Ein Test hält jede Füllung sichtbar, in jedem Theme und auf jeder Karte, die ein eigenes Theme haben kann.
- Geänderte Zeilen sind kräftiger getönt.

## Schrift

**Entschieden:** Inter für die Oberfläche, OpenMono für Code. Das ersetzt IBM Plex Sans.

## Icons

**Entschieden:** Projekte zeigen ihr eigenes Icon. Alle Icons sind flach, ohne Kachel und ohne Farbverlauf. Agenten erscheinen mit dem echten Logo ihres Anbieters. Das ersetzt „keine Anbieterlogos“ aus 0002.

**Abgeleitet:**

- Ohne Icon bekommt ein Projekt ein Linienzeichen für seine Art (Web, Paket, App, Ordner) in einer Farbe, die zum Namen gehört.
- Die Einstellungen haben dieselben Linienzeichen wie der Rest, in der Navigation jedes in einer eigenen Farbe.
- Laufende Arbeit zeigt überall ein drehender Ring. Bei „Bewegung reduzieren“ steht er still. Das Feld aus neun Funken, das hier zuerst stand, wollte der Nutzer am 24.12.2026 nicht mehr.

## Ansichten

**Entschieden:** Seitenleiste, Infos, Modellauswahl, Änderungen und Einstellungen werden neu gestaltet. Nichts soll mehr spärlich wirken.

**Abgeleitet:**

- **Seitenleiste:** 284 px. Die Suche öffnet sich über ihr Icon in der Titelzeile. Threads stehen unter dem Namen ihres Projekts und sagen rechts, wann zuletzt etwas geschah. Ein eingeklapptes Projekt zeigt den wichtigsten Zustand seiner Threads. Unten steht, wie viele Agenten gerade arbeiten, daneben der Filter. Das Icon eines Projekts wird beim Zeigen zum Pfeil, der es auf- und zuklappt. Zurückgestelltes und Erledigtes ruht am unteren Rand.
- **Titel des Chats:** das Icon des Projekts und der Name des Threads, sonst nichts.
- **Projektseite:** Eine Frage als Überschrift. Projekt, Branch und „Eigener Worktree“ stehen in einer Zeile über dem Eingabefeld, darunter Threads und Aktionen.
- **Eingabefeld:** Im Chat eine Zeile, solange nichts geschrieben ist. Danach und auf der Projektseite steht der Text über Anhängen, Rechten, Modell und Senden. Voller Zugriff erscheint in Bernstein. Rechte, Modell und Aufwand sind Worte ohne Pfeil.
- **Modellauswahl:** eine schmale Liste nach Agenten, das Logo in jeder Zeile, die Suche unten. Eine Wahl schließt sie. Der Aufwand hat ein eigenes Menü und `/aufwand`, und ein Tacho zeigt die Stufe (seit [0016](0016-eingabefeld-und-pille.md)).
- **Infos:** schlichte Listen ohne Karten für Umgebung, Agent mit Kontext, Laufendes, Aufgaben mit Fortschritt, Subagenten und geänderte Dateien. Eine Datei führt zu ihren Änderungen.
- **Änderungen:** eine einzige Leiste mit Umfang, Dateien und wie viele davon angesehen sind. Einzelne Commits stehen im Menü des Umfangs. Jede Datei trägt einen Buchstaben für das, was mit ihr geschah.
- **Schritte im Chat:** drei Stufen. Ein fertiger Turn zeigt seine Antwort und darüber „48 s gearbeitet“, auch der neueste. Aufgeklappt steht dort je Abschnitt ein ruhiger Satz ohne Zeichen: „main.rs bearbeitet, 2 Befehle ausgeführt“. Der öffnet sich zu den einzelnen Schritten mit Zeichen, Name und Ziel, und jeder davon zu Diff, Ausgabe oder Gedanken. Was gerade läuft, ist ein schimmernder Satz. Ein Turn ohne Antwort bleibt offen. Die Dauer und der Knopf zum Kopieren der Antwort erscheinen beim Zeigen. Lange Änderungen sind gekürzt, bis man sie ganz sehen will.
- **Fenster:** Jedes System bekommt dieselbe Titelzeile. Unter Windows und Linux stehen die Fensterknöpfe rechts darin, und nichts liegt darunter. Durchscheinend ist nur macOS, die Farben tragen die Flächen auch ohne das.
- **Suche im Verlauf:** dieselbe Leiste wie in Änderungen und Dateien, mit ⌘F oder Strg+F. Sie beginnt beim letzten Treffer und klappt auf, was ihn verbirgt. Die Wörter sind im Text markiert, in Nachrichten wie in Antworten; die Nachricht oder Antwort, bei der man steht, kräftiger und mit Rand. Nur wer von anderswo zu einer Stelle springt, sieht sie als Ganzes hinterlegt. Steht daneben ein Panel, sucht Strg+F dort; zeigt es „Keine Änderungen“, gibt es dort nichts zu finden, und Strg+F sucht im Verlauf.
- **Palette:** Reiter für Alle, Threads, Projekte und Aktionen, mit Tab zu wechseln. Threads und Projekte tragen das Icon des Projekts, Tasten stehen als Kappen am rechten Rand und heißen unter Windows Strg, Alt und Umschalt.
- **Nach einem Schrägstrich:** Zeichen und Name links, rechts, was der Befehl tut. Was erst geht, wenn der Agent fertig ist, steht blass da und sagt das.
- **Menü eines Threads:** auch als ungelesen markieren und, beim offenen, den Verlauf als Markdown kopieren.
- **Einstellungen:** Der Name der Seite steht in der Titelzeile. Gruppen auf eigenen Flächen. An und Aus ist ein Schalter. Über der Navigation steht eine Suche, die bis zur einzelnen Zeile führt. Unter „Agenten“ lässt sich je Modell wählen, ob es in der Auswahl erscheint. Das gerade benutzte bleibt dort immer.
