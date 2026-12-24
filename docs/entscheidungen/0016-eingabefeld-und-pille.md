# 0016: Eingabefeld und Pille

Stand 24.12.2026. Anlass: Aus [refurnish](https://github.com/maria-rcks/refurnish) kommt, was es gegenüber T3 Code geändert hat. Farben, Projektleiste und alles, was wir schon bewusst entschieden haben, bleiben. Wo dieses Dokument [0002](0002-ansichten.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Eingabefeld

**Entschieden:** Das Eingabefeld ist kompakt wie bei refurnish.

**Abgeleitet:**

- Solange eine Zeile reicht, stehen Anhängen, Text und Senden nebeneinander, 48 px hoch. Mit mehr Text, Anhängen oder Schlüsseln hat der Text die volle Breite, und darunter stehen Anhängen, die Chips und Senden.
- Anhänge sind Chips in einer Zeile, die sich seitlich scrollen lässt. Ein kleines Bild davor zeigt, was es ist. Das Kreuz erscheint erst unter dem Zeiger oder mit der Tastatur über dem Ende des Chips, der dabei so breit bleibt, wie er ist (vom Nutzer gewünscht, 24.12.2026).
- Senden und Stoppen sind abgerundete Quadrate. Nach einem Druck auf Stoppen ist der Knopf blass und ohne Wirkung, bis die Runde zu Ende ist (vom Nutzer gewünscht, 24.12.2026). Senden behält die Akzentfarbe des Themes, einen Schatten gibt es nicht. Mikrofon und Zusammenfassen stehen mit Senden auf einer gemeinsamen Fläche (vom Nutzer gewünscht, 24.12.2026).
- Darunter gehört eine ruhige Zeile fest zum Feld, auch in Threads, die schon laufen: links Rechner, Ordner und Branch, rechts Modell, Aufwand und Rechte. Damit steht der Branch auch hier und nicht nur in den Infos, und die Einstellung „Kontext im Eingabefeld“ entfällt. Vom Ordner steht dort nur das Zeichen, sein Name im Hinweis, und direkt daneben der Branch ohne eigenes Zeichen. Bei einem neuen Thread sagt „von main“, dass ein Worktree entsteht (vom Nutzer gewünscht, 24.12.2026).
- Den Aufwand zeigt überall ein Tacho, dessen Nadel mit der Stufe steigt (vom Nutzer gewünscht, 24.12.2026). Balken gibt es dafür nicht mehr, auch nicht in der Nutzung, und die Einstellung „Aufwandsanzeige“ entfällt.
- Wird es eng, verschwinden erst die Worte von Aufwand und Rechten, dann die des Rechners. Verteilt Crucible selbst auf Rechner, bleibt das am längsten stehen.
- Modell und Aufwand haben je ein eigenes Menü. Das Fenster der Modelle schließt sich mit der Wahl. Hinter jedem Modell steht, was von seinem Limit übrig ist, und unten, wann es für das gewählte neu beginnt. Das Menü daneben hat Aufwand, Tempo, Denken und Kontext in einer Liste und bleibt offen, bis man fertig ist. → und ← wechseln zwischen beiden.
- Die Rechte haben überall einen eigenen Knopf und stehen nicht mehr unten im Fenster der Modelle.

## Pille

**Entschieden:** Was gerade zu wissen oder zu entscheiden ist, steht in einer Pille über dem Feld.

**Abgeleitet:**

- Zu sehen ist immer nur eines, in dieser Reihenfolge: Freigabe, Frage oder Geheimnis des Threads, dieselben von Subagenten, ein erreichtes Limit, eine zurückgehaltene Nachricht, Warnungen, dass der Agent arbeitet und wie lange, was im Hintergrund läuft, Hinweise. Ein Druck auf den Pfeil zeigt den Rest.
- Offen zeigt sie den laufenden Befehl, die bisher geänderten Dateien und bis zu vier Subagenten (vom Nutzer gewünscht, 24.12.2026).
- Nach einer Runde, die man miterlebt hat, sagt sie zwölf Sekunden lang, wie viele Dateien geändert wurden. Ein Druck öffnet die Änderungen (vom Nutzer gewünscht, 24.12.2026).
- Der Weg ans Ende des Chats ist ein runder Pfeil an ihrem rechten Rand. Hat sie sonst nichts zu sagen, sagt sie das selbst, mit der Zahl der wartenden Nachrichten, und der Chat rückt dafür nicht. Auch die abgelegten Entwürfe stehen in ihr, als Lesezeichen mit einer Zahl (vom Nutzer gewünscht, 24.12.2026).
- Sie wächst und schrumpft in einer Viertelsekunde, ihr Inhalt blendet ein, und der Chat bleibt dabei ruhig (vom Nutzer gewünscht, 24.12.2026).
- Ein zu langer Prompt steht dort, bis er kürzer ist, und dass ein langer Text zur Datei wurde, solange sie anhängt (vom Nutzer gewünscht, 24.12.2026).
- Anfragen öffnen sich von selbst, und der Chat macht ihnen Platz. Sie lassen sich zuklappen, ihr Kopf steht in der Mitte. Bis zu drei kurze Antworten ohne Erklärung stehen nebeneinander (vom Nutzer gewünscht, 24.12.2026). Tasten und Antworten bleiben, wie sie waren: Der eigene Text zu einer Frage kommt weiter ins Eingabefeld.
- Fragen, Freigaben und Geheimnisse von Subagenten beantwortet man im Thread darüber, mit Namen und einem Schritt von einer zur nächsten. Das Feld gehört ihrer Frage nur, solange sie offen ist. Zugeklappt gehört es wieder dem Thread, und während man schreibt, kommt sie zugeklappt. Eine begonnene Antwort behält ihre Frage (vom Nutzer gewünscht, 24.12.2026).
- „Genehmigen“ ist als Hauptaktion in der Akzentfarbe, anders als bei refurnish.
- Der Plan, eingereihte und verlorene Nachrichten bleiben im Gespräch, weil man sie dort liest.
- „Arbeitet seit“ steht nur noch in der Pille. Der Chat daneben hat keine und behält seine Zeile.
- Das Menü von `/`, `@`, `$` und `#` und die abgelegten Entwürfe stehen in voller Breite auf dem Feld, das oben so lange keine runden Ecken hat. So lange ist die Pille weg.
- Aufgeklappt schließt ein Druck irgendwo anders die Pille wieder. Der Druck tut trotzdem, wofür er da ist.

## Diktieren

**Entschieden:** Die Aufnahme hat einen eigenen Platz und steht nie in der Karte einer Frage oder unter dem, was sonst in der Pille ist. Alles andere rückt für sie nach oben. Sie sieht aus wie bei refurnish.

**Abgeleitet:**

- Nirgends blinkt ein Punkt, auch nicht am Knopf für Aufnahmen im Browser, der dann nur rot ist.
- Sie ist eine eigene Pille direkt über dem Feld. Während jemand spricht, zeigt sie nur, wie laut es ist, als Linie, die an beiden Rändern ausläuft. Es gibt keinen Text, keinen Punkt, keine Uhr und kein Kreuz. Der Knopf im Feld beendet die Aufnahme, Esc verwirft sie, und das sagt sein Hinweis.
- Während aus der Aufnahme Text wird, bleibt die Linie blasser stehen, wie sie zuletzt war. Worte gibt es nur, wo man sie braucht: beim ersten Laden des Modells, wenn nichts zu hören war und bei Fehlern.
- Gehört die Aufnahme zu einem anderen Thread, nennt der Hinweis seinen Namen, und ein Druck auf die Pille führt dorthin.
- Auf Seiten ohne Eingabefeld, etwa in den Einstellungen, steht dieselbe Linie unten in der Mitte, mit einem Knopf, der die Aufnahme beendet (vom Nutzer gewünscht, 24.12.2026).

## Chat und Meldungen

**Entschieden:** Der Chat ist ruhiger und kompakter, wie bei refurnish.

**Abgeleitet:**

- Eine fertige Runde hat eine einzige kleine Zeile mit der Dauer, ohne Trennstrich. Sie öffnet alles, was der Agent darin getan hat, auch nach einer Nachricht, die dazwischenkam. Zugeklappt stehen die eigenen Nachrichten beisammen darüber.
- Was der Agent gerade tut, sagt die Pille. Die laufenden Schritte sind im Chat nur die Zeile „Aktivität“, bis man sie öffnet. Fehlgeschlagene stehen weiter offen da. Der Chat daneben hat keine Pille und bleibt, wie er war.
- Ein Fehler steht nur einmal da: der einer Runde in der Runde, alles andere und der Zustand des Anbieters in der Pille. Seiten ohne Eingabefeld zeigen ihn weiter oben.

## Dialoge, Befehle und Panel

**Abgeleitet:**

- Dialoge haben kleinere Titel und Abstände und unten nur eine Linie statt einer gefärbten Leiste. Nachfragen sind 400 px breit, und ihr Knopf nennt, was er tut: „Archivieren“, „Löschen“, „Schließen“.
- Die Befehle haben unten keine Hinweise zu Tasten mehr.
- Ein leeres Panel und das Plus daneben bieten nur an, was sich gerade öffnen lässt.

## Kopfzeile und Nachrichten

**Abgeleitet:**

- Vor dem Titel des Threads steht vom Projekt nur das Zeichen, ohne Namen und Schrägstrich. Es öffnet einen neuen Thread darin. Kam die Aufgabe aus einem anderen Thread, führt ein Pfeil dorthin.
- Die Knöpfe oben rechts bleiben stehen, wenn das Panel daneben aufgeht. Der für die Infos rückt mit in dessen Zeile.
- Eine Nachricht, die der Agent während der Arbeit noch nicht gelesen hat, zeigt das mit drei Punkten daneben. Ist sie gelesen, steht dort nichts mehr.
- Hinweise oben rechts lassen die Karte mit den Infos frei.
- Wer den Browser steuert, steht dort erst, wenn eine Seite offen ist.
- `#123` und `besitzer/name#123` sind Links, wenn das Projekt ein Repository auf einem Server hat. Ruht der Zeiger darauf, zeigt eine kleine Karte Titel, Zustand, Verfasser, Branch und Checks oder Labels (**vom Nutzer gewünscht**, 24.12.2026). Was nicht bekannt ist, wird erst dann erfragt. Einstellige Nummern zählen nur nach einem Wort wie „PR“ oder „Issue“, weil „#1“ sonst auch ein Platz sein kann.
- Die Kapitel stehen am linken Rand des Chats, als dünne Striche. Der in Sicht ist heller und länger (**vom Nutzer gewünscht**, 24.12.2026).
- Nachrichten des Nutzers direkt hintereinander gehören zusammen: 2 px dazwischen und kleine Ecken auf der rechten Seite. Uhrzeit und Knöpfe stehen dann neben der Blase (**vom Nutzer gewünscht**, 24.12.2026).
- Dateien, Ordner, Skills, Schlüssel, Computer, Modelle und Threads sind im Feld und in gesendeten Nachrichten dieselbe graue Pille. Welche Art es ist, sagt nur das Zeichen. Farbige Namen gibt es dort nicht. Beim Agenten bleiben sie Links mit den Farben ihrer Dateiart.
- Ein Zitat ist in der Nachricht ein kleinerer, grauer Text mit einer Linie links, ohne Kasten.
