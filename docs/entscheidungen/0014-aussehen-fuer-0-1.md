# 0014: Aussehen für 0.1.0

Stand 23.12.2026. Anlass: Vor dem ersten Release soll Crucible an einigen Stellen besser aussehen. Wo dieses Dokument [0001](0001-design.md), [0004](0004-tiefe-und-farbe.md) oder [0005](0005-projekt-leiste.md) widerspricht, gilt dieses.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.
- **Offen** heißt: noch zu klären.

## Glas über einem Bild

**Entschieden:** Das Aussehen von [Cloudbreaker](https://github.com/Haaris-7/Cloudbreaker) gibt es als Theme, mit dem gerasterten Bild hinter dem Fenster und den Flächen aus Glas.

**Abgeleitet:**

- Cloudbreaker gibt es als zwei Themes, „Cloudbreaker Evening“ und „Cloudbreaker Bright“.
- Das Bild deckt das ganze Fenster und steht in seiner Mitte. Jeder Punkt des Bilds ist genau eine ganze Zahl von Punkten des Bildschirms breit, bei jeder Skalierung. Sonst flimmert das Raster.
- Liste und Chat dunkeln das Bild nur ab. Das Panel rechts, die Terminals unten, die Einstellungen und alles, was sich über dem Fenster öffnet, sind Glas mit Unschärfe dahinter.
- Der Regler „Glas“ gilt auch hier. Ganz zugedreht gibt es keine Unschärfe.
- Text liegt damit zum ersten Mal auf einem Bild. Jede Schriftfarbe hat auch über der hellsten Stelle des Bilds einen Kontrast von mindestens 4,5 zu 1, und ein Test hält das fest.
- Wer das System um mehr Kontrast oder um weniger Durchsichtiges bittet, sieht kein Bild.
- Quelltext, Diffs und Nachrichten behalten eine feste Fläche.

**Offen:** ob man ein eigenes Bild wählen kann, das Crucible selbst rastert, und ob es Bilder für ein helles Fenster gibt.

## Themes

**Entschieden:** Ohne Bild gibt es nur noch ein helles und ein dunkles Theme. Alle anderen liegen über einem Bild, von Bergen, Polarlicht oder dem Weltall, das wie das von Cloudbreaker gerastert ist. Knöpfe und Verläufe haben die Farben des Bilds. Die Auswahl in den Einstellungen richtet sich danach. Glas und Abdunklung sind so stark wie bei Cloudbreaker und die Farben nicht zu kräftig, damit jeder Text gut zu lesen ist.

**Abgeleitet:**

- Zu Cloudbreaker kommen zehn Themes: Alpenglow, Ember, Rose, Iris, Aurora, Grove, Carina, Andromeda, Keyhole und Graphite. Damit gilt die Liste der Themes in [0001](0001-design.md) nicht mehr.
- Alle mit Bild gibt es nur dunkel. Wer das Fenster hell stellt, bekommt dort das Theme, das für hell gewählt ist.
- Wer eines der früheren Themes gewählt hatte, bekommt im Dunkeln das mit Bild in derselben Farbe: Grove, Ember und Iris heißen noch so, aus Ocean wird Carina und aus Orchid wird Rose. Im Hellen bekommt er das helle Theme.
- `tools/scenes.py` macht aus einem Foto das Bild: 768 × 480 Punkte, elf Stufen von Schwarz an in einer oder zwei Farben, geordnet gerastert, nach unten schwarz. Keine Stufe ist heller als der Himmel von Cloudbreaker, damit alles lesbar bleibt. Die Farben sind gedämpft, und was fein und unruhig ist, etwa Sterne, ist schwächer als auf dem Foto.
- Die Fotos sind gemeinfrei oder unter CC0. Woher jedes kommt, steht in `tools/licenses.toml`.
- In den Einstellungen steht jedes Theme als kleines Fenster mit seinem Bild: oben „Crucible Hell“ und „Crucible Dunkel“, darunter die mit Bild, zuletzt die eigenen.
- Ein Klick zeigt das Theme sofort: Ein Fenster, das immer hell ist, wird für ein dunkles Theme dunkel, und umgekehrt. Wer dem System folgt, tut das weiter. Dann sind zwei Karten gewählt, und Sonne und Mond sagen, welche wofür gilt.

## Projektleiste

**Entschieden:** Die Leiste mit den Projekten aus [0005](0005-projekt-leiste.md) kommt zurück. Die Projekte stehen links wie die Server bei Discord, daneben nur die Threads des gewählten.

**Abgeleitet:**

- Oben steht das Zeichen von Crucible für alle Projekte, darunter jedes Projekt als Kachel von 40 px mit seinem Bild oder seinen zwei Buchstaben. Das gewählte hebt sich ab und hat einen Strich am Rand des Fensters.
- An der Ecke einer Kachel steht, was in diesem Projekt am wichtigsten ist: etwas wartet, etwas ist fehlgeschlagen oder etwas ist fertig. Es ist dasselbe Zeichen in derselben Farbe wie am Thread in der Liste. Rund um das Zeichen ist die Kachel ausgeschnitten, damit dort der Hintergrund zu sehen ist und kein Kreis in einer eigenen Farbe.
- Arbeitet in einem Projekt ein Agent, läuft ein Licht um den Rand seiner Kachel, auch neben einem solchen Zeichen. Ein Punkt sagt das nicht deutlich genug.
- Angeheftete Threads stehen in ihrem Projekt oben und nirgends sonst. Ihr Projekt steht deshalb nicht an ihnen.
- Unten in der Leiste stehen die Wege, die vorher unter der Liste standen: Pull Requests, Issues, Nutzung, Umgebungen, Maschinen, Eingang und in der Ecke die Einstellungen.
- Ist ein Projekt gewählt, steht sein Name über der Liste und öffnet sein Menü. In der Liste entfällt die Überschrift, und alle seine Threads stehen da. Bei allen Projekten sieht die Liste aus wie bisher.
- Wer einen Thread oder einen neuen Entwurf eines anderen Projekts öffnet, ist danach in der Leiste dort. Sind alle Projekte gewählt, bleibt es dabei.
- Wer ein Projekt wählt, kommt zu dem Thread, den er dort zuletzt offen hatte.
- Strg+Alt+↓ und Strg+Alt+↑ gehen durch die Leiste, mit „Alle Projekte“ über dem ersten.
- Kacheln lassen sich ziehen, ein Rechtsklick öffnet das Menü des Projekts. Angeheftete Projekte stehen oben.
- Die Leiste bleibt, wenn die Liste ausgeblendet ist. Wer sie nicht will, schaltet sie unter „Allgemein“ ab. Dann ist alles wie vorher, mit dem Filter über der Liste.
- Die Leiste nimmt 60 Punkt. Damit daneben alles bleibt wie bisher, öffnet sich das Fenster 1340 statt 1280 Punkt breit, und das kleinste ist 780 statt 720 Punkt breit.
- Der Filter über der Liste ist mit der Leiste nur da, wo es mehrere Computer gibt, oder solange die Liste auf mehrere Projekte beschränkt ist.

## Pull Requests und Issues

**Entschieden:** Die Listen und die Seiten eines Pull Requests und eines Issues sehen aus wie in [refined-t3code](https://github.com/giovaborgogno/refined-t3code). Dessen Seitenleiste kommt nicht dazu.

**Abgeleitet:**

- Jeder Eintrag steht in einer Zeile von 36 px, in Gruppen, die sich einklappen lassen. Ein Vorsatz wie „fix(cart):“ ist leiser als der Rest des Titels.
- Ab 672 Punkt Breite stehen Zustand, Reviewer, Checks, Branch, Dateien und Labels rechts neben dem Gespräch. Auf schmaleren Seiten stehen sie darüber.
- Kommentare sind Karten, Ereignisse einzelne Zeilen dazwischen, das älteste zuerst. Das Feld für einen Kommentar bleibt unten stehen.
- Labels stehen nur auf der Seite, nicht in der Liste.
- Zuoberst steht die Gruppe „Braucht dich“ (**vom Nutzer gewünscht**, 24.12.2026): erst eigene Pull Requests, an denen etwas klemmt (Änderungen gewünscht, Konflikte, fehlgeschlagene Checks), dann die, die sich mergen lassen, dann die, die auf ein Review von einem selbst warten. Die übrigen Gruppen wiederholen sie nicht. Das gilt für die übliche Reihenfolge. Jede andere gibt eine einzige Liste ohne Gruppen, und ihr Knopf nennt sie beim Namen.
- In diesen Zeilen steht der Grund in Worten, solange der Titel daneben ganz zu lesen ist (**vom Nutzer gewünscht**, 24.12.2026). Unter dem Zeiger oder mit der Tastatur erscheint am Ende der eine Knopf dazu: mergen, prüfen oder öffnen. Er liegt über dem, was dort steht, und verschiebt nichts. Mergen fragt an derselben Stelle noch einmal nach. Die Aktionen mit Umschalt bleiben.
- Mergen lässt sich auch, was kein Review verlangt und dessen Checks alle bestanden sind.
- Auf der Seite eines Pull Requests sagt ein Satz unter dem Titel, wie es steht, mit dem Knopf dazu (**vom Nutzer gewünscht**, 24.12.2026). Oben in der Leiste steht der Knopf erst, wenn der Satz aus dem Blick gerollt ist.
- Bei Issues steht „Dir zugewiesen“ in der Zeile, wenn man es selbst ist (**vom Nutzer gewünscht**, 24.12.2026). Wer man dort ist, sagt das Programm des Dienstes oder ein eigener Pull Request. Weiß es keiner von beiden, steht dort nichts.
- Solange eine Liste lädt, steht dort eine einzige ruhige Zeile statt grauer Balken (**vom Nutzer gewünscht**, 24.12.2026).
- In den Glas-Themes scheint das Bild auch durch diese Seiten. Die Überschriften der Abschnitte scrollen dort mit, denn oben stehend müssten sie den Text unter sich mit einem Balken verdecken.
- Wer etwas gemergt oder geschlossen hat und ob ein Review vom Team statt von einem selbst gewünscht ist, sagt der Dienst nicht. Deshalb steht beides nirgends.

## Fenster und Eingabefelder

**Entschieden:** Crucible zeichnet seine Titelleiste selbst, und die Fensterknöpfe stehen darin. Um die Eingabefelder für Nachrichten und Kommentare liegt kein weißer Rand.

**Abgeleitet:**

- Unter Windows und Linux stehen die Knöpfe rechts in der obersten Zeile, unter macOS links. Was die App dort zeigt, hält ihnen auf jeder Seite Platz frei, auch neben einem Pull Request.
- Ist die Randfarbe eines dunklen Themes durchscheinend, bleibt es auch der Rand des Eingabefelds. Ein Test hält ihn in jedem mitgelieferten Theme leise.

## Die Seite über Crucible

**Entschieden:** Sie sieht wieder aus wie vor dem Umbau: oben das Zeichen, der Name, ein Satz und die Version zum Kopieren, darunter die Angaben und die Arbeit anderer. Dort stehen nur Lucide, T3 Code, OpenCode und Blood.

**Entschieden am 24.12.2026:** Alle anderen Lizenzhinweise stehen wie bei T3 Code in der App und nicht als Markdown im Repository.

**Abgeleitet:** Von der Seite führt eine Zeile zu den Open-Source-Lizenzen. Dort stehen alle Bibliotheken, Schriften, Zeichen und Bilder mit ihren Lizenztexten und einer Suche. Der Bau sammelt sie aus `Cargo.lock` und `tools/licenses.toml`. Eigene Projekte des Autors stehen nicht darin.
