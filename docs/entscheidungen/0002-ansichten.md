# 0002: Ansichten und Bedienung

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

> Teilweise abgelöst durch [0004: Tiefe und Farbe](0004-tiefe-und-farbe.md): Fenster, Farbe, Schrift der Oberfläche und der Aufbau mehrerer Ansichten.

Stand 19.12.2026. Baut auf [0001](0001-design.md) auf und verwendet dessen Schriften, Farben und Maße.

**Auftrag:** T3 Code, OpenCode und DevBench genau durchsehen und daraus ein stimmiges Gesamtdesign zusammenfügen, sauber wie der Browser Ardia. Nutzung und Seitenleiste sollen sich an T3 Code orientieren, Diffs an OpenCode und T3 Code.

**Status:** Am 19.12.2026 vorläufig angenommen und damit Grundlage für den Bau. Einzelheiten werden später verfeinert. Gezeichnet ist alles außer den Punkten in [Abschnitt 18](#18-offen).

**Ergänzt am 19.12.2026** nach der Durchsicht von Raycast Agents, dessen Funktionen und Gestaltung ausdrücklich gefallen: einzeilige Threads mit Unterthreads, Projektseite, einzeiliges Eingabefeld, Freigabe am Eingabefeld, Prüfung durch andere Modelle, Einrichtung von Worktrees und erster Start. Die Einzelheiten dazu sind abgeleitet. Wo die App schon anders gebaut ist, gilt dieser Stand.

Alle px-Angaben sind logische Pixel bei 100 % Skalierung.

## Kurzfassung

| Bereich | Entscheidung |
|---|---|
| Grundsatz | Zeilen statt Karten, jede Information an einem Ort, Farbe nur für Zustände |
| Seitenleiste | nach Projekt gruppiert, eine Zeile je Thread mit Zustand als Symbol, Unterthreads eingerückt |
| Projektseite | Eingabefeld, darunter Threads, Issues, Pull Requests und Aktionen des Projekts |
| Eingabefeld | eine Zeile, wächst beim Schreiben. Freigaben und Fragen hängen direkt daran |
| Prüfung | andere Modelle lesen die Änderungen, Funde lassen sich auswählen und beheben |
| Modell und Aufwand | ein Knopf, ein Fenster, darin auch Allein, Mit Advisor und Team |
| Infos zum Thread | eine Spalte mit 280 px rechts im Chat, bei offener Arbeitsfläche ein Menü |
| Subagenten | Zeile im Verlauf, Liste in den Infos, eigene Threads zusätzlich in der Seitenleiste |
| Issues und Pull Requests | eine gemeinsame Form: Liste 440 px, Detail daneben |
| Worktrees | Speicherplatz je Worktree mit Auswahl und Löschen |
| Nutzung | Limits, Verlauf, Tabelle, ohne Kacheln |

## 1. Regeln gegen Beliebigkeit

Diese Regeln gelten für jede neue Ansicht.

1. **Zeilen statt Karten.** Listen, Einstellungen und Kennzahlen stehen auf der Fläche und sind durch Abstand oder eine feine Linie getrennt. Einen Rahmen bekommen nur Diffs, das Eingabefeld, die Liste der Funde und Stellen, die eine Antwort brauchen. Kein Rahmen im Rahmen, außer einer Codefläche.
2. **Farbe nur für Zustände.** Bernstein heißt „du bist dran“, Rot heißt Fehler. Grün und Rot gibt es sonst nur in Diffs und im Terminal. Erfolg ist ein graues Häkchen. Diagrammlinien dürfen je Anbieter eine Farbe haben.
3. **Ein Zustand ist ein Wort oder ein Symbol.** Keine gefüllten Pillen, keine bunten Labels. Steht nur ein Symbol da, hat jeder Zustand eine eigene Form. Das Wort steht im Hinweis beim Zeigen und für Screenreader.
4. **Jede Information hat einen Ort.** Der Branch steht in den Infos und nicht zusätzlich unter dem Eingabefeld.
5. **Eine gefüllte Hauptaktion je Bereich.** Alles andere ist Text oder hat einen feinen Rand.
6. **Keine Dekoration.** Keine Verläufe, kein Leuchten, keine Texturen, keine Illustrationen in leeren Ansichten, keine Vorschlagskacheln. Einzige Ausnahme: Über dem Eingabefeld läuft der Chat auf 24 px in die Kartenfarbe aus, damit der Text nicht hart abreißt.
7. **Keine gesperrten Großbuchstaben** und keine Anbieterlogos. Gruppen heißen schlicht „Claude“, „Codex“, „OpenCode“.
8. **Ein Symbol nur, wenn es etwas unterscheidet.** Menüeinträge, die schon eindeutig heißen, brauchen keins.
9. **Zahlen** haben gleich breite Ziffern und stehen rechtsbündig. Unbekanntes heißt „unbekannt“ und nicht 0.
10. **Text** nennt, was passiert. „Mergen geht, sobald alle Checks grün sind“ statt eines gesperrten Knopfes ohne Grund.

## 2. Bausteine

| Baustein | Maß |
|---|---|
| Zeile | 30 px, 8 px Rundung, 8 px Innenabstand |
| Zeile mit zwei Textzeilen | 52 px in Listen, 50 px in der Seitenleiste, falls dort eingeschaltet. Oben 13 px, unten 12 px |
| Eingabefeld | 44 px leer, sonst nach Inhalt |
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
- **Thread:** eine Zeile mit Titel, rechts das Symbol des Pull Requests und ganz außen genau ein Zustand. Beim Zeigen stehen an derselben Stelle die Aktionen, ohne dass sich etwas verschiebt.
- **Unterthreads:** Subagenten mit eigenem Thread stehen eingerückt unter ihrem Elternthread, verbunden durch eine feine Linie. Native Subagenten stehen hier nicht, weil man sie nur lesen kann.
- **Zweite Zeile:** in den Einstellungen wählbar: Aus, Branch oder Letzter Schritt. Voreingestellt ist „Aus“.
- **Nummern:** Solange Strg gedrückt ist (macOS: ⌘), stehen statt der Zustände die Nummern 1 bis 9. Strg und Nummer öffnet den Thread.
- **Darunter:** „Zurückgestellt“ und „Erledigt“.
- **Unten:** Issues, Pull Requests, Nutzung, Maschinen, Einstellungen.
- **Nach Zustand gruppieren** ist im Filter und in den Einstellungen wählbar. Dann steht vorn, was dich braucht, danach „Arbeitet“.
- **Eingeklappt:** Symbolleiste aus 0001. Ein Punkt am Projekt zeigt, dass etwas auf dich wartet. Unter macOS liegen die Fensterknöpfe dann am Anfang der Karte.

| Zustand | Symbol |
|---|---|
| wartet auf Freigabe | Hand, Bernstein |
| hat eine Frage | Fragezeichen im Kreis, Bernstein |
| Fehler | Ausrufezeichen im Kreis, Rot |
| arbeitet | Ladekreis |
| fertig und ungelesen | Punkt in Textfarbe |
| ruht | nichts |

Das Symbol des Pull Requests ist grau und wird nur rot, wenn ein Check fehlgeschlagen ist. Alle Symbole erreichen auf dem Rahmen mindestens 3:1, auch ausgewählt und über hellem oder dunklem Hintergrund. Die Verbindungslinie ist Zierde, die Einrückung allein reicht zum Verstehen.

Die Kopfzeile zeigt den Weg: „Crucible › Wiederanlauf prüfen“, bei einem Unterthread mit dem Elternthread dazwischen. Jeder Teil ist anklickbar.

## 4. Eingabefeld

- Leer ist es eine Zeile: links `+`, rechts Modell mit Aufwand, Freigabestufe und Senden. Beim Schreiben wächst es nach oben, die Bedienelemente rutschen dann unter den Text.
- **Vorschlag:** Im leeren Feld steht nach einem Turn grau der nächste sinnvolle Schritt, zum Beispiel „Committen und Pull Request öffnen“. Tab übernimmt ihn als Text, abgeschickt wird erst von dir. Er folgt festen Regeln aus dem Zustand des Threads und kostet keinen Modellaufruf. Abschaltbar.
- **Tastatur:** Wer einen Thread mit Strg+N, dem Knopf „Neuer Thread“, der Palette oder Strg+1 bis 9 beginnt oder wählt, schreibt sofort ins Feld (macOS: ⌘). Ein Klick in die Liste lässt die Tastatur in der Liste, damit die Pfeiltasten dort weitergehen.
- Senden wird zu Stopp, solange der Agent läuft und das Feld leer ist.
- Rechner, Ausgangsbranch und „Eigener Worktree“ stehen nur auf der Projektseite, über dem Feld. Danach stehen sie in den Infos.
- Eingereihte Nachrichten stehen gestrichelt am Ende des Verlaufs, also dort, wo sie landen. Aktionen: „Jetzt senden“, „Bearbeiten“, „Entfernen“.

### Befehle mit `/`

`/` am Anfang öffnet eine Liste über dem Feld, jede Zeile mit einer kurzen Erklärung. Darunter stehen die Skills.

| Befehl | Wirkung |
|---|---|
| `/prüfen` | andere Modelle sehen die Änderungen durch, siehe [Abschnitt 9](#9-prüfung-durch-andere-modelle) |
| `/modell` | Modell und Aufwand wechseln |
| `/freigabe` | Freigabestufe wechseln |
| `/worktree` | Thread in einen eigenen Worktree verschieben oder zurück |
| `/beheben` | Checks und Kommentare am Pull Request selbst beheben |
| `/kürzen` | Verlauf zusammenfassen und Kontext freigeben |
| `/nutzung` | Limits und Rücksetzung |

Die Namen folgen der Sprache der Oberfläche. Die englischen gelten immer.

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
| 3 | Läuft: Programme im Hintergrund, mit Port oder Laufzeit und einem Knopf zum Stoppen |
| 4 | Aufgaben mit Anzahl |
| 5 | Subagenten oder Team, mit Laufzeit und letztem Schritt |
| 6 | Kontext mit Balken |

- Leere Abschnitte fehlen ganz.
- Aktion am Pull Request nach Vorrang: Konflikt lösen, Beheben, Bereit melden, Mergen.
- „Selbst beheben“ am Pull Request ist ein Schalter und am Anfang aus. Ist er an, wecken ein roter Check oder ein neues Review den Thread. Das ist „Beobachten“ aus Abschnitt 7.4 des Plans.
- Ein Klick auf einen Port öffnet den Browser in der Arbeitsfläche.
- Im Team zeigt Reihe 5 auch Orchestrator, Advisor und Verbrauch. Das ersetzt die eigene Leiste über der Unterhaltung aus Abschnitt 6.8 des Plans.

## 6. Subagenten

- **Im Verlauf** eine Zeile: Aufgabe, Modell, letzter Schritt, Laufzeit, Zustand.
- **In den Infos** die Liste, auch mit fertigen Subagenten.
- **In der Seitenleiste** stehen Crucible-Subagenten als Unterthread. Dort geöffnet, füllt der Verlauf die ganze Karte.
- **Ein Klick** im Verlauf oder in den Infos öffnet den Subagenten neben dem Elternthread in der Arbeitsfläche. Oben stehen Modell, Aufwand, Ort, Laufzeit und „Stoppen“, dann der Auftrag.
- Crucible-Subagenten haben unten „Schreiben“. Native Subagenten sind nur lesbar, dort entfällt der Knopf.
- „Stoppen“ fragt im Knopf selbst nach: Der erste Klick macht daraus drei Sekunden lang „Wirklich stoppen?“.
- Freigaben und Fragen eines Subagenten erscheinen auch im Elternthread, mit dem Namen des Subagenten.

## 7. Arbeitsfläche und Diff

Tabs: Diff, Terminal, Browser, geöffnete Subagenten, Pull Request, Dateien, Bildschirm einer Maschine. `+` zeigt dieselbe Liste mit je einem Buchstaben als Kürzel.

- **Diff:** einspaltig, umschaltbar auf geteilt. Quelle links, seltene Optionen in einem Menü.
- Balken links 2 px, geänderte Wörter kräftiger hinterlegt, unveränderte Zeilen als aufklappbare Zeile mit Anzahl.
- Neue Dateien stehen ohne grüne Fläche da, weil sonst alles grün wäre.
- **Angesehen:** ein Kreis je Datei. Die Leiste zählt mit, zum Beispiel „1 von 3 angesehen“. Ändert sich eine angesehene Datei, ist sie wieder offen.
- Kommentare an Zeilen werden gesammelt und gemeinsam an den Agenten geschickt.
- **Dateien:** Im Text einer Datei rückt Tab ein. Esc, dann Tab oder Umschalt+Tab führt mit der Tastatur wieder hinaus; nach dem Esc sagt die Zeile über der Datei „Tab verlässt den Text“. Jede andere Taste nimmt das zurück, ein zweites Esc lässt die Tastatur los wie in jedem Feld.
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

- **Schritte** sind graue Sätze ohne Symbol: „3 Dateien gelesen, 2 Suchen“. Befehle stehen in OpenMono. Nur Fehler haben ein Symbol.
- **Fertige Turns** schrumpfen auf „48 s gearbeitet“ und die Antwort. Ein Klick zeigt, was geschah, [in drei Stufen](0004-tiefe-und-farbe.md). Ohne Antwort bleibt alles offen.
- **Freigabe** am Eingabefeld, mit ihm in einem Rahmen: Befehl, Ort, Grund, „Ablehnen“ und „Erlauben“. Im Verlauf steht nur „Wartet auf deine Freigabe“. „Erlauben“ gilt einmalig, ein „Immer erlauben“ gibt es nicht.
- **Text statt Knopf** lehnt ab und gibt dem Agenten den Text als neue Richtung. Im Feld steht deshalb „Oder sag, was stattdessen passieren soll“.
- **Tasten:** Strg+Eingabe erlaubt, Strg+Umschalt+Rücktaste lehnt ab, unter macOS ⌘↩ und ⌘⇧⌫. Beides gilt für die Freigabe und den Plan, die gerade gezeigt werden, und nur, solange im Eingabefeld nichts steht: Geschriebenes wird wie bisher mit Eingabe als Ablehnung mit Begründung gesendet. Liegt eine Einstellungsseite oder die Palette darüber, tun die Tasten nichts, denn niemand soll erlauben, was er nicht sieht. Fragen bleiben bei Ziffern und Eingabe. Die Tasten stehen als Hinweis an den Knöpfen und lassen sich in den Einstellungen ändern.
- **Mehrere offene Freigaben** kommen nacheinander, mit „1 von 2“.
- **Systemhinweise** nennen nur den Thread und dass er wartet. Befehl und Antwortknöpfe stehen nicht darin, weil andere den Bildschirm sehen können und niemand einen Befehl ungelesen erlauben soll. Ein Klick öffnet die Freigabe.
- **Frage** am Eingabefeld, Antworten mit 1 bis 9 oder als eigener Text.
- **Plan** mit „Ändern“ und „Plan umsetzen“.
- **Fehler, Limit, schlafender Server, Vorbereitung eines Worktrees:** immer eine Zeile mit Symbol, Text und einer Aktion. Kein farbiger Kasten.
- Lief ein Schritt auf einem anderen Rechner, steht dessen Name in der Zeile.

## 9. Prüfung durch andere Modelle

`/prüfen` oder der Vorschlag im Eingabefeld macht daraus einen Satz: „Prüfe **alle Änderungen** mit **Opus 5.5** und **GPT-6.2 Sol**“. Jeder fette Teil ist ein Menü. Darunter ist Platz für „Worauf besonders achten?“.

- **Umfang:** alle Änderungen, nicht committet, gegen Basis oder ein Commit.
- **Prüfer** haben die Stufe „Nur lesen“ und laufen als eigene Subagenten. Mehrere Modelle arbeiten unabhängig voneinander. Gleiche Funde werden zusammengefasst.
- **Ergebnis:** eine Liste im Verlauf, gruppiert nach Fehler, Testlücken und Verbesserungen. Jeder Fund hat Stufe, Titel, einen Satz, Datei mit Zeile und wer ihn gefunden hat.
- **Stufen** P0 bis P3. Nur P0 und P1 sind rot.
- **Auswählen und beheben:** P0 bis P2 unter „Fehler“ sind vorausgewählt. Die Hauptaktion nennt die Anzahl: „2 beheben“.
- **Je Fund:** „Nachfragen“, „Erledigt“, „Verwerfen“. Ein Klick auf die Datei zeigt ihn an der Zeile im Diff.
- **Erneut prüfen** merkt sich erledigte und verworfene Funde und zeigt, was offen ist.
- Ein Fund ist eine Behauptung des Prüfers. Geändert wird erst nach deiner Auswahl und unter der Freigabestufe des Threads.

## 10. Issues und Pull Requests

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

## 11. Worktrees und Speicher

Einstellungen → Speicher, umgesetzt nach Abschnitt 7.12 des Plans.

- Tabelle: Worktree, Thread mit Zustand, Balken, Größe, zuletzt benutzt. Größte zuerst.
- Vorausgewählt sind nur Worktrees, deren Build-Ordner sicher löschbar sind. Gesperrte nennen den Grund.
- Hauptaktion „Build-Ordner löschen“, daneben „Ganze Worktrees entfernen“.
- Umschalter: Worktrees, Projekte, App-Daten.

## 12. Nutzung

- **Limits** zuerst: Anbieter, Zeitraum, Balken, Rest, Rücksetzung. Der Strich im Balken zeigt, wie viel vom Zeitraum vorbei ist. Reicht der Balken über den Strich hinaus, ist das Limit vor der Rücksetzung erreicht, wenn es so weitergeht. Ab 85 % wird die Zahl bernsteinfarben.
- **Verlauf:** Linien mit 1,5 px, feines Raster, ohne gefüllte Flächen. Links die Summe als „Gegenwert in API-Preisen“ und der Anteil je Anbieter.
- **Tabelle** nach Modell, Projekt, Thread, Rolle oder Rechner.

## 13. Maschinen

- Je Maschine Name, Zustand als Wort und eine sichtbare Aktion. CPU, Speicher, Platte und GPU als Zeilen mit Balken.
- VMs stehen eingerückt unter ihrem Server.
- Rechte für Agenten als vier Schalter: Status lesen, Befehle und Dateien, Strom, Bildschirm bedienen. Alle sind am Anfang aus.

## 14. Projektseite, Worktrees und erster Start

**Projektseite**

Sie ersetzt die Ansicht „Neuer Thread“ und öffnet sich mit einem Klick auf das Projekt.

- Oben der Name, darunter in einer Reihe Rechner, Ausgangsbranch und „Eigener Worktree“, dann das Eingabefeld.
- Darunter Tabs: Threads, Issues, Pull Requests, Aktionen. Sie zeigen nur dieses Projekt.
- „Neuer Thread“ öffnet die Seite des zuletzt benutzten Projekts. Über den Namen wechselt man das Projekt oder wählt „Ohne Projekt“.

**Worktree einrichten**

Einstellungen → Projekte, je Projekt:

| Feld | Wirkung |
|---|---|
| Nach dem Anlegen | Befehl, zum Beispiel `cargo fetch`. Die erste Nachricht wartet, bis er fertig ist |
| Mitkopieren | Dateien, die Git ignoriert, zum Beispiel `.env` |
| Vor dem Entfernen | Befehl zum Aufräumen |

- Die Angaben stehen in `.crucible/worktree.json` im Repo und gelten für alle, die daran arbeiten.
- Befehle aus dem Repo laufen erst, wenn der Ordner vertraut ist. Ändern sie sich, fragt Crucible erneut und zeigt den Unterschied.
- Schlägt der Befehl fehl, steht das als Zeile im Thread: „Erneut versuchen“ oder ohne Einrichtung weiterarbeiten.
- Vorhandene Einrichtungsdateien anderer Programme werden erkannt und zur Übernahme angeboten, nie ungefragt ausgeführt.
- Aktionen kann ein Repository in `.crucible/actions.json` vorschlagen: `{ "actions": [{ "name": "Test", "command": "cargo test", "sign": "test" }] }`, mit denselben Feldern, die der Dialog hat (`page`, `opens_page`, `on_worktree`, `first`, `on_settle`, `ends`). Sie tun nichts, bis der Nutzer eine im Dialog gesehen und gespeichert hat. Danach ist sie seine eigene, und eine Änderung an der Datei ändert sie nicht.

**Thread verschieben**

Ein Thread kann vom Projektordner in einen eigenen Worktree wechseln und zurück. Crucible fragt, ob die offenen Änderungen mitkommen oder der neue Ort sauber beginnt. Am alten Ort wird dabei nichts gelöscht. Gesperrt, solange der Agent arbeitet.

**Erster Start**

Eine Seite statt mehrerer Schritte: oben die gefundenen Agenten mit Anmeldung und „Installieren“, darunter Projekte aus Claude Code und Codex zum Ankreuzen. „Überspringen“ geht immer. Beim Übernehmen wird nichts verschoben oder geändert.

## 15. Übrige Ansichten

- **Befehlspalette:** 560 px, Threads, Issues, Pull Requests und Aktionen in einer Liste.
- **Einstellungen:** Die Navigation ersetzt die Seitenleiste. Eine Zeile je Einstellung, das Bedienelement rechts.
- **Löschen und Archivieren:** Rückgängig statt Nachfrage, solange sich der Schritt wirklich zurücknehmen lässt. Das gilt nicht für Dateien auf der Platte.

## 16. Platzmangel

| Breite der Karte | Verhalten |
|---|---|
| ab 1040 px | Chat und Infospalte nebeneinander |
| darunter | Infos als Menü |
| Arbeitsfläche | Start 600 px, mindestens 400 px, der Chat behält mindestens 400 px |
| kein Platz für beide | Arbeitsfläche liegt über dem Chat |

In der Kopfzeile entfällt zuerst der Projektname, dann wird der Titel gekürzt. Im Eingabefeld entfällt zuerst das Wort der Freigabestufe, dann der Aufwand. Senden bleibt immer.

## 17. Was woher kommt

Übernommen werden Verhalten und Aufbau, kein Code, keine Marken und keine Themes.

| Quelle | Übernommen | Weggelassen |
|---|---|---|
| T3 Code, `bc53b79` | ein Knopf für Modell und Aufwand, feste Höhe, Infos mit einer Aktion je Pull Request, eingereihte Nachrichten im Verlauf, Aufbau der Nutzungsseite, Projektordner | Anbieterleiste, Favoriten und „NEW“ im Modellfenster, 16 einstellbare Infopunkte, dieselbe Information an mehreren Orten, blaue Hauptfarbe |
| OpenCode, `0ec852c` | Diff mit schmalem Balken und Wortmarkierung, Subagent als eine Zeile, Stopp in zwei Schritten, Karten ohne Trennlinien zum Rahmen, Rückgängig statt Dialog | verstreute Sitzungsdaten, zwei Modellauswahlen, „Immer erlauben“ als Hauptknopf, versteckte Freigabestufe |
| DevBench, `598c9ed` | Projektgruppen mit zwei Zeilen, „Daran arbeiten“, Logausschnitt bei Checks, Maschinen mit vier Rechten, VMs unter ihrem Server | Pillen und Kästen in Kommentaren, überladene Menüs und Werkzeugleisten |
| Raycast Agents, Handbuch und Bilder | einzeilige Threads mit Unterthreads, Projektseite mit Eingabefeld, einzeiliges Feld mit Vorschlag, Freigabe am Feld, Schritte als graue Sätze, Prüfung durch mehrere Modelle, „angesehen“ je Datei, Einrichtung von Worktrees, Übernahme beim ersten Start | schwebende Knopfgruppen, Inter, sehr blasser Text, blaue Links, farbige Symbole in den Einstellungen, dauerhafte Erlaubnis, Funktionen für Teams |
| Ardia | durchscheinender Rahmen mit deckender Karte, wenige gleiche Bausteine, Zeilen ohne eigene Rahmen | Browser-Tabs |

Für Issue-Vorlagen, mehrere markierte Issues und eine ständige Übersicht über den Platz je Worktree fand sich in T3 Code, OpenCode und DevBench keine Oberfläche. Diese Teile sind neu entworfen. Diese drei wurden am Quelltext ausgewertet, Raycast Agents am [Handbuch](https://manual.raycast.com) und an veröffentlichten Bildern, Stand 19.12.2026. Ausgeführt wurde keines.

## 18. Offen

1. **Feinschliff** der einzelnen Ansichten, sobald sie in der App zu sehen sind.
2. **Übrige Themes:** Bernstein, Fehler und Diagrammfarben sind nur für „Monochrom“ geprüft.
3. **Schmale Fenster** sind beschrieben, aber noch nicht gezeichnet.
4. **Theme-Editor** ist noch nicht gezeichnet, siehe 0001.
5. **Alte Threads übernehmen:** Ob sich Verläufe aus Claude Code und Codex zuverlässig lesen und fortsetzen lassen, ist nicht geprüft. Bis dahin übernimmt der erste Start nur Projekte.
6. **Strg und Nummer** kann sich mit anderen Kürzeln überschneiden, vor allem im Terminal. Beim Bau der Tastenkürzel klären.
7. **Dateiname** `.crucible/worktree.json` ist ein Vorschlag.

Für später vorgemerkt, nicht gezeichnet: Aufträge nach Zeitplan, die der Daemon auch ohne Fenster startet, und ein Tastenkürzel, das das gerade aktive Fenster als Bild an einen Thread hängt.

## Auswirkungen auf den Plan

- Abschnitt 6.8: „Allein, Mit Advisor, Team“ sitzt im Modellfenster. Die Team-Leiste wird Teil der Infos.
- Abschnitt 7.1: Projektseite, Einrichtung und Verschieben von Worktrees, Übernahme beim ersten Start.
- Abschnitt 7.2: Prüfung durch andere Modelle und „angesehen“ je Datei.
- Abschnitt 8: Die Maschinenauswahl „Arbeiten auf“ steht auf der Projektseite über dem Eingabefeld, später in den Infos.
- Abschnitt 1, „Später“: Zeitpläne und das aktive Fenster anhängen.
