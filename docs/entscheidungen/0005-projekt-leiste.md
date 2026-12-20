# 0005: Projekt-Leiste und Tiefe

Stand 20.12.2026. Anlass: Die Projekte sollen wie Orte nebeneinander stehen, zwischen denen man wechselt, und die Oberfläche soll nicht länger völlig flach sein. Wo dieses Dokument [0001](0001-design.md), [0002](0002-ansichten.md) oder [0004](0004-tiefe-und-farbe.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Leiste

**Entschieden:**

- Ganz links steht eine schmale Leiste mit den Projekten. Sie ist immer schmal und lässt sich nicht aufklappen.
- Oben links steht das Zeichen von Crucible, ohne Kachel darum.
- Darunter stehen die Projekte mit ihrem Icon. Die Wahl eines Projekts zeigt daneben seine Threads.
- Unten links stehen die Einstellungen und alles, was sonst keinen eigenen Platz braucht.
- Das gilt auf jedem System gleich. Windows und Linux sind keine Nachzügler von macOS.

**Abgeleitet:**

- Die Leiste ist 60 px breit, eine Kachel 40 px mit 12 px Rundung. Sie ist etwas dunkler als die Liste daneben.
- Das Zeichen von Crucible führt zu allen Projekten. Dort stehen die Threads wie bisher unter dem Namen ihres Projekts.
- Das gewählte Projekt hebt sich aus der Leiste und trägt einen Strich am Fensterrand.
- An der Ecke einer Kachel steht der wichtigste Zustand der Threads dieses Projekts: runder Punkt in Bernstein für „wartet auf dich“, Quadrat in Rot für „fehlgeschlagen“, Punkt in der Akzentfarbe für Ungelesenes, die Funken für laufende Arbeit. Ein wartender Thread eines anderen Projekts steht deshalb nicht mehr in der Liste des gewählten.
- Strg+Alt+↓ und Strg+Alt+↑, unter macOS ⌘⌥↓ und ⌘⌥↑, gehen in der Leiste ein Projekt weiter oder zurück. „Alle Projekte“ steht dabei über dem ersten, nach dem letzten geht es von vorn los. Beide Kürzel lassen sich ändern. Hat die Leiste mehr Projekte, als sie hoch ist, rollt sie zu dem Projekt, zu dem man geht.
- Für Tab sind die Projekte der Leiste ein einziger Halt, und zwar am gewählten Projekt. Von dort gehen ↓ und ↑ von Projekt zu Projekt bis zum Hinzufügen, Pos1 und Ende an die Enden. Gewählt wird erst mit Eingabe oder Leertaste. So kostet der Weg über die Leiste einen Druck auf Tab, gleich wie viele Projekte es sind.
- Wird ein Thread von woanders geöffnet, etwa über die Befehlspalette, eine Mitteilung oder die Nutzung, rollt die Liste zu ihm und die Leiste zu seinem Projekt, jeweils nur so weit wie nötig. Ist sein Projekt in der Liste zugeklappt oder liegt er in einer zugeklappten Ablage, klappt sie dafür auf. Beim Start bleibt dagegen zugeklappt, was der Nutzer zugeklappt hat.
- Ein Rechtsklick auf eine Kachel öffnet das Menü des Projekts. Kacheln lassen sich durch Ziehen ordnen. Unter den Projekten steht das Plus für ein neues.
- Die Liste daneben ist 256 px breit und lässt sich ausblenden. Die Leiste bleibt. Der Knopf dafür steht in der Titelzeile des Chats.
- Über der Liste steht der Name des Projekts, daneben Suche und „Neuer Thread“. Ein neuer Thread gehört zum gewählten Projekt.
- Auch die Liste ist für Tab ein einziger Halt, am offenen Thread. ↓ und ↑ gehen von Zeile zu Zeile, Pos1 und Ende an die Enden; geöffnet wird mit Eingabe. Auf dem Namen eines Projekts klappt ← zu und → auf. Die Menütaste oder Umschalt+F10 öffnet das Menü der Zeile. Die Knöpfe, die eine Zeile unter dem Zeiger zeigt, überspringt Tab; was sie tun, steht im Menü. Der Filter über den Zeilen bleibt ein eigener Halt.
- Ein Thread wird angeheftet, indem man ihn über alle anderen zieht. Sind alle Projekte zu sehen, ist das Ziel die Überschrift seines Projekts. Ist eines gewählt, ist es die Zeile „Threads“ über der Liste. Sie sagt „Hier anheften“, solange ein Thread gezogen wird.
- Wer ein Projekt wählt, kommt zu dem Thread, den er dort zuletzt offen hatte, sonst zur Seite des Projekts. Wer einen Thread eines anderen Projekts öffnet, etwa über die Palette, dem folgt die Leiste.
- Der Filter kennt nur noch den Agenten. Welches Projekt gezeigt wird, sagt die Leiste. Die Wahl bleibt über einen Neustart erhalten.
- Unter macOS stehen die Fensterknöpfe über der Leiste, das Zeichen von Crucible rückt darunter.
- Zurückgestelltes, Erledigtes und Archiviertes ruht weiter am unteren Rand der Liste, je Projekt.

## Erledigen

**Entschieden:** Threads lassen sich erledigen und verschwinden dann aus der Liste.

**Abgeleitet:**

- Wird der offene Thread erledigt, öffnet sich der nächste der Liste, sonst der davor, sonst ein neuer Thread des Projekts.
- Am Fuß der Liste steht danach „Erledigt“ mit „Rückgängig“. Das holt alle zurück, die zusammen erledigt wurden, und öffnet den, der offen war.
- Strg+Umschalt+S, unter macOS ⌘⇧S, erledigt den offenen Thread. Das Kürzel lässt sich ändern.
- Das Menü eines Projekts bietet „Gelesenes erledigen“ mit der Zahl dahinter. Es nimmt alle Threads des Projekts, die gelesen sind und ruhen. Angeheftetes, Ungelesenes, Fehlgeschlagenes und alles, was arbeitet oder wartet, bleibt. „Rückgängig“ holt sie zusammen zurück. Gibt es keinen solchen Thread, fehlt der Eintrag.
- Zurückgestelltes, Erledigtes und Archiviertes zeigt aufgeklappt die zehn neuesten, den Rest auf Wunsch.
- Selbsttätiges Erledigen nach Tagen oder nach einem gemergten Pull Request bleibt ein eigener Schritt.

## Icons

**Entschieden:** Ohne eigenes Icon bekommt ein Projekt ein erzeugtes. Das ersetzt das Linienzeichen für die Art des Projekts aus 0004.

**Abgeleitet:**

- Das erzeugte Icon ist eine Kachel mit zwei Zeichen in einer Farbe, die zum Namen gehört, auf derselben Farbe mit 17 % Deckung. In der Leiste füllt sie die ganze Kachel.
- Die Zeichen sind der Anfang des Namens und danach die Ziffer darin, sonst der Anfang des letzten Worts, sonst das Ende des einzigen Worts. `website` und `webapp` bleiben so verschieden. Worte trennen sich an allem, was weder Buchstabe noch Ziffer ist, und an einem Großbuchstaben nach einem kleinen.
- „Ohne Kachel“ aus 0004 gilt weiter für alle Zeichen, die keine Projekte sind.

## Tiefe

**Entschieden:** Weg vom völlig flachen Aussehen, vor allem bei Knöpfen. Das hebt „keine Farbverläufe, keine hellen Kanten“ aus 0004 auf.

**Abgeleitet:**

- Was sich drücken lässt und gewählt ist, darf sich abheben: ein Verlauf von oben nach unten, eine helle Kante oben, eine dunkle unten und ein kurzer Schatten. Das ist eine einzige Vorgabe im Theme, für Dunkel und Hell je eine.
- So gezeichnet sind: Knöpfe mit Wort, die Hauptaktion in ihrer kräftigen Farbe, der Knopf zum Senden, die gewählte Kachel der Leiste, Schalter und der gewählte Teil eines Umschalters. Unter Druck gibt ein Knopf leicht nach.
- Tastenkappen haben eine Lippe am unteren Rand. Gruppen in den Einstellungen liegen mit einem weichen Schatten auf dem Grund.
- Was sich über dem Fenster öffnet, liegt höher als ein Knopf: Menüs und Auswahllisten mit einem langen Schatten und Licht auf der oberen Kante, Dialoge noch höher. Die Maße stehen an einer Stelle im Theme.
- Jede Kachel der Leiste liegt als eigenes Ding auf ihr: Licht auf der oberen Kante und ein kurzer Schatten. Die gewählte hebt sich stärker ab.
- Ein Suchfeld liegt in seiner Fläche statt auf ihr: der Schatten steht innen an der oberen Kante. Der gewählte Reiter der Seitenleiste steht auf seiner Zeile wie ein Knopf.
- Wo eine Zeile von einem Anbieter handelt, steht sein Zeichen weiß auf einer Kachel in seiner Farbe, gezeichnet wie ein Knopf. In engen Zeilen wie der Modellwahl bleibt es das bloße Zeichen.
- Was sich gerade nicht drücken lässt, liegt flach.
- Knöpfe, die nur ein Zeichen tragen, bleiben ohne Fläche, bis man auf sie zeigt.
- Flächen, auf denen Text steht, bleiben einfarbig. Das Eingabefeld bleibt ohne Schatten. Durchscheinendes Glas über Inhalt bleibt ausgeschlossen.
- Die Tiefe trägt keine Bedeutung allein. Auswahl hat weiter eine zweite Form, in der Leiste den Strich am Rand.

## Abgleich mit der Vorlage

Genannt war [Monocode](https://github.com/hardbeat920/monocode) als Vorbild für die Gestaltung. Durchgesehen am 20.12.2026 im Quelltext (`crates/monocode-gpui`, Commit `09d0443`) und an den beiden Bildern des Projekts.

Der Befund: Die Vorlage ist flacher, als sie wirkt. Fast jede Fläche ist die Schriftfarbe mit wenig Deckkraft. Wirkliche Tiefe haben dort nur zwei Dinge, der Knopf zum Senden und die Kacheln der Anbieter: ein Ring außen, zwei kurze Schatten, ein Verlauf von oben nach unten, eine helle Linie oben, eine dunkle unten.

**Übernommen:**

| Aus der Vorlage | Hier |
| --- | --- |
| Aufbau des Knopfs zum Senden | die eine Vorgabe für alles, was sich abhebt: Knöpfe, Hauptaktion, Senden, Schalter, Umschalter |
| Kacheln mit Rand und Glanz | jede Kachel der Leiste, die gewählte stärker |
| Anbieter auf einer Kachel in ihrer Farbe | Anbieter in den Einstellungen und in der Nutzung; wer keine eigene Farbe hat, steht auf Schiefer |
| Suchfeld mit eigener Kante und Schatten | Suchfelder liegen in ihrer Fläche |
| Schatten von Menü und Dialog in zwei Höhen | Menüs und Auswahllisten, darüber Dialoge |
| Gruppen der Einstellungen als Karte mit Titel darüber | Gruppen mit Rand und weichem Schatten |
| Einstellungen in Gruppen mit Überschrift, Suche oben | Ordnung nach Art, siehe [0007](0007-einstellungen.md) |
| Leiste am Fuß, die den Verbrauch nennt | Zeile „Nutzung“ am Fuß der Liste, siehe [0006](0006-nutzung.md) |

**Nicht übernommen, mit Grund:**

- Durchscheinendes Glas über dem Inhalt. Es gibt es dort nur unter macOS und Windows und nur im dunklen Modus. Crucible soll auf jedem System gleich aussehen und Text immer auf einer festen Fläche tragen.
- Die Hauptaktion in der Schriftfarbe statt in einer eigenen Farbe. Hier trägt sie die Akzentfarbe des Themes, damit sie auch in einem farbigen Theme die eine bleibt.
- Zweizeilige Threads mit 60 px Höhe als Standard. Die Liste bleibt einzeilig; zwei Zeilen sind eine Einstellung.
- Der Verbrauch als Balken gegen ein Limit. Die Agenten melden ihre Limits noch nicht, und die Seite erfindet keine.
- Die Projekte als Menü im Kopf. Sie stehen hier in der Leiste, wie entschieden.

