# 0017: Ruhige Bedienelemente

Stand 24.12.2026. Anlass: Aus [refurnish](https://github.com/maria-rcks/refurnish) kommen die ruhigen Bedienelemente. Dieses Dokument handelt von Knöpfen, Feldern, Menüs und Meldungen, das Eingabefeld steht in [0016](0016-eingabefeld-und-pille.md). Farben und Projektleiste bleiben. Wo dieses Dokument [0001](0001-design.md) oder [0005](0005-projekt-leiste.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Grundsatz

**Entschieden:** Bedienelemente sind flach und ruhig wie bei refurnish (vom Nutzer gewünscht, 24.12.2026).

**Abgeleitet:**

- Was sich drücken oder ausfüllen lässt, ist nur etwas von der Schriftfarbe auf seinem Grund: 8 % im Dunklen, 6 % im Hellen. Unter dem Zeiger, offen oder eingeschaltet sind es 12 % und 10 %. Kanten, Schatten und Glanz gibt es dafür nicht.
- Weil es die Schriftfarbe ist, passt die Füllung auf jeden Grund und zu jedem Theme, auch über einem Bild.
- Wer im System mehr Kontrast verlangt oder ein Theme mit Kontrast benutzt, bekommt die Kanten zurück.
- Alle Maße stehen an einer Stelle im Theme.

## Knöpfe

**Abgeleitet:**

- Ein Knopf ist 28 px hoch, die beiden größeren sind 32 und 36 px. Die Worte sind überall 13 px, nur die ganz kleinen in einer Zeile haben 11 px.
- Die Hauptaktion behält die Akzentfarbe, verliert aber Licht und farbigen Schatten. Löschen ist genauso flach.
- Die Farbe wechselt unter dem Zeiger in 100 ms. Unter Druck gibt ein Knopf nicht mehr nach.
- Ein Knopf zum Aktualisieren zeigt, solange er arbeitet, unseren drehenden Ring. Seine Pfeile drehen sich nicht mehr.

## Felder und Auswahl

**Abgeleitet:**

- Felder zum Schreiben und zum Wählen haben dieselbe Füllung, sind 28 px hoch und haben 13 px Text.
- Hat ein Feld die Tastatur, liegt ein Ring von 1 px in der Schriftfarbe mit 45 % an seinem Rand. Alles andere bekommt bei Bedienung mit der Tastatur 2 px mit 60 %, weil es dort keine Schreibmarke gibt, die mithilft. Die Farbe des Systems für den Fokus gilt nicht mehr, die eines Kontrast-Themes von Windows schon.
- Karten, aus denen man eine wählt, haben eine feine Linie. Die gewählte ist gefüllt und trägt einen Haken, wo Platz ist.

## Menüs und Karten, die sich öffnen

**Abgeleitet:**

- Menüs, Auswahllisten und Karten sind mit 12 px gerundet, ihre Zeilen mit 8 px. Eine Zeile ist 28 px hoch, der Text 13/18.
- Hervorgehoben wird mit der Schriftfarbe statt mit einer Farbe des Themes.
- Der Schatten ist weich und kurz: 8 px nach unten, 24 px weich, 24 % Schwarz, im Dunklen 12, 32 und 70 %. Dialoge liegen weiter höher.

## Meldungen oben rechts

**Abgeleitet:**

- Sie stehen 12 px vom Rand und lassen die Karte mit den Infos weiter frei.
- Zeichen, Worte, Knopf und Kreuz stehen in einer Zeile. Was dazu zu sagen ist, steht unter dem Titel neben dem Zeichen. Das Kreuz sitzt nicht mehr auf der Ecke.
- Dass etwas geklappt hat, ist nur so breit wie seine Worte.

## Schritte und Aktionen

**Abgeleitet:**

- Die Schritte eines Dialogs sind Text mit einem Pfeil dazwischen, der jetzige etwas kräftiger. Nummern und Haken gibt es nicht. Ein Druck auf einen vergangenen führt zurück.
- Der Dialog für Aktionen erklärt sich nicht mehr selbst. Seine Schalter sind schlichte Zeilen von 36 px, und zu sehen ist nur, was etwas bewirkt: „Vorschau öffnen“ mit einer Adresse, das Warten nur für neue Worktrees.
