# 0001: Grundlegende Gestaltung

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

> Teilweise abgelöst durch [0004: Tiefe und Farbe](0004-tiefe-und-farbe.md): Fenster, Farbe, Schrift der Oberfläche und der Aufbau mehrerer Ansichten.

Stand 19.12.2026. Grundlage sind die Antworten aus der Designbefragung. Logo und Schriftzug standen schon vorher fest.

- **Entschieden** heißt: so ausgewählt oder ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert, damit `ui/theme` einen vollständigen Satz Werte hat. Darf ohne neue Grundsatzfrage angepasst werden.
- **Offen** steht gesammelt in [Abschnitt 8](#8-offen).

Alle px-Angaben sind logische Pixel bei 100 % Skalierung.

Wie die einzelnen Ansichten aussehen, steht in [0002](0002-ansichten.md).

## Kurzfassung

| Thema | Entscheidung |
|---|---|
| Richtung | Aufbau mit Seitenleiste, Unterhaltung und Arbeitsfläche. Stil eines modernen Browsers: durchscheinender Rahmen, darauf eine ruhige Inhaltskarte. Keine Browser-Tabs im Fensterrahmen |
| Schriften | IBM Plex Sans für die Oberfläche, OpenMono für Code, beide SIL OFL 1.1 |
| Dichte | mittel: 13 px Oberfläche, 14 px Chat, 12,5 px Code |
| Glas | nur Rahmen und Seitenleiste, 88 % deckend, sonst deckender Ersatz |
| Fenster | eine Karte mit 8 px Abstand und 10 px Rundung |
| Farben | neutral ohne Akzentfarbe, Start nach Systemeinstellung, Themes mit Editor |
| Chat | Verhalten wie in OpenCode, Diffs im neuesten Turn offen, alles andere als eine Zeile |
| Icons | Tabler, Linienstil |
| Bewegung | zwei Stufen zur Auswahl, dazu „Bewegung reduzieren“ |

## 1. Schrift und Dichte

### Schrift der Oberfläche

**Frage:** Welche frei lizenzierte Schrift bekommt die Oberfläche?

**Entschieden:** IBM Plex Sans.

**Grund:** Geist und Inter sind zu verbreitet. Die verglichenen runderen Schriften passten nicht. Plex Sans ist ähnlich neutral, hat aber kantigere Formen.

**Lizenz:** SIL OFL 1.1, `Copyright © 2017 IBM Corp. with Reserved Font Name "Plex"`. Die Dateien unverändert mitliefern. Eine veränderte Fassung, zum Beispiel mit reduziertem Zeichenumfang, dürfte den Namen „Plex“ ohne Erlaubnis nicht tragen. Geprüfter Stand: `@ibm/plex-sans` 2.0.0.

### Schrift für Code

**Frage:** Welche Schrift für Code, Diffs und Terminal, mit oder ohne Ligaturen?

**Entschieden:** OpenMono, Ligaturen aus und in den Einstellungen zuschaltbar.

**Grund:** Ausdrücklicher Wunsch. Ohne Ligaturen zeigt Code genau die Zeichen, die in der Datei stehen.

**Lizenz:** SIL OFL 1.1, Copyright Renzhi Li, Ahmed Hatem und Anomaly. Geprüfter Stand: [v1.002](https://github.com/anomalyco/openmono). Ligaturen steuert das OpenType-Merkmal `calt`. Sie gelten für Codeblöcke, Diffs und Dateien. Befehle, Freigaben und Terminals zeigen immer jedes Zeichen einzeln, damit niemand einen Befehl falsch liest.

Beide Lizenztexte werden mit der App ausgeliefert und in `THIRD_PARTY_NOTICES.md` genannt.

### Größen

**Frage:** Wie groß und dicht ist der Standard?

**Entschieden:** mittel. Die Schriftgröße bleibt einstellbar.

| Verwendung | Schrift | Größe / Zeile | Gewicht | Status |
|---|---|---|---|---|
| Oberfläche, Listen, Knöpfe | Plex Sans | 13 / 20 px | 400, Knöpfe 500 | Größe entschieden |
| Chattext | Plex Sans | 14 / 22 px | 400 | entschieden |
| Code und Diff | OpenMono | 12,5 / 20 px | 400 | Größe entschieden |
| Gedanken, aufgeklappt | Plex Sans | 13 / 20 px | 400 | abgeleitet |
| Nebentext, Gruppentitel | Plex Sans | 12 / 18 px | 400 | abgeleitet |
| Titel eines Threads | Plex Sans | 13 / 20 px | 500 | abgeleitet |
| Überschriften im Chat | Plex Sans | 16 / 24 px | 600 | abgeleitet |

Eine Listenzeile ist 30 px hoch (entschieden).

## 2. Glas

### Flächen und Stärke

**Frage:** Welche Flächen sind durchsichtig, und wie stark?

**Entschieden:** Rahmen und Seitenleiste sind aus Glas. Chat und Arbeitsfläche liegen auf einer deckenden Karte. Der Rahmen ist dezent, mit 88 % Deckkraft.

**Grund:** Der Hintergrund bleibt als Hauch sichtbar. Chat, Code und Diff-Farben hängen nie vom Hintergrund ab.

| Wert | Dunkel | Hell | Status |
|---|---|---|---|
| Rahmenfarbe | `#222222` | `#ECECEC` | entschieden (Neutral) |
| Deckkraft mit Glas | 88 % | 88 % | entschieden |
| Deckkraft ohne Glas | 100 % | 100 % | entschieden |
| Text auf dem Rahmen | `#EBEBEB` | `#1F1F1F` | abgeleitet |
| Nebentext auf dem Rahmen | `#B0B0B0` | `#555555` | abgeleitet |

Nebentext auf Glas braucht eigene Werte. Das Grau der Karte erreicht bei 88 % Deckkraft im ungünstigsten Fall nur 3,99:1 (dunkel über Weiß) und 3,44:1 (hell über Schwarz). Die Werte oben kommen auf mindestens 5,05:1 und 4,82:1.

Menüs, Befehlspalette und Dialoge sind deckend (abgeleitet). Glas liegt nie auf Glas.

### Ohne Glas

**Frage:** Was passiert bei reduzierter Transparenz und auf Systemen ohne Glas?

**Entschieden:** Auf jedem System das echte Systemglas, sonst derselbe Aufbau mit deckendem Rahmen in derselben Grundfarbe. Die Systemeinstellung hat immer Vorrang.

| System | Glas | Deckend |
|---|---|---|
| macOS | Systemmaterial hinter dem Fenster | „Transparenz reduzieren“ |
| Windows 11 ab 22H2 (Build 22621) | Systemhintergrund über DWM | ältere Versionen, Transparenzeffekte aus, Energiesparmodus, hoher Kontrast |
| Linux mit Wayland | Weichzeichnung des Compositors, sofern unterstützt | Compositor ohne Unterstützung oder Weichzeichnung aus |
| Linux mit X11 | keins | immer |

Rune bietet dafür `WindowBackdrop`, `SystemMaterial` und die Abfrage der reduzierten Transparenz. Die App fragt den tatsächlich aktiven Zustand ab und nicht nur die Plattform. Windows ersetzt den Hintergrund bei einem Fenster ohne Fokus selbst durch eine Vollfarbe. Windows und macOS tönen ihr Material zusätzlich, Wayland nicht.

## 3. Fenster und Seitenleiste

**Frage:** Karte oder flächig, welche Maße, und wie klappt die Seitenleiste ein?

**Entschieden:** eine gemeinsame Karte für Chat und Arbeitsfläche. Dazwischen liegt nur eine feine Linie. Eingeklappt bleibt eine schmale Symbolleiste stehen.

**Grund:** Wirkt wie ein moderner Browser und bleibt ruhiger als zwei getrennte Karten. Projekte und laufende Arbeit sind auch eingeklappt erreichbar.

| Maß | Wert | Status |
|---|---|---|
| Abstand der Karte oben, rechts und unten | 8 px | entschieden |
| Abstand zwischen Seitenleiste und Karte | 0 px, die Leiste hat innen 8 px | abgeleitet |
| Rundung der Karte | 10 px | entschieden |
| Rundung von Knöpfen, Listenzeilen und Feldern | 8 px | entschieden |
| Rundung von Menüs, Auswahllisten und Meldungen | 12 px, siehe [0017](0017-ruhige-bedienelemente.md) | abgeleitet |
| Seitenleiste offen | 260 px | entschieden |
| Seitenleiste eingeklappt | 52 px | entschieden |
| Rundung von Codeblöcken, Diffs und Befehlen | 8 px | abgeleitet |
| Rundung von Eingabefeld und Nachrichten | 10 px | abgeleitet |
| Rundung von Code im Text | 4 px | abgeleitet |
| Trennlinie in der Karte | 1 px | abgeleitet |
| Kopfzeile in der Karte | 44 px | abgeleitet |
| Knopf und Feld | 28 px hoch, 10 px Innenabstand, siehe [0017](0017-ruhige-bedienelemente.md) | abgeleitet |
| Fläche in der Symbolleiste | 36 × 36 px | abgeleitet |
| Abstände | 4, 8, 12, 16, 24 px | abgeleitet |

Die Fensterecken kommen vom Betriebssystem.

## 4. Farben

### Hell und dunkel

**Frage:** Womit startet die App?

**Entschieden:** mit der Einstellung des Betriebssystems. Hell und dunkel lassen sich fest wählen.

### Grundton und Akzent

**Frage:** Welcher Grundton und welcher Akzent?

**Entschieden:** reines Grau, Schwarz und Weiß ohne farbigen Akzent. Die Oberfläche muss sich nicht am Logo orientieren. Persönliches kommt über Themes.

**Grund:** Keine auffällige Akzentfarbe. Die Hauptaktion hebt sich durch Helligkeit ab. Laufende Arbeit zeigt ein Ladekreis und kein farbiger Punkt.

Das ersetzt das warme Rot aus Abschnitt 8 des Plans.

Das Theme „Monochrom“ ist der Standard:

| Rolle | Dunkel | Hell | Status |
|---|---|---|---|
| Rahmen | `#222222` | `#ECECEC` | entschieden |
| Karte | `#161616` | `#FFFFFF` | entschieden |
| Text | `#EBEBEB` | `#1F1F1F` | entschieden |
| Nebentext auf der Karte | `#9C9C9C` | `#6B6B6B` | entschieden |
| Linie | Weiß 10 % | Schwarz 12 % | abgeleitet |
| Codefläche, Kopfzeile von Blöcken | Weiß 4 % | Schwarz 3 % | abgeleitet |
| Eigene Nachricht, Code im Text, aktiver Tab | Weiß 8 % | Schwarz 6 % | abgeleitet |
| Ausgewählte Zeile in der Seitenleiste | Weiß 11 % | Weiß 69 % | abgeleitet |
| Hauptaktion, Fläche | `#EBEBEB` | `#1F1F1F` | entschieden |
| Hauptaktion, Schrift | `#161616` | `#FFFFFF` | entschieden |
| Fehlertext | `#FF8A8A` | `#B3261A` | abgeleitet |

Kontrast auf der Karte: Text 15,2:1 und 16,5:1, Nebentext 6,6:1 und 5,3:1, Fehlertext 8,0:1 und 6,5:1. Fehler haben immer zusätzlich ein Symbol und Text.

Rune's Kit hat darunter noch eine blassere Schrift, in der es die Erklärzeile eines Menüeintrags, Tastenkürzel, Zeilennummern und „13 unveränderte Zeilen“ schreibt, und hält sie nur auf 3:1. Auf einem Menü waren das dunkel 3,7:1 und hell 3,0:1. Crucible hält auch sie auf 4,5:1, auf der Karte, auf dem, was sich öffnet, und auf Code (abgeleitet).

**Mehr Kontrast auf Wunsch des Systems (abgeleitet):** Verlangt das System mehr Kontrast („Kontrast erhöhen“ unter macOS, ein Kontrast-Theme unter Windows, „Hoher Kontrast“ unter GNOME), behält das Theme seine Farben und macht drei Dinge stärker: Nebentext rückt halb zur Textfarbe, Linien rücken ein Drittel dorthin, und die blasseste Schrift wird auf 7:1 gehalten. Das Kit verstärkt seine eigenen Kanten und hält die Farben im Code ebenfalls höher. Die Farben eines Kontrast-Themes von Windows selbst übernimmt Crucible noch nicht.

**Kontrast-Theme des Systems (abgeleitet):** Bringt das System eigene Farben mit (Windows: Einstellungen › Barrierefreiheit › Kontrastdesigns), zeichnet Crucible mit ihnen, und vom gewählten Theme bleibt nichts. Ein Kontrast-Theme kennt einen Grund und eine Schriftfarbe: Rahmen und Karte sind das Fenster, Nebentext ist Text. Die Hauptaktion nimmt die Farbe der Auswahl und die Schrift darauf. Jede Kante (Gruppen, Felder, Knöpfe, Menüs, Schalter) nimmt die Farbe, die das System der Kante eines Knopfs gibt. Was angehoben, gewählt oder gezeigt ist, ist das Fenster mit etwas Textfarbe darin (16, 24 und 12 %), damit darauf dieselbe Schriftfarbe lesbar bleibt; die Farbe der Auswahl dafür zu nehmen, hätte an jeder dieser Stellen eine zweite Schriftfarbe verlangt. Glas, Schatten und Lichtkanten fallen weg. Rot, Grün, Fehler und Warnung bleiben unterscheidbar und werden auf dem Fenster lesbar gehalten. Zwei Szenen (`contrast-night`, `contrast-desert`) zeigen es mit den Farben von „Nachthimmel“ und „Wüste“.

**Nebentext auf der gezeigten Zeile (abgeleitet):** Die Zeile, auf der Tastatur oder Zeiger stehen, ist in Palette und Befehlsliste deutlich heller als ihr Grund (17 % der Textfarbe im Dunklen). Nebentext hielt darauf nur 4,0:1, ebenso die Schrift auf den Tasten, die denselben Grund haben. Das Theme führt dafür eine eigene Farbe, die auf diesem Grund 4,5:1 hält (7:1, wenn das System mehr Kontrast verlangt). Wo der Nebentext das schon hält, bleibt sie bei ihm.

**Farben, die etwas sagen, dort lesbar, wo sie stehen (abgeleitet):** Die Farbe des Themes, Rot und Grün der Zeilenzahlen, Fehlerrot und Warngelb waren nur gegen die Karte geprüft, Rot und Grün gar nicht. Sie stehen aber auch auf helleren Gründen: ein Zustand wie „Verbunden“ in einer Gruppe, die Zahlen im gewählten Reiter, ein Fehler in einem Feld. Die rote Zahl im gewählten Reiter hielt im Dunklen 4,0:1, in Grove schon auf der Karte nur 4,2:1. Jede dieser Farben wird jetzt so weit zur Textfarbe gerückt, bis sie auf der Karte und auf ihrem hellsten Grund 4,5:1 hält. Im Standard-Theme wird das Rot der Zahlen im Dunklen dadurch etwas heller (von `#ff2e3f` gezeichnet zu etwa `#fd5664`), die Farbe des Themes geringfügig. Die Farben in den Codezeilen des Diffs bleiben, wie sie sind.

**Was sich drücken lässt, misst mindestens 24 × 24 Punkt (abgeleitet, WCAG 2.2, 2.5.8):** Das gilt für Knöpfe, Links, Tabs, Kästchen und Schalter. Wo das Zeichen kleiner bleiben soll, wächst nur die Fläche, die den Zeiger nimmt, und das Zeichen bleibt an seinem Platz. Ausgenommen sind zwei Fälle, die die Regel selbst ausnimmt: was in einer Codezeile steht (das Plus am Zeilenrand und „Abschnitt verwerfen“ im Diff sind so hoch wie die Zeile, 20 Punkt), und der Knopf, mit dem das Kit einen Dialog schließt (20 × 20 Punkt, allein in seiner Ecke). Ein Test geht jede Szene durch.

### Code und Diff

**Frage:** Wie bunt ist Code?

**Entschieden:** farbig wie in T3 Code und OpenCode.

**Abgeleitet:** Grundlage ist [`@pierre/theme`](https://github.com/pierrecomputer/pierre) 2.1.0, das auch T3 Code verwendet. Es steht unter Apache 2.0. Lizenz und `NOTICE.md` kommen mit. Das Theme von OpenCode wird nicht übernommen.

| Rolle | Dunkel | Hell |
|---|---|---|
| Schlüsselwort | `#FF678D` | `#B12251` |
| Text in Anführungszeichen | `#5ECC71` | `#106A2B` |
| Funktion | `#9D6AFB` | `#693ACF` |
| Typ | `#D568EA` | `#912BA7` |
| Zahl, Konstante | `#68CDF2` | `#0B5267` |
| Variable | `#FFA359` | `#8F4E17` |
| Kommentar | `#8A8A8A` | `#5C5C5C` |
| Satzzeichen | `#8A8A8A` | `#4B4B4B` |
| Diff, Zahl neu | `#0DBE4E` | `#0F7A4E` |
| Diff, Zahl entfernt | `#FF2E3F` | `#D52C36` |
| Diff, Balken neu / entfernt | `#0DBE4E` / `#FF2E3F` | `#18A46C` / `#D52C36` |
| Diff, Zeile neu | `#0DBE4E` 10 % | `#18A46C` 10 % |
| Diff, Zeile entfernt | `#FF2E3F` 10 % | `#D52C36` 8 % |

Abweichungen vom Original: Die hellen Syntaxfarben sind nach dem Verfahren von T3 Code abgedunkelt, weil einige Originalwerte auf Weiß nur etwa 3:1 erreichen. Im dunklen Modus sind Kommentare und Satzzeichen von `#737373` und `#636363` auf `#8A8A8A` angehoben (5,2:1).

### Themes

**Frage:** Wie weit gehen Themes in 1.0?

**Entschieden:** die Themes aus T3 Code und ein Editor für eigene Themes. Statt „T3 Chat“ gibt es das eigene Theme „Monochrom“.

**Grund:** Ein guter Anfang ohne eigene Entwurfsarbeit. „T3 Chat“ ist ein fremder Markenname.

Damit gibt es fünf Themes: Monochrom (Standard), Grove, Ocean, Ember und Iris. Jedes hat eine helle und eine dunkle Fassung.

| Theme | Modus | Rahmen | Karte | Text | Nebentext | Linie | Hauptaktion | Schrift darauf |
|---|---|---|---|---|---|---|---|---|
| Grove | dunkel | `#21362B` | `#1B2821` | `#FFFAFF` | `#919595` | `#415F4F` | `#69D69A` | `#241523` |
| Grove | hell | `#E2EDE7` | `#F3F7F4` | `#241523` | `#746C73` | `#CBD5D1` | `#1B7D50` | `#FFFAFF` |
| Ocean | dunkel | `#1E2D3B` | `#17212B` | `#FFFAFF` | `#8D8F97` | `#405567` | `#70B9EE` | `#241523` |
| Ocean | hell | `#E4ECF2` | `#F5F7F8` | `#241523` | `#746C75` | `#CDD4DC` | `#2672AF` | `#FFFAFF` |
| Ember | dunkel | `#39281F` | `#291E1A` | `#FFFAFF` | `#968E8F` | `#664C3F` | `#F09A64` | `#241523` |
| Ember | hell | `#F3EAE5` | `#F9F7F5` | `#241523` | `#766C74` | `#DDD2CE` | `#AE552A` | `#FFFAFF` |
| Iris | dunkel | `#272139` | `#1D1929` | `#FFFAFF` | `#8E8A95` | `#4D4366` | `#9D7DF2` | `#241523` |
| Iris | hell | `#EDEAF4` | `#F8F7F9` | `#241523` | `#766C76` | `#D6D1DE` | `#7253B9` | `#FFFAFF` |

Quelle: [T3 Code](https://github.com/pingdotgg/t3code), `packages/shared/src/themePalettes.ts`, Commit `36d4d711b79c73eb33131944f73ea4a8c6156484`, MIT, `Copyright (c) 2026 T3 Tools Inc.` Die Werte sind von OKLCH nach sRGB umgerechnet. Die übrigen Rollen stehen in derselben Datei. Der Lizenzhinweis kommt in `THIRD_PARTY_NOTICES.md`.

Text, Nebentext und Hauptaktion dieser vier Themes erreichen auf ihrer Karte mindestens 4,5:1. Nebentext steht aber auch in Feldern und in dem, was sich öffnet, und dort kommt der Wert aus T3 Code dunkel nur auf 3,5:1 und hell auf 4,3:1. Crucible verschiebt ihn deshalb so weit zur Textfarbe, dass er auch auf einem Feld 4,5:1 erreicht (abgeleitet):

| Theme | Dunkel | Hell |
|---|---|---|
| Grove | `#A7A9AA` | `#70686F` |
| Ocean | `#A4A4AC` | `#706871` |
| Ember | `#ABA4A5` | `#726870` |
| Iris | `#A5A0AA` | `#726872` |

Auf Glas braucht jedes Theme wie Monochrom einen eigenen Nebentext (abgeleitet):

| Theme | Dunkel | Hell |
|---|---|---|
| Grove | `#BDBDBF` | `#5C525B` |
| Ocean | `#B6B6BC` | `#5D535D` |
| Ember | `#BBB4B6` | `#5E535D` |
| Iris | `#B0ACB5` | `#5E535E` |

Das ist jeweils der Nebentext aus T3 Code, so weit zur Textfarbe verschoben, dass er auch vor rein weißem und rein schwarzem Hintergrund mindestens 4,5:1 erreicht. Codefarben, Fehler und Hinweise sind in allen Themes gleich und werden nur dort genauso verschoben, wo sie auf einer Karte schlechter lesbar wären.

**Editor (abgeleitet):** Ein eigenes Theme beginnt als Kopie des gewählten und hat wie jedes andere eine helle und eine dunkle Fassung. Einstellbar sind Rahmen, Karte, Text, Nebentext, Nebentext im Rahmen, Linien, Hauptaktion und deren Schrift. Alles Weitere ergibt sich daraus. Eine exportierte Datei ist JSON mit `version`, `name`, `dark` und `light`, die Farben stehen als `#rrggbb` darin. Eine Datei mit unbekannter Version oder ungültiger Farbe wird abgelehnt.

Der Editor prüft den Kontrast und warnt unter 4,5:1 (abgeleitet). Nebentext prüft er auf der Karte und auf einem Feld. Alle Farben im Code laufen über benannte Rollen, nie über feste Werte.

## 5. Chat

**Frage:** Wie erscheinen Gedanken, Werkzeuge, Befehle und Diffs, und wie breit ist der Text?

**Entschieden:** Das Verhalten folgt OpenCode. Fertige Schritte stehen als eine Zeile da, nur Diffs sind offen. Der Text ist höchstens 736 px breit und per Einstellung breiter.

**Grund:** Der Verlauf bleibt kurz, Änderungen sind trotzdem sofort sichtbar. OpenCode klappt Änderungen in der Voreinstellung ein. Hier gilt die eigene Auswahl: Diffs offen.

| Element | Standard | Darstellung |
|---|---|---|
| Laufende Gedanken | eine Zeile | „Denkt nach“ mit Schimmer und der letzten Überschrift der Gedanken. Aufklappen zeigt den Text live |
| Fertige Gedanken | eingeklappt | „Gedacht“, Überschrift und Dauer. Aufgeklappt in Nebentextfarbe mit Linie links, 12 px eingerückt. Direkt aufeinanderfolgende Gedanken sind eine Zeile |
| Lesen und Suchen | zusammengefasst, eingeklappt | grauer Satz ohne Symbol, zum Beispiel „3 Dateien gelesen, 2 Suchen“ |
| Befehle | eingeklappt | Befehl in OpenMono, Dauer rechts. Fehlgeschlagene Befehle klappen von selbst auf |
| Ältere Turns | eingeklappt | „48 s gearbeitet“, darunter die Antwort. Aufklappen zeigt alle Schritte und Diffs |
| Dateiänderungen im neuesten Turn | offen | Rahmen mit Dateiname, Ordner, `+` und `−`, darunter der Diff |
| Subagenten | eigene Zeile | nie in einer Zusammenfassung versteckt |
| Codeblöcke im Text | offen | Codefläche, 8 px Rundung, Kopierknopf beim Zeigen |
| Eigene Nachricht | offen | rechts, gefüllte Fläche, höchstens 85 % der Textbreite |
| Antwort | offen | ohne Fläche, volle Textbreite |

Die eingeklappten älteren Turns und die Schritte ohne Symbol kamen am 19.12.2026 dazu, siehe [0002, Abschnitt 8](0002-ansichten.md#8-verlauf-freigaben-fragen-fehler).

Regeln:

- Was von Hand auf- oder zugeklappt wurde, bleibt so.
- Auf- und Zuklappen verschiebt die Leseposition nicht.
- Eine aufklappbare Zeile ist 28 px hoch, die Kopfzeile eines Blocks 32 px (abgeleitet).
- Diffs sind einspaltig: Zeilennummer, 2 px Balken links, getönte Zeile, keine eigene Spalte für `+` und `−` (abgeleitet). Die geteilte Ansicht gehört in die Arbeitsfläche.
- Dateien und Suchtreffer bleiben auch in der Zusammenfassung per Klick erreichbar.

Übernommen wird das Verhalten. Code, Marken und Themes von OpenCode kommen nicht mit.

## 6. Icons

**Frage:** Welcher Symbolsatz?

**Entschieden:** [Tabler Icons](https://github.com/tabler/tabler-icons), Linienstil.

**Grund:** Große Auswahl und etwas kantigere Formen, passend zu Plex Sans.

**Lizenz:** MIT, `Copyright (c) 2020-2026 Paweł Kuna`. Geprüfter Stand: `@tabler/icons` 3.60.0. Nur verwendete Symbole mitliefern.

| Verwendung | Größe | Status |
|---|---|---|
| Listen, Knöpfe, Chat | 16 px | abgeleitet |
| Schmale Symbolleiste | 18 px | abgeleitet |
| Linienstärke im 24er-Raster | 1,75 | abgeleitet, so im Vergleich gezeigt |

Symbole übernehmen die Textfarbe. Symbole ohne Beschriftung bekommen einen Namen für Screenreader und einen Hinweis beim Zeigen.

## 7. Bewegung

**Frage:** Wie viel Bewegung?

**Entschieden:** eine Einstellung mit den Stufen „Ruhig“ und „Lebendig“. „Bewegung reduzieren“ im System schaltet beide ab.

**Grund:** Beide Varianten sind gewünscht.

| Übergang | Ruhig | Lebendig | Reduziert |
|---|---|---|---|
| Farbe beim Zeigen und Drücken | 120 ms | 120 ms (abgeleitet) | sofort |
| Auf- und Zuklappen | 200 ms, ohne Nachschwingen | 300 ms, federnd | sofort |
| Seitenleiste | 220 ms | 300 ms, federnd | sofort |
| „Denkt nach“ | Schimmer | Schimmer | stehender Text |
| Ladekreis | dreht sich | dreht sich | stehendes Symbol mit Text |

Die Zeiten für „Ruhig“ und die 300 ms für „Lebendig“ sind entschieden, die Verteilung auf einzelne Übergänge ist abgeleitet. Dauerhafte Bewegung gibt es nur bei laufender Arbeit. Im Leerlauf entsteht keine dauernde GPU-Last, wie im Plan gefordert.

## 8. Offen

1. **Standardstufe der Bewegung.** Vorschlag: „Ruhig“.
2. **Systemmaterial je Plattform.** Auf macOS stehen in Rune mehrere Materialien zur Wahl, auf Windows Mica, Mica Alt und Acrylic. Vorschlag für Windows: Acrylic, weil Mica nur das Hintergrundbild einfärbt. Am echten Gerät vergleichen.
3. **Wirkung der 88 %.** Der Wert stammt aus einem gezeichneten Entwurf. Weil macOS und Windows selbst tönen, kann die Deckkraft dort angepasst werden müssen.
4. **Nebentext auf Glas** für Grove, Ocean, Ember und Iris. Entschieden, siehe Abschnitt 4.
5. **Fensterknöpfe.** Auf macOS brauchen sie in Originalgröße mehr als die 52 px der eingeklappten Leiste. Mögliche Lösungen: Knöpfe über den Anfang der Karte legen oder die Leiste dort breiter machen. Auf Windows und Linux ist die Lage im Rahmen oder in der Karte offen.
6. **Umfang des Theme-Editors.** Entschieden, siehe Abschnitt 4.
7. **Arbeitsfläche:** Mindest- und Startbreite, Verhalten in schmalen Fenstern. Vorläufige Werte in [0002, Abschnitt 16](0002-ansichten.md#16-platzmangel).

## Auswirkungen auf den Plan

Der [Plan](../plan.md) ist angepasst. Geändert wurde:

- Abschnitt 8, „Farbe“: Das warme Rot für Hauptaktion und laufende Arbeit entfällt.
- Abschnitt 8, „ohne Texturen und Effekte“: Das Glas am Rahmen ist die Ausnahme.
- Abschnitt 8, „feste Seitenleiste“: Sie lässt sich zur Symbolleiste einklappen.
- Abschnitt 14, Punkt 4 „Farben der Oberfläche“: entschieden.
- Themes und Theme-Editor gehören zum Umfang von 1.0.
