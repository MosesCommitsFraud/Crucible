# 0008: Pull Requests über das Programm des Hosters

Stand 20.12.2026. Anlass: Ein Thread arbeitet meist auf einem Branch, und zu dem gehört oft ein Pull Request. Crucible soll zeigen, wie es um ihn steht, ohne dass man das Fenster wechselt. Ergänzt die Abschnitte 7.3 und 7.4 im [Plan](../plan.md) und ist der erste Schritt zu [#25](https://github.com/MosesCommitsFraud/Crucible/issues/25).

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Woher Crucible es weiß

**Entschieden** (Plan, 7.4): Zuerst GitHub. Der Zugang ist eine Schnittstelle, weitere Hoster kommen bei Bedarf.

**Abgeleitet:**

- Der Daemon fragt GitHubs eigenes Programm `gh` (`gh pr view --json …`) im Ordner des Threads. `gh` bringt seine eigene Anmeldung mit, also speichert Crucible kein Token und fragt nach keinem.
- `gh` darf nie auf eine Eingabe warten. Es läuft ohne Eingabe, ohne Rückfragen (`GH_PROMPT_DISABLED`) und unter Windows ohne eigenes Fenster. Nach 20 Sekunden gilt es als stumm.
- Fehlt `gh`, ist es nicht angemeldet oder hat der Branch keinen Pull Request, ist die Antwort dieselbe: Es gibt keinen zu zeigen. Ob `gh` installiert ist, sagen die Einstellungen unter Versionsverwaltung.
- Die Abfrage geht an einen Server. Das Fenster fragt deshalb nur für den offenen Thread: beim Öffnen, nach einem Push und danach einmal je Minute.

## Was das Fenster zeigt

**Abgeleitet:**

- In der Kopfzeile des Threads, rechts neben dem Titel, steht ein Zeichen für den Zustand (offen, Entwurf, gemergt, geschlossen) mit der Nummer. Daneben steht, wie die Checks des letzten Commits stehen: das Schlechteste von fehlgeschlagen, laufend und bestanden. Die Beschriftung für Screenreader nennt alle drei Zahlen.
- Ein Klick öffnet den Pull Request im Browser. Der Titel steht im Hinweis.

## Erledigen nach dem Merge

**Entschieden** (Plan, 7.1): Ein Thread wird erledigt, wenn sein Pull Request gemergt oder geschlossen ist ([#83](https://github.com/MosesCommitsFraud/Crucible/issues/83)). Anheften schaltet das ab, die Frist für das Erledigen nach Ruhe ebenso, wenn sie aus ist.

**Abgeleitet:**

- Nur ein Thread mit eigenem Branch. Auf einem gemeinsamen Branch gehört der Pull Request nicht ihm allein.
- Nur ein ruhender: Es läuft nichts, keine Frage und keine Nachricht wartet, er ist weder angeheftet noch zurückgestellt.
- Der Daemon fragt dafür auch ohne Fenster, je Thread höchstens alle 30 Minuten.
- Hat jemand den Thread nach dem Ende des Pull Requests wieder hervorgeholt, bleibt er. `gh` nennt dafür den Zeitpunkt von Merge oder Schließen.

## Offen

- Liste, Detail, Review, Checks mit Logs, Mergen und Erstellen aus Abschnitt 7.4. Issues aus Abschnitt 7.3.
