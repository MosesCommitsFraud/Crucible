# 0016: Eingabefeld und Pille

Stand 24.12.2026. Anlass: Aus [refurnish](https://github.com/maria-rcks/refurnish) kommt, was es gegenüber T3 Code geändert hat. Farben, Projektleiste und alles, was wir schon bewusst entschieden haben, bleiben. Wo dieses Dokument [0002](0002-ansichten.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Eingabefeld

**Entschieden:** Das Eingabefeld ist kompakt wie bei refurnish.

**Abgeleitet:**

- Solange eine Zeile reicht, stehen Anhängen, Text und Senden nebeneinander, 48 px hoch. Mit mehr Text, Anhängen oder Schlüsseln hat der Text die volle Breite, und darunter stehen Anhängen, die Chips und Senden.
- Anhänge sind Chips in einer Zeile, die sich seitlich scrollen lässt. Ein kleines Bild davor zeigt, was es ist.
- Senden und Stoppen sind abgerundete Quadrate. Senden behält die Akzentfarbe des Themes, einen Schatten gibt es nicht.
- Darunter gehört eine ruhige Zeile fest zum Feld, auch in Threads, die schon laufen: links Rechner, Ordner und Branch, rechts Modell, Aufwand und Rechte. Damit steht der Branch auch hier und nicht nur in den Infos, und die Einstellung „Kontext im Eingabefeld“ entfällt.
- Wird es eng, verschwinden erst die Worte von Aufwand und Rechten, dann die des Rechners und des Ordners. Verteilt Crucible selbst auf Rechner, bleibt das am längsten stehen.
- Die Rechte haben überall einen eigenen Knopf und stehen nicht mehr unten im Fenster der Modelle.

## Pille

**Entschieden:** Was gerade zu wissen oder zu entscheiden ist, steht in einer Pille über dem Feld.

**Abgeleitet:**

- Zu sehen ist immer nur eines, in dieser Reihenfolge: Freigabe, Frage oder Geheimnis des Threads, dieselben von Subagenten, ein erreichtes Limit, eine zurückgehaltene Nachricht, Warnungen, dass der Agent arbeitet und wie lange, was im Hintergrund läuft, Hinweise. Ein Druck auf den Pfeil zeigt den Rest.
- Anfragen öffnen sich von selbst, und der Chat macht ihnen Platz. Sie lassen sich zuklappen. Tasten und Antworten bleiben, wie sie waren: Der eigene Text zu einer Frage kommt weiter ins Eingabefeld.
- „Genehmigen“ ist als Hauptaktion in der Akzentfarbe, anders als bei refurnish.
- Der Plan, eingereihte und verlorene Nachrichten bleiben im Gespräch, weil man sie dort liest.
- „Arbeitet seit“ steht nur noch in der Pille. Der Chat daneben hat keine und behält seine Zeile.
- Ist ein Menü des Feldes offen, etwa das von `/`, ist die Pille so lange weg.
