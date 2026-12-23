# 0006: Nutzung

Stand 20.12.2026. Anlass: Wer mit Agenten arbeitet, soll sehen, was sie verbraucht haben und was das verursacht hat, ohne zu raten. Ergänzt Abschnitt 7.5 im [Plan](../plan.md).

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Was die Seite zeigt

**Entschieden:**

- Die Nutzung ist klar verständlich und aufgeschlüsselt: Man sieht, was die Summe verursacht hat.
- Sie muss nicht aussehen wie bei anderen Programmen.

**Abgeleitet:**

- Die Seite steht in den Einstellungen und hat in der Leiste unten links einen eigenen Knopf.
- Am Fuß der Thread-Liste steht, was die letzten 24 Stunden gekostet haben. Die Zeile führt zur Seite. Hat in dieser Zeit kein Agent gearbeitet, steht dort nichts. Nennt kein Agent einen Preis, stehen dort Tokens.
- Das Fenster fragt dafür alle fünf Minuten nach, und sobald eine Anfrage endet.
- Oben wählt man den Zeitraum (24 Stunden, 7, 30 oder 90 Tage) und was gezählt wird (Kosten oder Tokens).
- Darunter steht eine Zahl: die Summe des Zeitraums. Daneben steht das jeweils andere Maß, die Zahl der Anfragen und der Threads.
- Ein Verlauf zeigt einen Balken je Stunde oder Tag, der neueste rechts. Ein leerer Zeitraum behält seinen Platz als Linie.
- „Woraus die Tokens bestehen“ teilt in Eingabe, aus dem Cache gelesen, in den Cache geschrieben und Ausgabe. Jede Art hat einen Satz, der sagt, was sie ist und was sie im Verhältnis kostet. Die Arten stehen immer in Tokens, weil kein Agent meldet, was jede einzeln gekostet hat.
- „Was es verursacht hat“ teilt nach Agent, Modell, Aufwand, Projekt oder Thread, das Größte zuerst, mit Anteil und Balken. Ein Projekt oder Thread führt per Klick zu sich. Nach zwölf Zeilen fasst eine Zeile den Rest zusammen.

## Ehrlichkeit

**Abgeleitet:**

- Kosten sind der Gegenwert nach API-Preisen, so wie der Agent ihn meldet, und so beschriftet: nicht deine Abrechnung.
- Meldet ein Agent für eine Anfrage in Crucible keinen Preis und kennt Crucible keinen für das Modell, steht dort „Preis unbekannt“, und unter der Summe steht, wie viele Anfragen fehlen. Eine Null wäre eine falsche Auskunft.
- Die Seite zählt Kosten, bis man selbst wählt. Nennt im gezeigten Zeitraum keine einzige Anfrage einen Preis, zählt sie von selbst Tokens: Eine Seite, auf der überall „Preis unbekannt“ steht und das Diagramm leer bleibt, sagt nichts. Wer Kosten wählt, bekommt sie trotzdem.
- Der Satz, wie viele Anfragen ohne Preis fehlen, steht beim Preis und nicht bei den Tokens, denn Tokens zählen jede Anfrage mit. Fehlt der Preis überall, sagt „Preis unbekannt“ schon alles, und der Satz entfällt in der Token-Ansicht.
- Jede Anfrage hält fest, auf welches Modell und welchen Aufwand ihr Thread gestellt war, als sie begann. Die Aufteilung nach Modell nimmt das Modell der Anfrage. Ein Wechsel mitten im Thread verschiebt deshalb nichts.
- Der Aufwand zählt über alle Agenten hinweg, von „Standard“ für das, was der Agent von sich aus nimmt, bis „Max“. Sein Zeichen sind die Balken aus der Eingabe.
- In einem schmalen Fenster steht die Wahl der Aufteilung unter ihrem Namen statt daneben. Ebenso stehen dort Kosten oder Tokens unter dem Zeitraum und die Angaben neben der Summe unter ihr. Der Tag heißt dann kurz „24 Std.“.
- Anfragen von vor dieser Änderung kennen weder ihr Modell noch ihren Aufwand. Sie zählen zu dem, was ihr Thread jetzt hat, und die Seite sagt das, solange solche im Zeitraum liegen.
- Limits eines Abos meldet Claude Code, während es arbeitet: je Fenster (fünf Stunden, Woche, Woche je Modell) den verbrauchten Anteil, wann es neu beginnt und ob es warnt oder aufgebraucht ist. Crucible legt das mit dem Verbrauch der Anfrage ab und zeigt je Konto, was zuletzt gemeldet wurde, mit Balken und Neubeginn. Ist ein Fenster seitdem neu begonnen, steht das da statt des alten Anteils. Liegt der Verbrauch über dem Anteil der verstrichenen Zeit, sagt die Seite, dass es bei diesem Tempo vor dem Neubeginn aufgebraucht ist; im ersten Zehntel eines Fensters noch nicht. Eine Restlaufzeit rechnet sie nicht aus. Bei Codex fragt Crucible beim Start einer Sitzung danach (`account/rateLimits/read`, das liest nur das Konto und kostet nichts), danach meldet Codex Änderungen selbst; je Topf ein erstes und ein zweites Fenster mit Anteil, Dauer und Neubeginn, für einen eigenen Topf eines Modells unter dessen Namen; ein Fenster heißt dann nach seiner Dauer. OpenCode meldet nichts; wo kein Agent etwas gemeldet hat, sagt die Seite das.
- Verbrauch gelöschter Threads bleibt in der Summe und steht als „Gelöschte Threads“ in der Aufteilung.

## Woher die Zahlen kommen

**Abgeleitet:**

- Jede Anfrage speichert schon, was sie verbraucht hat. Die Seite fragt den Daemon nach allen Anfragen der letzten 90 Tage und zählt selbst zusammen. Ein Wechsel des Zeitraums oder der Aufteilung braucht deshalb keine neue Frage.
- Der Daemon liest dafür nur und über eine eigene Verbindung, wie bei der Suche in den Gesprächen. Die Arbeit der Agenten wartet nicht darauf.
- Die Seite fragt bei jedem Öffnen neu. Ein Knopf zählt auf Wunsch noch einmal zusammen.

## Was ohne Crucible lief

**Entschieden:** Die Nutzung zeigt auch, was die Agenten außerhalb von Crucible verbraucht haben.

**Abgeleitet:**

- Claude Code und Codex schreiben ihre Gespräche in eigene Verlaufsdateien. Crucible liest sie erst nach einem Ja, für jeden Agenten einzeln. Solange die Antwort fehlt, steht die Frage oben auf der Seite, danach ein Schalter am Ende. Wer ihn ausschaltet, löscht auch das Gelesene aus dem Speicher des Daemons.
- Übernommen werden Tokens, Modell, Aufwand, Ordner und Zeit, nie der Text. Nichts davon verlässt den Rechner.
- Jede Antwort zählt einmal, auch wenn eine abgezweigte oder fortgesetzte Sitzung sie wiederholt. Gespräche, die Crucible selbst geführt hat, zählen nur als Thread.
- Konten, die in Crucible angelegt wurden, haben einen eigenen Ordner, den nur Crucible nutzt. Nach ihnen wird nicht gefragt.
- Ein Ordner innerhalb eines Projekts zählt zum Projekt, jeder andere steht unter seinem Namen.
- Der Daemon merkt sich, wie weit er eine Datei gelesen hat, und liest danach nur, was dazukam. Nach einem Neustart liest er einmal alles.
- Claude Code und Codex löschen alte Verlaufsdateien nach einer Weile. Deshalb legt der Daemon jede gelesene Antwort in einer eigenen Datei in seinem Datenordner ab, mit denselben Angaben wie oben und ohne Text. Was dort steht, zählt weiter, auch wenn die Verlaufsdatei fehlt oder der Daemon neu startet. Älter als 400 Tage fällt weg. Wer das Lesen ausschaltet, löscht auch diese Ablage für den Agenten.
- Codex packt alte Verlaufsdateien (`.jsonl.zst`). Crucible liest sie wie die anderen, nach jeder Änderung einmal ganz. Steht ein Gespräch gepackt und ungepackt da, zählt es einmal.
- Grok Build schreibt am Ende jeder Anfrage in seine Verlaufsdateien, was sie verbraucht und gekostet hat, je Modell. Crucible liest auch sie erst nach einem Ja. Den Ordner einer Sitzung nennen sie nicht.
- Die Verlaufsdateien von Claude Code und Codex nennen meist keinen Preis. Crucible rechnet ihn für sie nach den veröffentlichten API-Preisen der Hersteller aus (Stand 23.12.2026, in `crates/claude/src/history.rs` und `crates/codex/src/history.rs`). Für Anfragen in Crucible gilt, was der Agent meldet, sonst dieselbe Rechnung.
- Fehlt ein Modell dort, etwa weil es neuer ist als diese Version, holt der Daemon die öffentliche Preisliste von LiteLLM von GitHub und nimmt daraus nur, was beim Hersteller selbst gilt. Ohne ein solches Modell fragt er nie danach. Er sendet dabei nichts über die Nutzung, wartet höchstens zehn Sekunden, versucht es höchstens einmal je Minute und hält eine gute Liste einen Tag lang für aktuell. Die eigenen Preise von Crucible gehen vor, denn sie sind bei den Herstellern nachgesehen. Steht ein Modell auch dort nicht, bleibt „Preis unbekannt“.

## Offen

- Limits von OpenCode, sobald es sie meldet.
- Was Claude Code oder Codex gelöscht haben, bevor Crucible es zum ersten Mal las, fehlt.
- Die Nutzung von OpenCode und Antigravity außerhalb von Crucible. Antigravity schreibt sie in eigene Datenbanken, deren Aufbau es nicht beschreibt.
- Aufteilung nach Rolle im Team und nach Rechner (Plan 7.5).
