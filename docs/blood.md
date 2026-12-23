# Backend in Blood

Stand 23.12.2026. Gilt nur für den Branch `crucible-blood`. Auf `main` bleibt das Backend in Rust, siehe [0013](entscheidungen/0013-blood.md).

**Ziel:** Das ganze Backend läuft in Blood, und wir sehen im Alltag, wie gut das geht. Ob es auf `main` kommt, entscheiden wir danach.

## Was sich ändert

Das Fenster spricht nur über eine benannte Pipe (Windows) oder einen Socket (macOS, Linux) mit dem Daemon. Diese Grenze bleibt, wie sie ist. In Blood entsteht ein zweites Programm `crucibled`, das dasselbe sagt und versteht. Das Fenster bleibt in Rust.

| Teil | Heute, Zeilen Rust mit Tests | In Blood |
|---|---|---|
| Daemon | 46.700 | neu |
| Protokoll und Zustand (`proto`, `core`) | 15.000 | neu. Die Fassung in Rust bleibt für das Fenster |
| Anbieter (`agent`, `claude`, `codex`, `opencode`, `muse`, `pi`, `acp`) | 25.800 | neu |
| Git und Server (`git`, `forge`) | 12.200 | neu. Ruft wie bisher `git`, `gh`, `glab` und `az` auf |
| Datenbank, Terminal, Übriges | 4.800 | neu |

## Stand

Stufe 1 bis 5 sind fertig. Nach dem vereinbarten Halt bei Stufe 4 ging es weiter, als Nächstes kommt Stufe 6.

Das unveränderte Fenster startet den Daemon in Blood, zeigt Projekte und Threads aus dessen Datenbank und lässt Claude Code darin arbeiten: Text im Entstehen, Werkzeuge mit Diffs, Aufgabenliste, Freigaben, Rückfragen und Pläne, Warteschlange, Lenken, Anhalten, Arbeit im Hintergrund. Neustart und Absturz übersteht alles, was bestätigt war. Eine unterbrochene Arbeit geht danach weiter.

**Mit dem echten Claude Code ist noch nichts davon gelaufen,** nur mit einem nachgestellten, der dieselben Zeilen schreibt. Mit ihm sagen beide Daemons in 676 Antworten und Ereignissen dasselbe (`blood/tests/agent.py`). Dieselben Befehle ohne Agenten vergleicht `blood/tests/state.py`, auch nach einem Abschuss mitten in der Arbeit.

Seit Stufe 5 gehen auch Änderungen und Diffs, Committen, Pushen und Holen, Zweige, Worktrees mit ihrer Einrichtung, Checkpoints und Zurücksetzen, Dateien ansehen, suchen und speichern, und Terminals samt den Aktionen eines Projekts. Terminals kommen nach einem Neustart mit ihrem Text wieder. Im echten Fenster angesehen sind Diffs und Terminal.

Beide Daemons bekommen dafür dieselben Aufgaben in echten Repositorys und mit echten Shells, und ihre Antworten sind gleich:

| Skript in `blood/tests/` | Was es vergleicht | Antworten |
|---|---|---|
| `files.py` | Dateien, Diffs, Commits, Zweige, Server | 313 |
| `trees.py` | Worktrees, Einrichtung, Submodule | 217 |
| `turns.py` | Checkpoints und Zurücksetzen | 40 |
| `terminals.py` | Terminals und Aktionen | 135 |

Was der Daemon nicht kennt, lehnt er ab und schreibt es in `crucibled.log`. Bei manchem meldet das Fenster es über dem Eingabefeld als Fehler.

### Gemessen

Beide Daemons auf demselben Rechner (Windows 11, Release-Builds). Mit dem nachgestellten Agenten (`blood/tests/speed.py`, Median aus drei Runden):

| | Blood | Rust |
|---|---|---|
| Erster Durchlauf eines Threads, mit Start des Agenten | 61 ms | 66 ms |
| Ein weiterer kurzer Durchlauf | 0,8 ms | 1,0 ms |
| Rechenzeit des Daemons dafür | 0,6 ms | 1,6 ms |
| Rechenzeit für eine Antwort aus 20.000 Stücken | 0,05 s | 0,17 s |
| Last, während 8 Agenten gleichzeitig schreiben | 2–4 % eines Kerns | 3–7 % eines Kerns |
| Last, während 8 Agenten ruhen | 0 % | 0 % |
| Eigener Speicher mit 8 Agenten | 14 MB | 13 MB |

Ohne Agenten (`blood/tests/boundary.py` dreimal, `state.py`, und einmal mit gefüllter Datenbank):

| | Blood | Rust |
|---|---|---|
| Vom Start bis zur Begrüßung, leer | 11–13 ms | 54–56 ms |
| Dasselbe mit 20 Projekten und 500 Threads | 19 ms | 49 ms |
| Diese 500 Threads an das Fenster geben | 1,4 ms | 2,1 ms |
| Ein Befehl, gespeichert und beantwortet | 198 µs | 204 µs |
| Eine Frage und ihre Antwort, Median | 16–18 µs | 20–23 µs |
| 200 Fragen auf einmal | 250.000–282.000 Antworten/s | 186.000–210.000 Antworten/s |
| Eigener Speicher in Ruhe | 8,5 MB | 8,0 MB |
| Dasselbe mit 500 Threads | 12,5 MB | 11,2 MB |
| Eigener Speicher mit 150 Verbindungen | 28 MB | 16 MB |
| Programmdatei | 7,1 MB | 35 MB |

**Was die Zahlen sagen und was nicht:**

- Blood ist hier überall mindestens so schnell wie Rust und braucht weniger Rechenzeit. Ein Teil davon liegt an der Arbeit, die der Daemon in Rust zusätzlich hat: Er sucht beim Start alle Agenten, sortiert Gesagtes für die Volltextsuche ein und stellt den Agenten eigene Werkzeuge bereit. Wie groß dieser Teil ist, wissen wir nicht.
- Für den Nutzer ist der Unterschied kaum zu merken. Ein Durchlauf dauert so lange, wie das Modell braucht. Merken lässt sich höchstens der Start.
- Der Speicher ist fast gleich. Je Verbindung braucht Blood mehr, wegen zweier fester Puffer zu 64 KB.
- Übersetzen dauert bei 5.500 Zeilen nach einer kleinen Änderung gut eine Sekunde. Den Release-Daemon in Rust zu bauen dauert von vorn etwa fünf Minuten. Er hat aber mehr als zehnmal so viel Code.

### Gemessen in Stufe 5

Git selbst ist in beiden gleich schnell. Der Unterschied kommt daher, wie oft ein Daemon es aufruft. Zeiten aus `blood/tests/files.py`, in einem kleinen Repository:

| | Blood | Rust |
|---|---|---|
| Stand eines Repositorys | 28 ms | 99 ms |
| Änderungen eines Threads | 19 ms | 89 ms |
| Was noch nicht gepusht ist | 49 ms | 262 ms |
| Einen Teil committen | 149 ms | 576 ms |
| Zweig wechseln | 57–67 ms | 197 ms |
| Mit dem Server abgleichen | 250–284 ms | 661–676 ms |
| Was noch nicht committet ist | 66–79 ms | 79–81 ms |
| Schritte eines Zweigs | 30–40 ms | 27–37 ms |
| Eine Datei übernehmen | 2,2–2,6 ms | 1,0–1,1 ms |

Terminals, je zwei Läufe mit den Release-Builds:

| | Blood | Rust |
|---|---|---|
| Vom Tastendruck bis zum Zeichen, Median | 1,5 ms | 1,5 ms |
| 7,6 MB Text ausgeben | 4,1 s | 4,1 s |
| Rechenzeit des Daemons dafür | 0,5 s | 1,9–2,2 s |
| Last mit einem offenen Terminal, das ruht | 0 % | 0 % |

Die 4,1 s braucht die Konsole von Windows, nicht der Daemon. Bei Rust kommt an Speicher etwas dazu, sobald Terminals liefen (36 statt 8 MB). Blood bleibt bei 16 MB.

Am Ende von Stufe 5 sind es vom Start bis zur Begrüßung 15 ms (Rust 53 ms), 13,4 MB eigener Speicher in Ruhe (Rust 8,2 MB) und 8,2 MB Programmdatei (Rust 35 MB). **In Ruhe braucht Blood jetzt also mehr Speicher als Rust,** in Stufe 4 waren es noch 8,5 MB. Seitdem sind vier feste Arbeiter für Git dazugekommen, und jeder kostet rund 1,2 MB: Mit nur einem sind es 9,9 MB.

### Was in Stufe 5 fehlt

- **Kommt mit Stufe 7:** Pull Requests und alles andere von den Servern, Nachrichten für Commits durch ein Modell, die Terminals zum Anmelden, das Aufräumen alter Worktrees und die Belegung des Speichers.
- **Fehlt noch in den Teilen von Stufe 5:** mehrere Repositorys in einem Projekt, einen Thread in einen anderen Ordner verschieben oder an einen anderen Rechner geben, eine laufende Einrichtung überspringen, Aktionen aus Dateien des Projekts anbieten, und den Namen eines Hooks zeigen, der gerade läuft.
- Wird das Fenster in der Größe geändert, bricht ein Terminal lange Zeilen in etwa 6 % der zufälligen Prüfungen anders um als Rust. In den angesehenen Fällen zerriss Rust dabei Zeilen, und Blood behielt den Text. Ohne Größenänderung waren 3.000 von 3.000 gleich.

### Was in Stufe 4 fehlt

Ziele, Abläufe und Nebenfragen, Eingabedialoge von MCP-Servern (Blood bricht sie ab, Rust fragt), Anhänge und Zitate, Skills, Server und Plugins, die Werkzeuge von Crucible für Agenten, Abzweigen eines Threads, das Schreiben von Titeln durch ein Modell, An- und Abmelden, eigene Endpunkte, Claude Code als `.cmd`, Weitermachen nach einem Limit und Zusammenfassen im Leerlauf.

## Was wir über Blood wissen

Aus Doku und Repository von Version 0.0.19, auf die sich der Branch festlegt.

- Windows ist experimentell, und es gibt kein fertiges Paket. Der erste Compiler entsteht unter Linux, zum Beispiel in WSL. Mit Version 0.0.19 hat das ohne Änderung an Blood geklappt.
- Eine Pipe nur für den eigenen Nutzer bietet `std` nicht. Die Aufrufe von Windows gehen aber direkt aus Blood, ohne C. An der Pipe geprüft: Besitzer und Rechte sind dieselben wie bei Rust.
- Schalter für den Linker lässt Blood kaum zu. Der Daemon ist deshalb ein Konsolenprogramm. Beim Start durch das Fenster stört das nicht, von Hand gestartet öffnet er eine Konsole.
- Vorhanden sind JSON, Prozesse mit Pipes, Aufgaben mit Abbruch und Zeitlimit, HTTP, JSON-RPC, Pseudoterminals auch für Windows, ein eigener Nachbau von SQLite und ein Terminal-Zustand.
- Der Nachbau von SQLite (`bsqlite`) ist unter Windows von sich aus langsam, rund 0,9 ms je Speichern gegen 0,04 ms beim Original. Er sucht bei jedem Befehl vier Dateinamen zweimal nach. Liegt vor dem Öffnen eine leere `-shm`-Datei bereit, lässt er das, und es sind etwa 0,05 ms. Der Daemon legt sie deshalb selbst an. Das echte SQLite fand danach keinen Fehler in der Datei.
- Ein `UPDATE` über eine Id aus Text liest bei `bsqlite` die ganze Tabelle, auch wenn es einen Index gibt. Ein `INSERT … ON CONFLICT DO UPDATE` tut das nicht. Ohne Grenze behält `bsqlite` bis zu 8 MB Seiten, der Daemon wuchs dabei auf 28 MB. Mit einer Grenze von 2 MB bleibt er bei 11 MB.
- Ein Enum mit 34 großen Varianten ließ sich nicht übersetzen, der Compiler brach mit einem inneren Fehler ab. Auf zwei verteilt geht es.
- `bsqlite` kann die Datenbank des Daemons in Rust nicht öffnen, weil ihm `auto_vacuum` und die Suche mit Trigrammen fehlen. Der Daemon in Blood hat eine eigene, `blood.db`. Die Volltextsuche braucht später einen anderen Weg.
- Die Prüfung der Speichersicherheit hat bekannte Lücken. TLS und Kryptografie hat niemand unabhängig geprüft.
- Neue Versionen können bestehenden Code brechen. Der Branch legt sich deshalb auf eine Version fest.

## Regeln

1. **Eigene Daten.** Der Daemon in Blood öffnet nie die Daten eines Daemons in Rust. Er bekommt einen eigenen Ordner über `CRUCIBLE_DATA`.
2. **Geheimnisse und TLS bleiben draußen.** Verschlüsselte Verbindungen laufen über Programme wie `gh` und `curl`, nicht über das TLS von Blood.
3. **Gleiche Tests.** Was der Daemon über die Pipe sagt, prüfen dieselben Tests bei beiden Fassungen.
4. **Gemessen, nicht vermutet.** Jede Stufe vergleicht Tempo, Speicher und Größe mit Rust, auf demselben Rechner und mit Release-Builds.
5. **Kein Teil gilt als fertig,** der nur unter Linux läuft. Der Alltag ist Windows.

## Stufen

| Stufe | Inhalt | Fertig, wenn |
|---|---|---|
| **1 Werkzeug** ✅ | Compiler für Windows bauen, Version festlegen, ein kleines Programm bauen und testen | `blood test` läuft unter Windows |
| **2 Grenze** ✅ | Protokoll lesen und schreiben, Pipe nur für den eigenen Nutzer, Begrüßung, Beenden | Das Fenster verbindet sich und zeigt eine leere Liste |
| **3 Zustand** ✅ | Ereignisse, Projekte, Threads, Datenbank | Projekte und Threads überstehen einen Neustart |
| **4 Erster Agent** ✅ | Prozesse starten und lesen, Claude Code, Freigaben und Rückfragen | Ein Turn läuft vom Senden bis zum Ende |
| **5 Git und Dateien** ✅ | Status, Diffs, Worktrees, Checkpoints, Dateien, Terminal | Diffs und Terminal gehen im Fenster |
| **6 Übrige Anbieter** | Codex, dann ACP und die anderen | Ihre Tests laufen gegen die nachgestellten Programme |
| **7 Rest** | Pull Requests, Issues, Nutzung, Browser, Maschinen, Werkzeuge für Agenten | Die Tests über die Pipe sind alle grün |

**Halt nach Stufe 2 und nach Stufe 4:** Beide sind vorbei, es geht weiter.

## Was offen ist

- Wie die Threads durchsucht werden, wenn `bsqlite` keine Trigramme kennt.
- Wie lange der Compiler für ein Programm dieser Größe braucht. Bei 5.500 Zeilen ist es noch kein Thema.
- Ob das echte Claude Code sich so verhält wie das nachgestellte.
- Wie die Tests in Rust den Daemon in Blood starten. Dort läuft er meist im selben Prozess. Bis Stufe 5 vergleichen eigene Tests in Python beide Fassungen über die Pipe.

## Bauen unter Windows

Gebraucht werden Blood 0.0.19 für Windows, LLVM (Clang ab 16 und `lld-link`) und Visual Studio mit C++. So entsteht der Compiler:

1. In WSL das fertige Blood 0.0.19 für Linux holen, das Repository bei `v0.0.19` auschecken und dort `blood load .` und `blood build blood.drive.main --emit-ir --target x86_64-pc-windows-msvc -o ir-win` ausführen.
2. `ir-win` nach Windows kopieren und in einer Developer PowerShell `powershell -File ir-win\bootstrap.ps1` starten. Das übersetzt 279 Teile nacheinander, gleichzeitig dauert es eine halbe Minute.
3. Weiter wie in `docs/windows-bootstrap.md` von Blood: mit `blood0.exe` den Compiler bauen, damit die Standardbibliothek. Danach zeigt `BLOOD_STD_STORE` auf sie und `BLOOD_CC` auf `clang.exe`.

Dann im Ordner `blood/`, wieder in einer Developer PowerShell:

```powershell
blood test
blood build crucibled.main -o crucibled.exe
python tests\boundary.py crucibled.exe C:\leerer\ordner
python tests\state.py <crucibled.exe in Rust> crucibled.exe C:\noch\ein\leerer\ordner
rustc -O tests\stand_in.rs -o C:\nachgestellt\claude.exe
python tests\agent.py <crucibled.exe in Rust> crucibled.exe C:\nachgestellt C:\dritter\leerer\ordner
python tests\speed.py <crucibled.exe in Rust> crucibled.exe C:\nachgestellt C:\vierter\leerer\ordner
```

`turns.py`, `trees.py` und `terminals.py` nehmen dieselben Angaben wie `agent.py`. Bei `files.py` sind es die von `state.py`.

`bsqlite` holt `blood pkg fetch` aus dem Repository von Blood, festgelegt in `package.lock`. Ausprobiert ist das hier nur mit einer lokalen Kopie. Aus einer flachen Kopie des Repositorys (`git clone --depth`) geht das nicht, `blood pkg` bleibt dann hängen.

Zum Ausprobieren mit dem Fenster `crucibled.exe` neben ein `crucible-desktop.exe` legen und `CRUCIBLE_DATA` auf einen eigenen Ordner setzen. Ohne die Variable startet der Daemon in Blood nicht, und einen Ordner mit den Daten des Daemons in Rust lehnt er ab.
