# 0007: Einstellungen

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

Stand 20.12.2026. Anlass: Die Einstellungen wachsen. Sie sollen sich lesen wie ein Nachschlagewerk: nach Art geordnet, jede Zeile erklärt sich, und was noch fehlt, sagt das.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Ordnung

**Entschieden:**

- Anbieter, Versionsverwaltung mit Issues und Umgebungen haben je eine eigene Seite.

**Abgeleitet:**

- Die Liste der Seiten ist nach Art geordnet, mit einem Wort über jeder Art:
  - Allgemein: Darstellung, Mitteilungen, Tastenkürzel. Diese Art steht zuerst und braucht kein Wort.
  - Agenten: Anbieter, Nutzung.
  - Code: Projekte, Versionsverwaltung, Speicher.
  - Verbindungen: Umgebungen.
- Die Seite der Agenten heißt „Anbieter“, weil sie unter „Agenten“ steht und die Programme und Konten zeigt, nicht die Arbeit.
- Die Suche über alle Seiten bleibt und kennt auch die neuen Zeilen.
- Die Liste der Seiten ist für Tab ein einziger Halt, an der gezeigten Seite. ↓ und ↑ gehen von Seite zu Seite, Eingabe zeigt sie. Dasselbe gilt für die Treffer der Suche.

## Zeilen

**Abgeleitet:**

- Jede Zeile hat einen Namen, bei Bedarf einen Satz darunter und rechts die Wahl.
- Oben auf jeder Seite steht ihr Titel (20 Punkt), über jeder Gruppe ihre Überschrift (16 Punkt). Die Symbole in der Liste der Seiten sind einfarbig.
- Die Sprache der Oberfläche steht als Erstes auf der ersten Seite und nennt sich in beiden Sprachen: wie das System, Deutsch oder English. Jede Sprache heißt dort so, wie sie sich selbst nennt, damit man sie auch in der falschen findet. Mitteilungen und die Knöpfe des Fensters folgen der Wahl.
- Tasten heißen wie auf der Tastatur der Sprache: „Strg+Umschalt+S“ im Deutschen, „Ctrl+Shift+S“ im Englischen. macOS schreibt Zeichen, die keine Sprache brauchen.
- Weicht eine Wahl vom Üblichen ab, steht links neben ihr ein Pfeil, der sie zurücksetzt. Sonst steht dort nichts. So sieht man beim Überfliegen, was man je verstellt hat.

## Anbieter

**Abgeleitet:**

- Links steht die Liste aller Konten mit Zeichen, Name und Zustand in einem Wort. Ein Punkt heißt nutzbar, ein Warnzeichen heißt, dass etwas fehlt.
- Rechts steht alles über das gewählte Konto:
  - Zustand: das Programm mit Version, und ob Threads damit arbeiten können. Wenn nicht, steht dort der Grund und der Knopf, der ihn behebt (anmelden oder zur Anleitung).
  - Konto: Name, ein weiteres Konto desselben Agenten, entfernen. Was der Agent selbst verwaltet, steht als Satz dort.
  - Modelle: jedes mit einem Schalter, ob es in der Auswahl steht.
- Ein neu hinzugefügtes Konto ist sofort das gewählte.
- In einem schmalen Fenster steht die Liste über den Einzelheiten.
- Die Kacheln der Themes stehen zu so vielen in einer Zeile, wie lesbar Platz haben: sechs im üblichen Fenster, drei im kleinsten. Die Farben eines eigenen Themes stehen dort in einer Spalte, und Knöpfe einer Zeile brechen um.
- Das kleinste Fenster wächst und schrumpft mit der Schriftgröße: 720 × 480 Punkt bei 100 %, 900 × 600 bei 125 %. So bleibt für die Oberfläche bei jeder Größe gleich viel Platz.
- **Textgröße des Systems (abgeleitet):** Die eingestellte Größe gilt mal der Textgröße, die das System verlangt (Windows: Einstellungen › Barrierefreiheit › Textgröße, 100 bis 225 %; GNOME: Großer Text; macOS kennt keine). Bei 125 % im System und 100 % in Crucible zeichnet das Fenster also mit 125 %. Größerer Text des Systems zählt nur so weit, wie das Fenster dann noch fasst, was das kleinste Fenster fasst: In einem Fenster von 1280 × 820 Punkt sind das höchstens 170 %, im kleinsten Fenster bleibt es bei der eingestellten Größe. So wächst das kleinste Fenster nicht über einen kleinen Bildschirm hinaus, und nichts rutscht aus dem Fenster. Wer mehr will, vergrößert das Fenster.
- Ein Test geht jede Szene im kleinsten Fenster bei jeder Schriftgröße durch: nichts, was sich drücken lässt, liegt neben dem Fenster. Ausgenommen ist, was seitlich rollt.
- Umgebungsvariablen je Konto gibt es nicht, weil der Daemon sie nicht kennt. Die Seite zeigt nichts, was es nicht gibt.

## Versionsverwaltung

**Abgeleitet:**

- Die Seite zeigt die Programme, über die Crucible arbeitet: Git und die GitHub CLI, je mit Version. Fehlt eines, steht das dort mit einem Knopf zur Anleitung des Herstellers. Crucible installiert nichts selbst.
- Der Daemon fragt die Programme nach ihrer Version, wenn die Seite geöffnet wird. Er fragt nicht nach Anmeldungen, weil das ins Netz ginge.
- Issues und Pull Requests liest Crucible noch nicht. Die Seite sagt das und was bis dahin geht.

## Umgebungen

**Abgeleitet:**

- „Dieser Rechner“ zeigt das System, den Zustand der Verbindung, die Version des Daemons, seit wann er läuft und was er gerade tut.
- „Dieser Rechner“ hat eine Zeile „Shell“: was ein neues Terminal dort startet. Zur Wahl stehen die Shell des Systems und die Shells, die der Daemon auf dem Rechner findet, keine Agenten. Unter Windows ist die des Systems `cmd`, wer PowerShell will, wählt sie hier. Aktionen der Projekte laufen weiter in der Shell des Systems, weil sie für alle geschrieben sind, die am Projekt arbeiten. Findet der Daemon die gewählte Shell nicht mehr, startet die des Systems. Die Wahl gehört zum Rechner; mit weiteren Rechnern bekommt jeder seine eigene.
- „Weitere Rechner“ sagt, dass ein Server als Umgebung noch folgt.
- Die Seite hat unten links in der Leiste einen eigenen Knopf, neben Nutzung und Einstellungen.

## Offen

- Vorgaben für Commits und Pull Requests, Anbieter der Repositories, Issue-Tracker.
- Weitere Rechner mit Art der Verbindung und Zustand.
