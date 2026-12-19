# 0004: Tiefe und Farbe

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

## Farbe

**Entschieden:** Das einfarbige Aussehen ist nicht mehr der Standard.

**Abgeleitet:**

- Neues Standard-Theme „Crucible“ mit Blau als Akzent und leicht violettem Rahmen. „Monochrom“ bleibt wählbar.
- Die Akzentfarbe steht für Arbeit, Neues, Auswahl und Fortschritt. Bernstein heißt: wartet auf dich. Rot heißt: fehlgeschlagen.
- Jeder Zustand hat weiterhin eine eigene Form, die Farbe ist nie das einzige Merkmal.
- Flächen kommen in Stufen: Grund, Gruppe, Nachricht, Eingabefeld. Jede ist einfarbig und höchstens von einer Linie umgeben.
- Geänderte Zeilen sind kräftiger getönt.

## Schrift

**Entschieden:** Inter für die Oberfläche, OpenMono für Code. Das ersetzt IBM Plex Sans.

## Icons

**Entschieden:** Projekte zeigen ihr eigenes Icon. Alle Icons sind flach, ohne Kachel und ohne Farbverlauf. Agenten erscheinen mit dem echten Logo ihres Anbieters. Das ersetzt „keine Anbieterlogos“ aus 0002.

**Abgeleitet:**

- Ohne Icon bekommt ein Projekt ein Linienzeichen für seine Art (Web, Paket, App, Ordner) in einer Farbe, die zum Namen gehört.
- Die Einstellungen haben dieselben Linienzeichen wie der Rest.
- Laufende Arbeit zeigt ein Feld aus neun Funken, die nacheinander aufleuchten. Bei „Bewegung reduzieren“ stehen sie still.

## Ansichten

**Entschieden:** Seitenleiste, Infos, Modellauswahl, Änderungen und Einstellungen werden neu gestaltet. Nichts soll mehr spärlich wirken.

**Abgeleitet:**

- **Seitenleiste:** 284 px. Die Suche öffnet sich über ihr Icon in der Titelzeile. Threads stehen unter dem Namen ihres Projekts und sagen rechts, wann zuletzt etwas geschah. Ein eingeklapptes Projekt zeigt den wichtigsten Zustand seiner Threads. Unten steht, wie viele Agenten gerade arbeiten.
- **Eingabefeld:** Im Chat eine Zeile, solange nichts geschrieben ist. Danach und auf der Projektseite steht der Text über Anhängen, Rechten, Modell und Senden. Voller Zugriff erscheint in Bernstein.
- **Modellauswahl:** eine Liste nach Agenten, darunter der Aufwand als Stufen, die sich füllen. Hoch und runter wählt das Modell, links und rechts den Aufwand.
- **Infos:** Gruppen für Umgebung, Agent mit Kontext, Laufendes, Aufgaben mit Fortschritt, Subagenten und geänderte Dateien. Eine Datei führt zu ihren Änderungen.
- **Änderungen:** Umfang als Umschalter, einzelne Commits im Menü. Darunter die Dateien und wie viele davon angesehen sind. Jede Datei trägt einen Buchstaben für das, was mit ihr geschah.
- **Schritte im Chat:** Ein Schritt ist ein ruhiger Satz ohne Zeichen. Nur was läuft oder fehlschlug, hat eines. Die Dauer erscheint beim Zeigen. Was ein älterer Turn tat, liegt hinter einer Zeile mit Linie.
- **Einstellungen:** Gruppen auf eigenen Flächen. An und Aus ist ein Schalter.
