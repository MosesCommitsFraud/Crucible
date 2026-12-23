# 0014: Aussehen für 0.1.0

Stand 23.12.2026. Anlass: Vor dem ersten Release soll Crucible an einigen Stellen besser aussehen. Wo dieses Dokument [0001](0001-design.md), [0004](0004-tiefe-und-farbe.md) oder [0005](0005-projekt-leiste.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.
- **Offen** heißt: noch zu klären.

## Glas über einem Bild

**Entschieden:** Das Aussehen von [Cloudbreaker](https://github.com/Haaris-7/Cloudbreaker) gibt es als Theme, mit dem gerasterten Bild hinter dem Fenster und den Flächen aus Glas.

**Abgeleitet:**

- Es sind zwei Themes, „Cloudbreaker Evening“ und „Cloudbreaker Bright“. Beide gibt es nur dunkel. Wer das Fenster hell stellt, bekommt dort das Theme, das für hell gewählt ist.
- Das Bild deckt das ganze Fenster und steht in seiner Mitte. Jeder Punkt des Bilds ist genau eine ganze Zahl von Punkten des Bildschirms breit, bei jeder Skalierung. Sonst flimmert das Raster.
- Liste und Chat dunkeln das Bild nur ab. Das Panel rechts, die Terminals unten, die Einstellungen und alles, was sich über dem Fenster öffnet, sind Glas mit Unschärfe dahinter.
- Der Regler „Glas“ gilt auch hier. Ganz zugedreht gibt es keine Unschärfe.
- Text liegt damit zum ersten Mal auf einem Bild. Jede Schriftfarbe hat auch über der hellsten Stelle des Bilds einen Kontrast von mindestens 4,5 zu 1, und ein Test hält das fest.
- Wer das System um mehr Kontrast oder um weniger Durchsichtiges bittet, sieht kein Bild.
- Quelltext, Diffs und Nachrichten behalten eine feste Fläche.

**Offen:** weitere Bilder, und ob man ein eigenes Bild wählen kann, das Crucible selbst rastert.

## Die Seite über Crucible

**Entschieden:** Sie sieht wieder aus wie vor dem Umbau: oben das Zeichen, der Name, ein Satz und die Version zum Kopieren, darunter die Angaben und die Arbeit anderer.
