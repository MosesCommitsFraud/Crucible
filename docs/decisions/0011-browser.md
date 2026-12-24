# 0011: Der Browser

Stand 21.12.2026. Anlass: Plan 7.7, ein Browser, den der Nutzer und die Agenten gemeinsam bedienen.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Gestreamt, nicht eingebettet

**Entschieden** (Plan 7.7): Der Daemon startet Chromium ohne Fenster und steuert es über CDP. Das Fenster zeigt die Bilder und schickt Maus und Tastatur zurück.

**Abgeleitet** aus Spike S4 ([Messungen](../measurements.md)): Vom Druck bis zum entpackten Bild vergehen lokal 8 ms in der Mitte und 24 ms bei 95 %, auch bei doppelter Pixeldichte. Das ist schnell genug, also gibt es keine eingebettete Engine für den lokalen Fall. Ein Weg für diesen Rechner, für Server und für Agenten.

## Wo er läuft

**Abgeleitet:**

- Jedes Projekt hat einen Browser im Daemon des Rechners, auf dem seine Threads arbeiten. `localhost` meint deshalb immer den Rechner des Agenten, auch auf einem Server.
- Jeder Browser hat sein eigenes Profil bei den Daten von Crucible, je Projekt. Anmeldungen bleiben bis zum nächsten Mal, mischen sich aber nicht zwischen Projekten.
- Daneben gibt es Profile mit Namen und Inkognito. Ein Profil mit Namen gilt in allen Projekten; ohne eines bleibt es beim Profil des Projekts. Welches üblich ist, weiß der Daemon, weil auch Agenten es benutzen. Für einen Thread lässt sich im Menü ein anderes wählen. Inkognito wird gelöscht, sobald sein Browser anhält. Wer ein Profil entfernt oder leert, tut das auf allen verbundenen Rechnern, und der Eintrag verschwindet erst, wenn jeder gelöscht hat.
- Crucible nimmt ein installiertes Chromium, Chrome oder Edge, oder das aus `CRUCIBLE_CHROMIUM`. Ist keins da, steht das im Tab.
- Der Browser startet beim ersten Öffnen und läuft weiter, solange der Daemon läuft.

## Im Fenster

**Abgeleitet:**

- Ein Tab „Browser“ neben Änderungen, Dateien und Kontext. Oben Zurück, Vor, Neu laden (oder Stoppen, solange die Seite lädt), die Adresse und das Menü „Mehr“ mit neuem Tab, hartem Neuladen, Konsole, Erscheinungsbild, Zoom und dem Löschen von Cookies und Cache. Hat der Browser mehrere Tabs, stehen sie darunter.
- Die Seite bekommt genau die Größe ihres Platzes und die Pixeldichte des Fensters, höchstens 2. Das Bild steht oben in der Mitte in Punkten der Seite, so ist ein Punkt im Bild derselbe Punkt in der Seite.
- Eine Adresse ohne Schema wird für `localhost`, `127.0.0.1` und `*.localhost` zu `http://`, sonst zu `https://`. Was keine Adresse ist, geht an die Suchmaschine aus den Einstellungen, ohne Wahl an DuckDuckGo. Was kein Tab zeigen kann, etwa `mailto:`, öffnet sich nicht, und `javascript:` auch nicht: Ein eingefügtes Skript liefe sonst als die offene Seite.
- Ein Druck auf die Seite gibt ihr die Tastatur. Text geht als Text hinein, andere Tasten mit ihren Namen im Web, Kürzel mit ihren Modifikatoren. Das Rad scrollt die Seite.
- Bilder kommen als JPEG mit Qualität 80, wie in S4 gemessen.
- Ist auf dem Rechner des Threads kein Chromium, Chrome oder Edge, bietet der Tab an, eine eigene Kopie zu laden. Erst auf Knopfdruck, nie von selbst, denn es sind gut 100 MB.
- Geladen wird Chrome for Testing ohne Fenster in einer festen Version. Vor dem Entpacken wird die SHA-256 geprüft. Google veröffentlicht keine, deshalb sind sie aus den Downloads berechnet und mit dem MD5 aus Googles Speicher abgeglichen. Eine neue Version kommt mit einer neuen Version von Crucible.
- Für Laden und Entpacken nutzt Crucible die Programme des Systems (`curl`, `tar` oder `unzip`), keine eigene HTTP-Bibliothek.
- Warnungen und Fehler der Seite, auch fehlgeschlagene Anfragen, zählt ein Knopf in der Leiste, sobald es welche gibt. Er öffnet die Konsole unter der Seite. Eine neu geladene Seite fängt leer an. Was vor dem Zeigen kam, schickt Chromium nach. Einfache Logs zeigt das Fenster nicht, die Agenten bekommen sie mit `browser_console`.
- Der Zoom geht von 25 bis 500 %, in den Stufen eines Browsers. Das Erscheinungsbild ist wie das System, hell oder dunkel. Beides gilt je Tab und bleibt beim Wechsel. Womit ein neuer Tab beginnt, steht in den Einstellungen auf der Seite „Browser“.
- Links aus dem Chat und aus Terminals öffnen sich im Browser des Systems oder, wenn der Nutzer das einstellt, in einem neuen Tab neben dem Chat. Mit ⌘ oder Strg öffnen sie sich immer im System. Im Terminal genügt ein Klick, außer das Programm darin will die Maus.
- Die Gerätesymbolleiste gibt der Seite eine eigene Größe: ein Gerät aus der Liste oder freie Maße von 240 bis 3840 Punkten. Die Seite steht dann in der Mitte vor einer etwas abgesetzten Fläche und wird verkleinert, bis sie ganz zu sehen ist.
- Zoom macht die Seite in ihren eigenen Punkten kleiner und zeichnet sie entsprechend größer. Der Platz bleibt gefüllt, und Chromium zeichnet scharf bis zur doppelten Dichte.
- Als Gerät aus der Liste hält sich die Seite für eins mit Berührung. Eine Seite ohne `viewport`-Angabe legt sich dann 980 Punkte breit an, wie auf einem echten Telefon.
- Ein leerer Tab bietet die letzten Seiten des Projekts an und was der Thread gestartet hat. Diesen Verlauf hält das Fenster auf seinem Rechner, höchstens 50 Seiten je Projekt und ohne Name und Passwort in der Adresse. Inkognito und der eigene Browser eines Subagenten kommen nicht hinein.
- Kommt eine Seite nicht, zeichnet das Fenster selbst, woran es lag, mit dem Fehlercode von Chromium und „Neu laden“.
- Was eine Seite fragt (Hinweis, Ja oder Nein, eine Eingabe, das Verlassen, eine Anmeldung per HTTP, Dateien), steht im Fenster über der Seite, denn Chromium hat kein eigenes Fenster dafür. Schaut niemand zu oder wechselt der Nutzer den Tab, gilt es als abgelehnt, sonst stünde die Seite still. Name und Passwort einer Anmeldung gehen nur an diese Seite und werden nicht gespeichert.
- Auswahllisten zeichnet das Fenster als eigenes Menü. In Rahmen mit eigenem Prozess und ab 2000 Einträgen bleibt es bei Chromium, dort hilft die Tastatur.
- Kopieren in der Seite legt den Text in die Zwischenablage des Fensters, Einfügen nimmt ihn von dort. Die Zwischenablage auf dem Rechner des Browsers bleibt unberührt.
- Dateien für eine Seite wählt der Nutzer auf seinem Rechner. Läuft der Browser woanders, reisen sie mit, zusammen höchstens 11 MB.
- Einen Download legt der Browser auf seinem Rechner ab. Das Fenster fragt, wohin er soll, und holt ihn erst dann. Nicht geholte Downloads verschwinden nach einem Tag.
- Ein kleiner Zeiger zeigt, wo ein Agent gerade drückt.
- Zeigt das Panel den Browser nicht, kann er über dem Chat schweben: wenn ein Agent eine Seite öffnet (außer er sagt `background`), wenn sich das Panel über einer Seite schließt, oder über den Knopf in der Leiste. Die ersten beiden schaltet „Schwebende Vorschau automatisch anzeigen“ ab. Die Seite behält dabei ihre Größe und wird nur kleiner gezeichnet, und sie nimmt dort dieselben Eingaben. Wo und wie groß die Vorschau steht, gilt je Thread, bis das Fenster zugeht.
- Ein Port, den ein Programm des Threads öffnet, öffnet sich in einem neuen Tab dieses Browsers und nicht im Browser des Systems. Dort wäre `localhost` dieser Rechner und nicht der des Threads.
- Öffnet ein Agent einen Tab, sieht ihn das Fenster sofort in der Reihe der Tabs.
- Den Titel einer Seite meldet die Seite selbst, sobald er sich ändert. Chromium meldet ihn nicht zuverlässig, wenn ein Skript ihn setzt.
- Hat 15 Minuten lang weder ein Fenster einen Tab gezeigt noch ein Agent den Browser benutzt, hält er an. Beim nächsten Mal startet er wieder, mit dem Profil und also den Anmeldungen.
- Bildschirmfotos und Aufnahmen der Agenten bleiben einen Tag.

## Agenten

**Entschieden** (Plan 7.7): Agenten öffnen, lesen, klicken, tippen, warten, führen Skripte aus und machen Bildschirmfotos. Solange du steuerst, wartet der Agent.

**Abgeleitet:**

- Die Werkzeuge sind eine eigene Gruppe „Browser“ der Werkzeuge von Crucible und aus, bis der Nutzer sie einschaltet. Sie klicken und tippen, und das im Profil des Projekts, also mit den Anmeldungen des Nutzers dort. Das Einschalten ist die Freigabe dafür. Der Schalter steht auf der Seite „Browser“ der Einstellungen, und ein Projekt kann es anders halten.
- Agenten arbeiten im selben Browser, den der Nutzer neben dem Chat sieht. Jeder Schritt ist dort zu sehen, und der Nutzer kann jederzeit eingreifen.
- `browser_read` gibt Titel, Adresse, Text und nummerierte Elemente. `browser_click` und `browser_type` nehmen diese Nummern und drücken wie mit der Maus. Die Nummern gelten bis zum nächsten Lesen.
- `browser_go` führt einen offenen Tab woandershin, `browser_close` schließt ihn. `browser_act` kann, was eine Hand sonst noch tut: zeigen, eine Taste drücken, scrollen, in einem Menü wählen, ziehen und Dateien in ein Feld legen.
- Ein Dialog der Seite hält den Agenten nicht auf. Er erfährt den Text und antwortet mit `browser_dialog`. Vorher tut kein Werkzeug etwas in diesem Tab. Schaut jemand zu, kann auch der Nutzer antworten. Eine Anmeldung beantwortet nur der Nutzer.
- `browser_view` gibt einem Tab eine Größe und helle oder dunkle Farben. Zeigt ihn ein Fenster, ändert sich dort dieselbe Einstellung, die auch der Nutzer hat. Sonst gilt es, bis ein Fenster den Tab zeigt und sie übernimmt.
- An Tabs, die Agenten benutzt haben, bleibt Crucible angeschlossen, damit ein Dialog auch dann wartet, wenn gerade kein Werkzeug läuft.
- Ohne Angabe nimmt ein Werkzeug den Tab, den die Agenten des Projekts zuletzt benutzt haben.
- `browser_console` gibt Warnungen, Fehler, nicht gefangene Ausnahmen und fehlgeschlagene Anfragen seit dem Laden. Chromium hebt sie auf, bis jemand fragt. Einfache Logs von vorher hebt es nicht immer auf.
- Ein Bildschirmfoto landet als PNG bei den Daten von Crucible. Der Agent bekommt den Pfad und sieht es mit seinem eigenen Werkzeug für Bilder an.
- `browser_record_start` und `browser_record_stop` machen ein Video von einem Tab, mit dem Zeiger des Agenten. Das Video entsteht in einer zweiten, unsichtbaren Seite desselben Chromium, also ohne weiteres Programm. Es liegt bei den Bildschirmfotos, verschwindet mit ihnen und wird höchstens 50 MiB groß. Auf Wunsch zeigt es auch gedrückte Tasten und Mausklicks, die des Nutzers ebenso. Was in ein Passwortfeld, einen Rahmen oder ein Element der Seite mit eigenem Namen geht, zeigt es nie, denn dort ist die Art des Feldes nicht sicher zu erkennen. Bildrate (30 oder 60) und Anzeigen gelten für den Rechner, auf dem der Browser läuft.
- „Steuerung übernehmen“ steht in der Leiste, sobald die Gruppe eingeschaltet ist. Solange du steuerst, wartet jedes Werkzeug bis zu einer Minute und sagt dem Agenten dann, dass du steuerst.
- Selbstständig sind hier Threads, die ein anderer Agent gestartet hat: Subagenten und Arbeiter eines Teams. Sie bekommen einen eigenen Browser mit leerem, temporärem Profil. Es verschwindet, wenn der Browser anhält. Das Fenster zeigt ihnen diesen Browser und sagt, dass deine Anmeldungen fehlen.
- Der Schalter „Anmeldungen im Browser teilen“ auf derselben Seite gibt auch ihnen den Browser des Projekts. Er ist aus, bis du ihn einschaltest. Das ist die ausdrückliche Freigabe aus Plan 7.7.

## Offen

- Nichts aus Plan 7.7.
