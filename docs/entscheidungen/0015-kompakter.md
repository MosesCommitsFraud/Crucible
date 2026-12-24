# 0015: Kompakter

Stand 24.12.2026. Anlass: [refurnish](https://github.com/maria-rcks/refurnish) ändert an T3 Code vieles so, wie Crucible es auch haben soll. Übernommen wird nur, was dort anders ist als in T3 Code, und ohne die Farben. Was Crucible vorher bewusst anders entschieden hat, bleibt. Dazu gehört die Projektleiste aus [0014](0014-aussehen-fuer-0-1.md).

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Liste der Threads

**Entschieden:** Eine Zeile sagt, worauf ihr Thread wartet. Alles ist kompakter. Die Leiste mit den Projekten bleibt, wie sie ist. Wird es eng, steht statt „Genehmigung“ oder „Fehlgeschlagen“ nur das Zeichen da. Auch über einem Hintergrundbild sieht alles gut aus.

**Abgeleitet:**

- Die Threads des gewählten Projekts stehen nach dem, was sie brauchen: Angeheftet, Braucht dich, In Arbeit, Entwürfe, Ruhend. Jeder Teil hat eine schlichte Überschrift mit seiner Zahl. Ein leerer ist nicht da, und ein Druck auf die Überschrift klappt ihn zu. Der offene Thread bleibt auch dann zu sehen.
- Bei allen Projekten stehen die Threads weiter in den Ordnern ihrer Projekte, mit den Zeilen von bisher. Wer die Ordner in den Einstellungen abschaltet, sieht dieselben Teile für alle Projekte zusammen. Vorher war das eine einzige Liste.
- „Braucht dich“ hat zuerst, was auf eine Antwort wartet oder fehlgeschlagen ist, dann, was fertig und noch nicht gelesen ist, jeweils das Neueste oben. Was arbeitet, bleibt an seinem Platz, solange man nichts Neues schreibt.
- Was in Arbeit ist, ist nicht mehr von selbst eingeklappt.
- Nach einer Pause von sechs Stunden zählt, was davor fertig wurde, nicht mehr als neu und steht unter „Ruhend“. Es bleibt ungelesen. Was man selbst als ungelesen markiert hat, bleibt oben.
- Eine Zeile ist 46 px hoch. Links steht ein kleiner Punkt für „wartet“, „fehlgeschlagen“ oder „neu“ oder ein Ring für „arbeitet“, daneben der Titel und rechts nur die Zeit. Bei laufender Arbeit ist es ihre Dauer.
- Darunter steht der Befehl, der eine Freigabe braucht, die Frage oder der Fehler. Sonst steht dort das Projekt mit seinem Bild und der Branch. Ist in der Leiste ein Projekt gewählt, steht dort, was der Agent tut, oder der Branch.
- Am Ende dieser Zeile stehen die Pull Requests mit Nummer und Farbe ihres Zustands, die Issues, der Rechner und das Logo des Anbieters (**vom Nutzer gewünscht**, 24.12.2026). Der Name des Agenten steht nicht mehr da. Sind mehrere Pull Requests verknüpft, zeigt die Zeile die, an denen noch gearbeitet wird, höchstens zwei, und „+n“ für die anderen. Neben Issues ist es nur einer. Der eigene Rechner ist nur ein Zeichen, ein anderer hat auch seinen Namen. Die Karte unter dem Zeiger nennt bis zu vier Pull Requests mit Titel.
- Wer die Zeilen selbst angeordnet oder die zweite Zeile abgeschaltet hat, behält sie so.
- Reicht der Platz einer Zeile nicht für den Titel und das Wort des Zustands, steht nur sein Zeichen da. Gemessen wird, wie breit beide wirklich sind, und der Titel behält mindestens 96 px. Das Wort steht dann unter dem Zeiger, und ein Screenreader liest es immer vor.
- Suche und „Neuer Thread“ stehen in der Titelzeile der Liste. Die Suche ist ein Zeichen, das sich zum Feld öffnet. Ohne die Projektleiste steht daneben das Plus für ein weiteres Projekt. Darunter steht mit der Leiste wie bisher der Name des Projekts mit seinem Menü.
- Hinweise stehen am Fuß der Liste in einer einzigen Zeile. Gibt es mehrere, zeigt ein Knopf mit ihrer Zahl die anderen.
- Hat ein Limit höchstens noch 20 %, steht das am Fuß der Liste, mit dem Rest und der Zeit, bis es neu beginnt. Das Kreuz blendet es bis dahin aus, ein Druck öffnet die Nutzung (**vom Nutzer gewünscht**, 24.12.2026).
- Während man einen Thread zieht, stehen unter der Liste zwei Flächen zum Zurückstellen und Erledigen. Beim Zurückstellen fragt das Menü, bis wann. Auf dem Ordner seines Projekts kommt ein weggelegter Thread zurück (**vom Nutzer gewünscht**, 24.12.2026).
- Ruht ein Thread, während Agenten noch für ihn arbeiten, steht dort eine Sanduhr und „Wartet“. Befehle im Hintergrund zählen nicht, weil ein Dev-Server immer läuft.

Das ersetzt den Abschnitt „Liste der Threads“ aus [0009](0009-vorbilder.md) für die Liste eines Projekts und „Die Liste bleibt einzeilig“ aus [0005](0005-projekt-leiste.md). Der Satz aus [0014](0014-aussehen-fuer-0-1.md), dass bei einem gewählten Projekt alle seine Threads ohne Überschrift dastehen, gilt noch für die Überschrift des Projekts.

## Infos zum Thread

**Entschieden:** Die Karte sagt, was vom Limit der Sitzung, vom Limit der Woche und vom Kontext übrig ist. Den Ordner öffnet ein Zeichen statt einer eigenen Zeile.

**Abgeleitet:**

- Eine Zeile ist 28 px hoch. Zwischen den Teilen steht eine feine Linie.
- Zuerst kommt der Rechner. Am Ende seiner Zeile steht das Programm, das den Ordner öffnet, und ein Pfeil für die anderen Programme.
- Danach kommt der Branch. Am Ende seiner Zeile stehen der nächste Schritt von Git und „…“ für alle anderen. Läuft ein Schritt oder ist gerade einer gelungen, steht das in einer eigenen Zeile darunter.
- Es folgen Pull Request und Issues, die Änderungen mit + und −, weitere Repositories und die Projektaktionen. Womit die Änderungen verglichen werden, steht unter dem Zeiger.
- Dann stehen dort die Limits als Zahl, ohne Balken. Eines, das schneller verbraucht wird, als seine Zeit vergeht, trägt ein Zeichen. Der Kontext hat einen dünnen Balken und daneben den Knopf, der ihn zusammenfasst. Wozu ein Anbieter nichts sagt, fehlt.
- Limits und Kontext sind von Anfang an zu sehen. Wer sie abgewählt hat oder die Teile der Karte umgeordnet hat, behält das.
- Verschiebt man den Rechner oder den Branch, gehen die Zeichen an seinem Ende mit. Stehen sie in einer eigenen Reihenfolge nicht direkt dahinter, sind sie wieder eigene Zeilen.
- Was man an der Karte selbst einstellt, bleibt: Breite, Umfang, Hintergrund, Linien, Programme, Inhalt und Reihenfolge. Das hier ist nur, wie sie ohne eigene Wahl aussieht. Stehen die Programme als Symbole nebeneinander, haben sie wieder eine eigene Zeile.
- Ist neben dem nächsten Schritt eines Pull Requests kein Platz für „1 fehlgeschlagen“, steht dort nur die Zahl.
- In einem niedrigen Fenster lässt die Karte wie bisher weg, was am wenigsten zählt. Weil sie kompakter ist, kommt das später.
- Sind es mehr als zwei Limits, steht nur das knappste da und klappt die anderen auf. Server, laufende Befehle und die Abstammung lassen sich ebenso einklappen, und die Karte merkt sich das.
- Der Balken des Kontexts ist nach dem geteilt, was darin liegt. Die Zahlen stehen unter dem Zeiger.
- Ein Subagent hat zwei Zeilen: sein Name, darunter Modell, Aufwand und was er gerade tut.
- Ob die Karte bei einem Thread von Anfang an offen ist, lässt sich einstellen.

Das ersetzt die Reihenfolge aus dem Abschnitt „Infos zum Thread“ in [0009](0009-vorbilder.md).
