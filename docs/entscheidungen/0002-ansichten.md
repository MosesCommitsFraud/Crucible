# 0002: Ansichten und Bedienung

Stand 19.12.2026. Baut auf [0001](0001-design.md) auf und verwendet dessen Schriften, Farben und Maße.

**Auftrag:** T3 Code, OpenCode und DevBench genau durchsehen und daraus ein stimmiges Gesamtdesign zusammenfügen, sauber wie der Browser Ardia. Nutzung und Seitenleiste sollen sich an T3 Code orientieren, Diffs an OpenCode und T3 Code.

**Status:** Am 19.12.2026 vorläufig angenommen und damit Grundlage für den Bau. Einzelheiten werden später verfeinert. Gezeichnet ist alles außer den Punkten in [Abschnitt 16](#16-offen), gebaut ist nichts.

Alle px-Angaben sind logische Pixel bei 100 % Skalierung.

## Kurzfassung

| Bereich | Entscheidung |
|---|---|
| Grundsatz | Zeilen statt Karten, jede Information an einem Ort, Farbe nur für Zustände |
| Seitenleiste | nach Projekt gruppiert, zwei Zeilen je Thread, umschaltbar auf Zustand |
| Modell und Aufwand | ein Knopf, ein Fenster, darin auch Allein, Mit Advisor und Team |
| Infos zum Thread | eine Spalte mit 280 px rechts im Chat, bei offener Arbeitsfläche ein Menü |
| Subagenten | Zeile im Verlauf, Liste in den Infos, ganzer Verlauf in der Arbeitsfläche |
| Issues und Pull Requests | eine gemeinsame Form: Liste 440 px, Detail daneben |
| Worktrees | Speicherplatz je Worktree mit Auswahl und Löschen |
| Nutzung | Limits, Verlauf, Tabelle, ohne Kacheln |

## 1. Regeln gegen Beliebigkeit

Diese Regeln gelten für jede neue Ansicht.

1. **Zeilen statt Karten.** Listen, Einstellungen und Kennzahlen stehen auf der Fläche und sind durch Abstand oder eine feine Linie getrennt. Einen Rahmen bekommen nur Diffs, das Eingabefeld und Stellen, die eine Antwort brauchen. Kein Rahmen im Rahmen, außer einer Codefläche.
2. **Farbe nur für Zustände.** Bernstein heißt „du bist dran“, Rot heißt Fehler. Grün und Rot gibt es sonst nur in Diffs und im Terminal. Erfolg ist ein graues Häkchen. Diagrammlinien dürfen je Anbieter eine Farbe haben.
3. **Ein Zustand ist ein Wort oder ein Symbol.** Keine gefüllten Pillen, keine bunten Labels.
4. **Jede Information hat einen Ort.** Der Branch steht in den Infos und nicht zusätzlich unter dem Eingabefeld.
5. **Eine gefüllte Hauptaktion je Bereich.** Alles andere ist Text oder hat einen feinen Rand.
6. **Keine Dekoration.** Keine Verläufe, kein Leuchten, keine Texturen, keine Illustrationen in leeren Ansichten, keine Vorschlagskacheln.
7. **Keine gesperrten Großbuchstaben** und keine Anbieterlogos. Gruppen heißen schlicht „Claude“, „Codex“, „OpenCode“.
8. **Ein Symbol nur, wenn es etwas unterscheidet.** Menüeinträge, die schon eindeutig heißen, brauchen keins.
9. **Zahlen** haben gleich breite Ziffern und stehen rechtsbündig. Unbekanntes heißt „unbekannt“ und nicht 0.
10. **Text** nennt, was passiert. „Mergen geht, sobald alle Checks grün sind“ statt eines gesperrten Knopfes ohne Grund.

## 2. Bausteine

| Baustein | Maß |
|---|---|
| Zeile | 30 px, 8 px Rundung, 8 px Innenabstand |
| Zeile mit zwei Textzeilen | 52 px in Listen, 50 px in der Seitenleiste. Oben 13 px, unten 12 px |
| Schritt im Verlauf | 28 px |
| Knopf | 30 px, klein 24 px mit 6 px Rundung |
| Symbolknopf | 28 × 28 px |
| Kopfzeile | 44 px, zweite Leiste in der Arbeitsfläche 36 px |
| Menü | 10 px Rundung, 4 px Innenabstand, Zeilen darin 6 px Rundung |
| Fläche beim Zeigen | Weiß 6 % dunkel, Schwarz 4 % hell |
| Ausgewählte Zeile auf der Karte | Weiß 8 % dunkel, Schwarz 6 % hell |
| Menüfläche | `#1E1E1E` dunkel, `#FFFFFF` hell |
| Balken | 4 px, neutral |
| Ladekreis | 12 px, Strich 1,5 px |

Neue Farben:

| Rolle | Dunkel | Hell | Kontrast auf der Karte |
|---|---|---|---|
| „Du bist dran“, auf der Karte | `#E0B060` | `#865800` | 9,1:1 und 6,2:1 |
| „Du bist dran“, auf dem Rahmen | `#F0C67E` | `#744C00` | |
| Fehler, auf dem Rahmen | `#FFB3B3` | `#9E1F15` | |
| Diagramm, Claude | `#D97757` | `#B85432` | 5,8:1 und 4,8:1 |
| Diagramm, Codex | Textfarbe | Textfarbe | |
| Diagramm, OpenCode | `#5B9BBD` | `#3A7897` | 5,9:1 und 4,9:1 |

Die Werte für den Rahmen erreichen auch bei 88 % Deckkraft über Weiß oder Schwarz mindestens 4,6:1, ausgewählte Zeilen eingeschlossen.

## 3. Seitenleiste

Vorbild sind die Projektordner aus T3 Code. DevBench hat Projektgruppen und zweizeilige Threads schon als Standard.

- **Oben:** Suche, Filter, neuer Thread. Darunter „Wartet auf dich“ mit Anzahl. Dort stehen alle offenen Freigaben und Fragen aller Threads, auch die von Subagenten.
- **Projekt:** Anfangsbuchstabe, Name, Pfeil. Eingeklappt zeigt es die Anzahl.
- **Thread:** Titel und rechts genau ein Zustand, darunter Branch und Nummer des Pull Requests.
- **Zustand:** Laufzeit mit Ladekreis, „Freigabe“, „Frage“, „Fehler“ oder die Zeit seit der letzten Arbeit. Beim Zeigen stehen an derselben Stelle die Aktionen, ohne dass sich etwas verschiebt.
- **Darunter:** „Zurückgestellt“ und „Erledigt“.
- **Unten:** Issues, Pull Requests, Nutzung, Maschinen, Einstellungen.
- **Nach Zustand gruppieren** ist im Filter und in den Einstellungen wählbar. Dann steht vorn, was dich braucht, danach „Arbeitet“.
- **Eingeklappt:** Symbolleiste aus 0001. Ein Punkt am Projekt zeigt, dass etwas auf dich wartet. Unter macOS liegen die Fensterknöpfe dann am Anfang der Karte.

## 4. Eingabefeld

- Links `+`, rechts Modell mit Aufwand, Freigabestufe und Senden. Sonst nichts.
- Senden wird zu Stopp, solange der Agent läuft und das Feld leer ist.
- Rechner, Arbeitsort und Ausgangsbranch stehen nur beim neuen Thread unter dem Feld. Danach stehen sie in den Infos.
- Eingereihte Nachrichten stehen gestrichelt am Ende des Verlaufs, also dort, wo sie landen. Aktionen: „Jetzt senden“, „Bearbeiten“, „Entfernen“.

### Modell und Aufwand

Ein Fenster, 500 px breit und immer gleich hoch, öffnet nach oben.

- **Oben:** Allein, Mit Advisor, Team. Das fasst die getrennte Auswahl aus Abschnitt 6.8 des Plans mit der Modellauswahl zusammen.
- **Links:** Suche und Modelle nach Anbieter. Lokale Modelle stehen mit Rechnername dabei.
- **Rechts, 190 px:** Aufwand, darunter „Schnell“ und Kontextgröße.
- Nach der Modellwahl bleibt das Fenster offen und springt zum Aufwand. ↑ und ↓ wechseln die Zeile, ← und → die Spalte, Esc schließt.
- **Team:** Vorlage, Modell je Rolle und Budget an derselben Stelle.
- Der Knopf zeigt danach „Opus 5.5 Hoch“ oder „Team Ausgewogen“.

### Freigabestufe

Immer sichtbar, mit Wort. Das Menü zeigt alle fünf Stufen mit je einer Zeile Erklärung. Voreingestellt ist „Überwacht“.

## 5. Infos zum Thread

Eine Spalte mit 280 px rechts neben dem Chat, ohne eigenen Rahmen und ohne Schatten. Ist die Arbeitsfläche offen, erscheint derselbe Inhalt als Menü unter dem Knopf in der Kopfzeile.

| Reihenfolge | Inhalt |
|---|---|
| 1 | Arbeitsort, Branch, Änderungen mit `+` und `−` |
| 2 | Pull Request mit einem Zustand und genau einer Aktion, verknüpftes Issue |
| 3 | Aufgaben mit Anzahl |
| 4 | Subagenten oder Team, mit Laufzeit und letztem Schritt |
| 5 | Kontext mit Balken |

- Leere Abschnitte fehlen ganz.
- Aktion am Pull Request nach Vorrang: Konflikt lösen, Beheben, Bereit melden, Mergen.
- Im Team zeigt Abschnitt 4 auch Orchestrator, Advisor und Verbrauch. Das ersetzt die eigene Leiste über der Unterhaltung aus Abschnitt 6.8 des Plans.

## 6. Subagenten

- **Im Verlauf** eine Zeile: Aufgabe, Modell, letzter Schritt, Laufzeit, Zustand.
- **In den Infos** die Liste, auch mit fertigen Subagenten.
- **Ein Klick** öffnet den ganzen Verlauf in der Arbeitsfläche. Oben stehen Modell, Aufwand, Ort, Laufzeit und „Stoppen“, dann der Auftrag.
- Crucible-Subagenten haben unten „Schreiben“. Native Subagenten sind nur lesbar, dort entfällt der Knopf.
- „Stoppen“ fragt im Knopf selbst nach: Der erste Klick macht daraus drei Sekunden lang „Wirklich stoppen?“.
- Freigaben und Fragen eines Subagenten erscheinen auch im Elternthread, mit dem Namen des Subagenten.

## 7. Arbeitsfläche und Diff

Tabs: Diff, Terminal, Browser, geöffnete Subagenten, Pull Request, Dateien, Bildschirm einer Maschine. `+` zeigt dieselbe Liste mit je einem Buchstaben als Kürzel.

- **Diff:** einspaltig, umschaltbar auf geteilt. Quelle links, seltene Optionen in einem Menü.
- Balken links 2 px, geänderte Wörter kräftiger hinterlegt, unveränderte Zeilen als aufklappbare Zeile mit Anzahl.
- Neue Dateien stehen ohne grüne Fläche da, weil sonst alles grün wäre.
- Kommentare an Zeilen werden gesammelt und gemeinsam an den Agenten geschickt.
- **Terminal:** eigener Tab, teilbar, Auswahl lässt sich an den Agenten geben.
- **Browser:** Solange der Agent bedient, steht unten, was er tut, daneben „Steuerung übernehmen“.

Werte im Diff:

| Rolle | Dunkel | Hell |
|---|---|---|
| Zeile neu | `#0DBE4E` 10 % | `#18A46C` 10 % |
| Zeile entfernt | `#FF2E3F` 10 % | `#D52C36` 8 % |
| Wort neu | `#0DBE4E` 25 % | `#18A46C` 24 % |
| Wort entfernt | `#FF2E3F` 28 % | `#D52C36` 15 % |

Im dunklen Modus werden Syntaxfarben auf markierten Wörtern zur Hälfte mit der Textfarbe gemischt. Violett käme dort sonst nur auf 2,8:1, gemischt sind es 4,9:1.

## 8. Verlauf: Freigaben, Fragen, Fehler

- **Freigabe** an der Stelle, an der sie entsteht: Befehl, Ort, Grund, „Ablehnen“ und „Erlauben“. „Erlauben“ gilt einmalig.
- **Frage** am Eingabefeld, Antworten mit 1 bis 9 oder als eigener Text.
- **Plan** mit „Ändern“ und „Plan umsetzen“.
- **Fehler, Limit, schlafender Server, Vorbereitung eines Worktrees:** immer eine Zeile mit Symbol, Text und einer Aktion. Kein farbiger Kasten.
- Lief ein Schritt auf einem anderen Rechner, steht dessen Name in der Zeile.

## 9. Issues und Pull Requests

Beide nutzen dieselbe Form: links die Liste, rechts das Detail.

**Issues**

- Eine Zeile zeigt Titel, Nummer, Projekt, Labels und Alter. „in Arbeit“ mit Ladekreis heißt, dass ein Thread daran arbeitet.
- Labels sind Text ohne Farbe.
- „Daran arbeiten“ öffnet einen neuen Thread mit verknüpftem Issue und eigenem Worktree. Abgeschickt wird erst von dir.
- Mehrere markieren: Unten erscheint „Je einen Agenten starten“.
- Neues Issue: Dialog mit Vorlage des Repos, Titel, Feldern, Labels und Zuweisung. „Erstellen und daran arbeiten“ ist die zweite Aktion.

**Pull Requests**

- Gruppen: Deine, Zum Review, Andere. Rechts steht genau ein Zustand, der wichtigste zuerst: Check fehlgeschlagen, Konflikt, Änderungen verlangt, Wartet auf dich, Checks laufen, Entwurf, Bereit zum Mergen.
- Tabs: Übersicht, Commits, Dateien, Checks.
- **Checks:** fehlgeschlagene zuerst und aufgeklappt, mit Fehlermeldung und Ausschnitt aus dem Log. Dazu „Ganzes Log“, „Neu starten“, „Auf GitHub“.
- Die Hauptaktion richtet sich nach dem Zustand, hier „Check beheben“. Mergen steht unten mit dem Grund, falls es noch nicht geht.
- „Auschecken“ erklärt beide Wege: eigener Worktree oder dieses Repo.

## 10. Worktrees und Speicher

Einstellungen → Speicher, umgesetzt nach Abschnitt 7.12 des Plans.

- Tabelle: Worktree, Thread mit Zustand, Balken, Größe, zuletzt benutzt. Größte zuerst.
- Vorausgewählt sind nur Worktrees, deren Build-Ordner sicher löschbar sind. Gesperrte nennen den Grund.
- Hauptaktion „Build-Ordner löschen“, daneben „Ganze Worktrees entfernen“.
- Umschalter: Worktrees, Projekte, App-Daten.

## 11. Nutzung

- **Limits** zuerst: Anbieter, Zeitraum, Balken, Rest, Rücksetzung. Der Strich im Balken zeigt, wie viel vom Zeitraum vorbei ist. Reicht der Balken über den Strich hinaus, ist das Limit vor der Rücksetzung erreicht, wenn es so weitergeht. Ab 85 % wird die Zahl bernsteinfarben.
- **Verlauf:** Linien mit 1,5 px, feines Raster, ohne gefüllte Flächen. Links die Summe als „Gegenwert in API-Preisen“ und der Anteil je Anbieter.
- **Tabelle** nach Modell, Projekt, Thread, Rolle oder Rechner.

## 12. Maschinen

- Je Maschine Name, Zustand als Wort und eine sichtbare Aktion. CPU, Speicher, Platte und GPU als Zeilen mit Balken.
- VMs stehen eingerückt unter ihrem Server.
- Rechte für Agenten als vier Schalter: Status lesen, Befehle und Dateien, Strom, Bildschirm bedienen. Alle sind am Anfang aus.

## 13. Übrige Ansichten

- **Neuer Thread:** Projektwahl und Eingabefeld in der Mitte, sonst leer.
- **Befehlspalette:** 560 px, Threads, Issues, Pull Requests und Aktionen in einer Liste.
- **Einstellungen:** Die Navigation ersetzt die Seitenleiste. Eine Zeile je Einstellung, das Bedienelement rechts.
- **Löschen und Archivieren:** Rückgängig statt Nachfrage, solange sich der Schritt wirklich zurücknehmen lässt. Das gilt nicht für Dateien auf der Platte.

## 14. Platzmangel

| Breite der Karte | Verhalten |
|---|---|
| ab 1040 px | Chat und Infospalte nebeneinander |
| darunter | Infos als Menü |
| Arbeitsfläche | Start 600 px, mindestens 400 px, der Chat behält mindestens 400 px |
| kein Platz für beide | Arbeitsfläche liegt über dem Chat |

In der Kopfzeile entfällt zuerst der Projektname, dann wird der Titel gekürzt. Im Eingabefeld entfällt zuerst das Wort der Freigabestufe, dann der Aufwand. Senden bleibt immer.

## 15. Was woher kommt

Übernommen werden Verhalten und Aufbau, kein Code, keine Marken und keine Themes.

| Quelle | Übernommen | Weggelassen |
|---|---|---|
| T3 Code, `bc53b79` | ein Knopf für Modell und Aufwand, feste Höhe, Infos mit einer Aktion je Pull Request, eingereihte Nachrichten im Verlauf, Aufbau der Nutzungsseite, Projektordner | Anbieterleiste, Favoriten und „NEW“ im Modellfenster, 16 einstellbare Infopunkte, dieselbe Information an mehreren Orten, blaue Hauptfarbe |
| OpenCode, `0ec852c` | Diff mit schmalem Balken und Wortmarkierung, Subagent als eine Zeile, Stopp in zwei Schritten, Karten ohne Trennlinien zum Rahmen, Rückgängig statt Dialog | verstreute Sitzungsdaten, zwei Modellauswahlen, „Immer erlauben“ als Hauptknopf, versteckte Freigabestufe |
| DevBench, `598c9ed` | Projektgruppen mit zwei Zeilen, „Daran arbeiten“, Logausschnitt bei Checks, Maschinen mit vier Rechten, VMs unter ihrem Server | Pillen und Kästen in Kommentaren, überladene Menüs und Werkzeugleisten |
| Ardia | durchscheinender Rahmen mit deckender Karte, wenige gleiche Bausteine, Zeilen ohne eigene Rahmen | Browser-Tabs |

Für Issue-Vorlagen, mehrere markierte Issues und eine ständige Übersicht über den Platz je Worktree fand sich in keinem der drei Programme eine Oberfläche. Diese Teile sind neu entworfen. Die Programme wurden am Quelltext ausgewertet und nicht ausgeführt.

## 16. Offen

1. **Feinschliff** der einzelnen Ansichten, sobald sie in der App zu sehen sind.
2. **Übrige Themes:** Bernstein, Fehler und Diagrammfarben sind nur für „Monochrom“ geprüft.
3. **Schmale Fenster** sind beschrieben, aber noch nicht gezeichnet.
4. **Theme-Editor** ist noch nicht gezeichnet, siehe 0001.

## Auswirkungen auf den Plan

- Abschnitt 6.8: „Allein, Mit Advisor, Team“ sitzt im Modellfenster. Die Team-Leiste wird Teil der Infos.
- Abschnitt 8: Die Maschinenauswahl „Arbeiten auf“ steht beim neuen Thread unter dem Eingabefeld, später in den Infos.
