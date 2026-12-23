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

Stufe 1 bis 3 sind fertig. Das unveränderte Fenster startet den Daemon in Blood, zeigt Projekte und Threads aus dessen Datenbank und ändert sie. Neustart und Absturz übersteht alles, was bestätigt war. Agenten, Git und Terminal kann er noch nicht. Was er nicht kennt, lehnt er ab und schreibt es in `crucibled.log`; das Fenster meldet es dann oben als Fehler.

Dieselben 66 Befehle an beide Daemons ergeben dieselben Antworten, Ablehnungen und Ereignisse, auch nach einem Abschuss (`blood/tests/state.py`). Der Test schießt sie außerdem mitten in der Arbeit ab und lässt Zuhörer einschlafen oder verschwinden.

Beide Daemons auf demselben Rechner (Windows 11, Release-Builds), je drei Läufe von `blood/tests/boundary.py` und einer mit gefüllter Datenbank:

| | Blood | Rust |
|---|---|---|
| Vom Start bis zur Begrüßung, leer | 7–8 ms | 53–56 ms |
| Dasselbe mit 20 Projekten und 500 Threads | 13 ms | 50 ms |
| Diese 500 Threads an das Fenster geben | 1,4 ms | 2,0 ms |
| Ein Befehl, gespeichert und beantwortet | 160–170 µs | 170–175 µs |
| Eine Frage und ihre Antwort, Median | 17 µs | 22–23 µs |
| 200 Fragen auf einmal | 253.000–256.000 Antworten/s | 185.000–203.000 Antworten/s |
| Eigener Speicher in Ruhe | 8,3 MB | 7,8–8,1 MB |
| Dasselbe mit 500 Threads | 12,3 MB | 11,1 MB |
| Eigener Speicher mit 150 Verbindungen | 28 MB | 16 MB |
| Programmdatei | 6,1 MB | 35 MB |

**Das ist noch kein Urteil über die Sprache.** Der Daemon in Rust sucht beim Start die Agenten und kann viel mehr. Vergleichbar sind die Antwortzeiten und das Speichern, und auch dort arbeitet Rust mit mehreren Threads und Blood mit einer einzigen Schleife. Beim Speichern liegen beide gleichauf. Aussagekräftig wird es nach Stufe 4. Den Speicher je Verbindung braucht Blood für zwei feste Puffer zu 64 KB.

Bauen dauert mit der Datenbank unter zehn Sekunden, vorher waren es knapp zwei. Wie das bei 100.000 Zeilen aussieht, ist offen. Der Compiler selbst brauchte zum Bauen etwa drei Minuten und dabei über 4 GB Speicher.

## Was wir über Blood wissen

Aus Doku und Repository von Version 0.0.19, auf die sich der Branch festlegt.

- Windows ist experimentell, und es gibt kein fertiges Paket. Der erste Compiler entsteht unter Linux, zum Beispiel in WSL. Mit Version 0.0.19 hat das ohne Änderung an Blood geklappt.
- Eine Pipe nur für den eigenen Nutzer bietet `std` nicht. Die Aufrufe von Windows gehen aber direkt aus Blood, ohne C. An der Pipe geprüft: Besitzer und Rechte sind dieselben wie bei Rust.
- Schalter für den Linker lässt Blood kaum zu. Der Daemon ist deshalb ein Konsolenprogramm. Beim Start durch das Fenster stört das nicht, von Hand gestartet öffnet er eine Konsole.
- Vorhanden sind JSON, Prozesse mit Pipes, Aufgaben mit Abbruch und Zeitlimit, HTTP, JSON-RPC, Pseudoterminals auch für Windows, ein eigener Nachbau von SQLite und ein Terminal-Zustand.
- Der Nachbau von SQLite (`bsqlite`) ist unter Windows von sich aus langsam, rund 0,9 ms je Speichern gegen 0,04 ms beim Original. Er sucht bei jedem Befehl vier Dateinamen zweimal nach. Liegt vor dem Öffnen eine leere `-shm`-Datei bereit, lässt er das, und es sind etwa 0,05 ms. Der Daemon legt sie deshalb selbst an. Das echte SQLite fand danach keinen Fehler in der Datei.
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
| **4 Erster Agent** | Prozesse starten und lesen, Claude Code, Freigaben und Rückfragen | Ein Turn läuft vom Senden bis zum Ende |
| **5 Git und Dateien** | Status, Diffs, Worktrees, Checkpoints, Dateien, Terminal | Diffs und Terminal gehen im Fenster |
| **6 Übrige Anbieter** | Codex, dann ACP und die anderen | Ihre Tests laufen gegen die nachgestellten Programme |
| **7 Rest** | Pull Requests, Issues, Nutzung, Browser, Maschinen, Werkzeuge für Agenten | Die Tests über die Pipe sind alle grün |

**Halt nach Stufe 2 und nach Stufe 4:** Dann stehen Messwerte fest, und wir entscheiden, ob es sich lohnt, weiterzumachen.

## Was offen ist

- Wie die Threads durchsucht werden, wenn `bsqlite` keine Trigramme kennt.
- Wie lange der Compiler für ein Programm dieser Größe braucht.
- Wie die Tests in Rust den Daemon in Blood starten. Dort läuft er meist im selben Prozess. Bis Stufe 3 vergleichen eigene Tests in Python beide Fassungen über die Pipe.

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
```

`bsqlite` holt `blood pkg fetch` aus dem Repository von Blood, festgelegt in `package.lock`. Ausprobiert ist das hier nur mit einer lokalen Kopie. Aus einer flachen Kopie des Repositorys (`git clone --depth`) geht das nicht, `blood pkg` bleibt dann hängen.

Zum Ausprobieren mit dem Fenster `crucibled.exe` neben ein `crucible-desktop.exe` legen und `CRUCIBLE_DATA` auf einen eigenen Ordner setzen. Ohne die Variable startet der Daemon in Blood nicht, und einen Ordner mit den Daten des Daemons in Rust lehnt er ab.
