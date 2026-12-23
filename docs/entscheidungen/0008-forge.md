# 0008: Pull Requests über das Programm des Hosters

Stand 20.12.2026. Anlass: Ein Thread arbeitet meist auf einem Branch, und zu dem gehört oft ein Pull Request. Crucible soll zeigen, wie es um ihn steht, ohne dass man das Fenster wechselt. Ergänzt die Abschnitte 7.3 und 7.4 im [Plan](../plan.md) und ist der erste Schritt zu [#25](https://github.com/MosesCommitsFraud/Crucible/issues/25).

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Woher Crucible es weiß

**Entschieden** (Plan, 7.4): Zuerst GitHub. Der Zugang ist eine Schnittstelle, weitere Hoster kommen bei Bedarf.

**Abgeleitet:**

- Der Daemon fragt GitHubs eigenes Programm `gh` (`gh pr view --json …`) im Ordner des Threads. `gh` bringt seine eigene Anmeldung mit, also speichert Crucible kein Token und fragt nach keinem.
- Für GitLab fragt er ebenso `glab` (`crates/forge`). Welcher Server es ist, sagt die Adresse von `origin`: der Name des Servers, sonst welches Programm dort angemeldet ist. Azure DevOps fragt er mit `curl`: `az` stellt einen Schlüssel aus, der etwa eine Stunde gilt, denn `az` startet für jede einzelne Anfrage Python neu. Er speichert ihn nicht und gibt ihn nie als Argument weiter. Für alles andere fragt er `gh`.
- Wer sich bei `gh` nicht anmelden will, gibt Crucible ein Token für einen Server von GitHub. Der Daemon prüft es dort, legt es wie die Token der MCP-Server in seinen Datenordner (`services.json`, nur für den Nutzer lesbar) und gibt es nie wieder an ein Fenster heraus.
- Bitbucket, Forgejo und Gitea und die Issues aus Linear und Jira gab es bis Dezember 2026. Der Nutzer braucht sie nicht, deshalb sind sie wieder draußen. Einträge dafür in `services.json` übergeht der Daemon.
- `gh` darf nie auf eine Eingabe warten. Es läuft ohne Eingabe, ohne Rückfragen (`GH_PROMPT_DISABLED`) und unter Windows ohne eigenes Fenster. Nach 20 Sekunden gilt es als stumm.
- Fehlt `gh`, ist es nicht angemeldet oder hat der Branch keinen Pull Request, ist die Antwort dieselbe: Es gibt keinen zu zeigen. Ob `gh` installiert ist, sagen die Einstellungen unter Versionsverwaltung.
- Die Abfrage geht an einen Server. Das Fenster fragt deshalb nur für den offenen Thread: beim Öffnen, nach einem Push und danach einmal je Minute.

## Was das Fenster zeigt

**Abgeleitet:**

- In der Kopfzeile des Threads, rechts neben dem Titel, steht ein Zeichen für den Zustand (offen, Entwurf, gemergt, geschlossen) mit der Nummer. Daneben steht, wie die Checks des letzten Commits stehen: das Schlechteste von fehlgeschlagen, laufend und bestanden. Die Beschriftung für Screenreader nennt alle drei Zahlen.
- Ein Klick öffnet den Pull Request im Browser. Der Titel steht im Hinweis.

## Die Liste eines Projekts

**Abgeleitet:**

- Sie steht auf der Seite des Projekts neben Threads und Aktionen: offene oder abgeschlossene, die neuesten zuerst, höchstens 50. Ein Knopf in der Seitenleiste und die Befehlspalette führen dorthin.
- Gefragt wird, wenn die Liste zu sehen ist, und auf Knopfdruck. Nichts fragt im Hintergrund.
- Beschreibung, Checks und Kommentare kommen erst, wenn einer aufgeklappt wird.
- Hier sagt Crucible, warum es nichts zeigen kann: kein `gh`, keine Anmeldung, kein Server bei GitHub.
- Was dort steht, haben womöglich Fremde geschrieben. Aus dem Text öffnen sich nur Webseiten, und nur auf Klick.

## Erstellen und mergen

**Entschieden** (Plan, 2 und 7.4): Kein Beitrag nennt einen Agenten als Autor. Ein Merge ist an den geprüften Commit gebunden.

**Abgeleitet:**

- Unter den Änderungen eines Threads steht immer der nächste Schritt: committen, pushen, Pull Request erstellen, freigeben, mergen. Die Box neben dem Chat bietet denselben an.
- Ziel ist der Branch, von dem der Worktree abzweigt, wenn der Server ihn hat, sonst der übliche Branch des Servers.
- „Pull Request erstellen“ erscheint nur, wenn `gh` ausdrücklich sagt, dass es keinen gibt. Fehlt das Programm oder die Anmeldung oder ist es ein anderer Hoster, gibt es nichts zu erstellen.
- Ein einzelner Commit gibt den Titel vor. Mehrere stehen als Liste in der Beschreibung, unter dem Titel des Threads.
- Vor dem Merge fragt das Fenster nach und nennt fehlgeschlagene und laufende Checks. Sie verhindern den Merge nicht, das entscheiden die Regeln des Repositorys. Konflikte verhindern ihn.
- `gh` bekommt den Commit, der im Fenster zu sehen war (`--match-head-commit`). Kam inzwischen etwas dazu, lehnt GitHub ab.
- Ein Squash-Commit bekommt nur Titel und Nummer. Sonst trägt GitHub die Autoren aller Commits ein, auch Agenten.
- Der Branch bleibt nach dem Merge bestehen. Aufräumen gehört zum Worktree.

## Erledigen nach dem Merge

**Entschieden** (Plan, 7.1): Ein Thread wird erledigt, wenn sein Pull Request gemergt oder geschlossen ist ([#83](https://github.com/MosesCommitsFraud/Crucible/issues/83)). Anheften schaltet das ab, die Frist für das Erledigen nach Ruhe ebenso, wenn sie aus ist.

**Abgeleitet:**

- Nur ein Thread mit eigenem Branch. Auf einem gemeinsamen Branch gehört der Pull Request nicht ihm allein.
- Nur ein ruhender: Es läuft nichts, keine Frage und keine Nachricht wartet, er ist weder angeheftet noch zurückgestellt.
- Der Daemon fragt dafür auch ohne Fenster, je Thread höchstens alle 30 Minuten.
- Hat jemand den Thread nach dem Ende des Pull Requests wieder hervorgeholt, bleibt er. `gh` nennt dafür den Zeitpunkt von Merge oder Schließen.

## Offen

- Review, Dateien, Filter und Checks mit Logs aus Abschnitt 7.4. Reviewer, Labels und Auto-Merge. Beiträge aus einem Fork. Issues aus Abschnitt 7.3.
