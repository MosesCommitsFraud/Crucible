# 0007: Einstellungen

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

Stand 20.12.2026. Anlass: Die Einstellungen wachsen. Sie sollen sich lesen wie ein Nachschlagewerk: nach Art geordnet, jede Zeile erklärt sich, und was noch fehlt, sagt das.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Ordnung

**Entschieden:**

- Anbieter, Versionsverwaltung mit Issues und Umgebungen haben je eine eigene Seite.

**Abgeleitet:**

- Die Einstellungen stehen an der Stelle des Chats, neben Leiste und Thread-Liste, und nicht als Fenster darüber. Beide bleiben benutzbar: Wer einen Thread wählt, verlässt damit die Einstellungen.
- Zuerst steht dort die Liste der Seiten, jede mit Symbol, Name und rechts dem, was dort gewählt ist („Dunkel · Crucible“, „3 von 4 an“), sonst dem, was sich dort einstellen lässt. Eine Seite tritt an die Stelle der Liste, der Pfeil mit ihrem Namen führt zurück.
- Esc geht je einen Schritt zurück: aus der Suche, von einem Anbieter zur Liste der Anbieter, von der Seite zur Liste, von dort zum Chat.
- Ab 880 Punkt stehen Liste und Seite nebeneinander, also auch im üblichen Fenster neben der Thread-Liste.
- Die Zeilen der Liste wachsen mit dem Fenster (32 bis 44 Punkt), damit sie seine Höhe füllt und nicht oben in der Ecke hängt.
- Bei Themes mit Bild haben die Einstellungen denselben klaren Grund wie die Thread-Liste daneben, ohne Milchglas (**vom Nutzer gewünscht**, 24.12.2026). Der Chat dahinter ist solange nicht zu sehen.
- Ein X zum Schließen gibt es nicht (**vom Nutzer gewünscht**, 24.12.2026). Hinaus führen Esc, das Zahnrad und jeder Thread.
- Was zum Chat gehört, auch die Pille über dem Eingabefeld, liegt nie über den Einstellungen (**vom Nutzer gewünscht**, 24.12.2026). Einzige Ausnahme ist eine laufende Aufnahme: Ihre Linie steht unten in der Mitte, weil sonst nichts sagt, dass das Mikrofon an ist. Dass der Daemon nicht erreichbar ist, steht im Chat und unten in der Thread-Liste, und nur bis er wieder antwortet.
- Kann eine Version etwas aus `window.json` nicht lesen, gilt nur dafür wieder der Anfangswert. Alles andere bleibt, und die alte Datei liegt als `window.json.unreadable` daneben.
- Bliebe weniger als 560 Punkt, weicht die Thread-Liste, solange die Einstellungen offen sind. Ihr Knopf bringt sie zurück und schließt die Einstellungen.
- Die Liste der Seiten ist nach Art geordnet. Etwas Abstand trennt die Arten, ein Wort darüber braucht es nicht:
  - Allgemein: Darstellung, Mitteilungen, Tastenkürzel. Diese Art steht zuerst.
  - Agenten: Anbieter, Nutzung.
  - Code: Projekte, Versionsverwaltung, Speicher.
  - Verbindungen: Umgebungen.
- Die Seite der Agenten heißt „Anbieter“, weil sie unter „Agenten“ steht und die Programme und Konten zeigt, nicht die Arbeit.
- Die Suche über alle Seiten bleibt und kennt auch die neuen Zeilen.
- Die Liste der Seiten ist für Tab ein einziger Halt, an der gezeigten Seite. ↓ und ↑ gehen von Seite zu Seite, Eingabe zeigt sie. In der Suche gehen ↓ und ↑ von Treffer zu Treffer, während die Tastatur im Feld bleibt. Eingabe führt zur Zeile auf ihrer Seite, und mit Tab kommt man zu den Schaltern der Treffer.
- Die Treffer der Suche sind die Zeilen selbst (**vom Nutzer gewünscht**, 24.12.2026): nach Seiten geordnet, mit ihrer Zahl, und Schalter und Auswahl wirken gleich dort. Die Überschrift einer Seite führt zu ihr. Neben der Liste stehen die Treffer an der Stelle der Seite, sonst an der Stelle der Liste. Was gerade nicht als Zeile auf seiner Seite steht, etwa in einem zugeklappten Teil, führt stattdessen dorthin.
- Wo nur Liste oder Seite Platz hat, kommt die eine von ihrer Seite her und die andere geht: 160 ms hinein, 120 ms hinaus (**vom Nutzer gewünscht**, 24.12.2026). Verlangt das System weniger Bewegung, wird nur überblendet.

## Zeilen

**Abgeleitet:**

- Jede Zeile hat einen Namen, bei Bedarf einen Satz darunter und rechts die Wahl.
- „Einstellungen“ steht groß über der Liste (20 Punkt), der Name der Seite größer über ihren Zeilen (24 Punkt), darunter, was gewählt ist oder sich dort einstellen lässt. Über jeder Gruppe steht halbfett, worum es geht (15 Punkt), mit einer dünnen Linie bis zum Ende. Die Zeilen (14 Punkt) sind bis zu 1088 Punkt breit und liegen ohne Kasten auf der Seite, eine Linie trennt je zwei. Die Symbole in der Liste der Seiten sind einfarbig.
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
- Ist neben der Liste kein Platz für die Einzelheiten, hat jedes Konto eine eigene Seite, zu der seine Zeile führt.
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
