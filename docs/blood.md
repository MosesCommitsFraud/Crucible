# Backend in Blood

Stand 23.12.2026. Auf `main` stehen beide Backends nebeneinander, siehe [0013](entscheidungen/0013-blood.md). Pakete benutzen das in Rust, die CI prüft beide.

**Ziel:** Das ganze Backend läuft in Blood, und wir sehen im Alltag, wie gut das geht. Ob es das in Rust ablöst, entscheiden wir danach.

## Was sich ändert

Das Fenster spricht nur über eine benannte Pipe (Windows) oder einen Socket (macOS, Linux) mit dem Daemon. Diese Grenze bleibt, wie sie ist. In Blood entsteht ein zweites Programm `crucibled`, das dasselbe sagt und versteht, und dazu `crucible` für die Kommandozeile und die Werkzeuge der Agenten. Das Fenster bleibt in Rust.

| Teil | Heute, Zeilen Rust mit Tests | In Blood |
|---|---|---|
| Daemon | 46.700 | neu |
| Protokoll und Zustand (`proto`, `core`) | 15.000 | neu. Die Fassung in Rust bleibt für das Fenster |
| Anbieter (`agent`, `claude`, `codex`, `opencode`, `muse`, `pi`, `acp`) | 25.800 | neu |
| Git und Server (`git`, `forge`) | 12.200 | neu. Ruft wie bisher `git`, `gh`, `glab` und `az` auf |
| Datenbank, Terminal, Übriges | 4.800 | neu |
| `crucible` (Kommandozeile und MCP-Brücke) | 420 | neu, ein eigenes Paket in `blood/cli` |

## Stand

Alle Stufen sind geschrieben, auch `crucible.exe`, rund 67.000 Zeilen mit 560 eigenen Tests. Das unveränderte Fenster arbeitet mit dem Daemon in Blood, und der kann, was der in Rust kann: alle sechs Anbieter und eigene ACP-Agenten, Konten, Git, Terminals, Pull Requests und Issues bei GitHub, GitLab und Azure DevOps, Nutzung und Suche, das Übernehmen alter Gespräche, Browser, Maschinen und die Werkzeuge, die Agenten von Crucible bekommen.

**Mit echten Agenten ist es kaum erprobt:** zwei kurze Antworten von Claude Code, ohne Werkzeuge und Freigaben. Alles andere lief nur mit nachgestellten, die dieselben Zeilen schreiben. Das gilt auch für Server, Maschinen und Passwortspeicher. Echt waren Git, Shells, das Fenster und ein Edge: Den haben beide Daemons auf einer lokalen Seite bedient, mit denselben Ergebnissen. Ausprobiert ist alles nur unter Windows.

Beide Daemons bekommen dieselben Aufgaben, in echten Repositorys und mit echten Shells, und ihre Antworten müssen gleich sein. Die Skripte liegen in `blood/tests/`:

| Skript | Was es vergleicht | Antworten |
|---|---|---|
| `state.py` | Befehle ohne Agenten, auch nach einem Abschuss mitten in der Arbeit | 24 |
| `agent.py`, `follows.py` | Claude Code: Freigaben, Rückfragen, Pläne, Warteschlange, Ziele, Abläufe | 676 und 354 |
| `choices.py`, `words.py`, `guides.py`, `local.py` | Auswahl für neue Threads, geschriebene Titel und Texte, Anleitungen zu Pull Requests, Modelle auf dem Rechner | 171, 104, 18 und 84 |
| `codex.py`, `opencode.py`, `muse.py`, `pi.py` | Die anderen Anbieter | 1.103, 847, 619 und 693 |
| `acp.py` | Grok, Kiro, Factory, Antigravity und ein eigener Agent | 478 bis 593 je Agent |
| `accounts.py`, `quotas.py`, `installs.py`, `running.py` | Konten, Grenzen, neue Fassungen, laufende Server | 63, 64, 114 und 14 |
| `files.py`, `trees.py`, `turns.py`, `branches.py`, `moving.py` | Diffs, Commits, Worktrees, Checkpoints, Umzüge | 313, 169, 40, 327 und 147 |
| `terminals.py`, `declared.py` | Terminals, Anmelden bei einem Agenten im Terminal, Aktionen | 171 und 38 |
| `commands.py` | `crucible.exe`: Befehle, Ausgaben, Fehler und die MCP-Brücke | 58 |
| `forge.py`, `gitlab.py`, `azure.py`, `forging.py`, `watch.py` | Server, was Agenten dort tun, und was ohne Zutun gefragt wird | 415, 399, 459, 178 und 76 |
| `usage.py`, `documents.py`, `bygone.py`, `storage.py`, `attach.py` | Nutzung, Suche und Export, alte Gespräche, Speicher, Anhänge | 94, 174, 430, 109 und 35 |
| `tools.py`, `mcp.py`, `together.py` | Werkzeuge für Agenten, MCP-Server, Aufgaben und Teams | 66, 192 und 199 |
| `browser.py`, `machines.py`, `machine_tools.py` | Browser, Maschinen, und beides in der Hand von Agenten | 346, 188 und 397 |
| `broken.py` | Eine beschädigte Datenbank und ihre Sicherungen | 35 |

Was anders ist als in Rust, und so bleiben kann:

- Wartet ein Agent auf einen anderen, hört er sofort davon und nicht bis zu einer halben Sekunde später.
- Bei manchen Fehlern lautet der Text anders. Der Grund, nach dem das Fenster sich richtet, ist derselbe.
- Wird das Fenster in der Größe geändert, bricht ein Terminal lange Zeilen in etwa 6 % der zufälligen Prüfungen anders um. In den angesehenen Fällen zerriss Rust dabei Zeilen, und Blood behielt den Text.
- Die Agenten sieht der Daemon erst nach, wenn das Fenster seine Übersicht hat, spätestens nach einer Sekunde.
- Höchstens acht Anleitungen entstehen gleichzeitig, und höchstens zwölf Aufträge an Maschinen laufen nebeneinander. In Rust gibt es keine Grenze.
- Ein Bild vom Schirm einer Maschine wartet, bis der Schirm ganz da ist.
- Codex sieht die Variablen einer umgebenden Sitzung von Claude Code nicht.

### Gemessen

Beide Daemons auf demselben Rechner (Windows 11, Release-Builds), nach der Arbeit am Tempo. Mit dem nachgestellten Agenten (`blood/tests/speed.py`, Median aus drei Runden):

| | Blood | Rust |
|---|---|---|
| Erster Durchlauf eines Threads, mit Start des Agenten | 64 ms | 69 ms |
| Ein weiterer kurzer Durchlauf | 0,9–1,0 ms | 1,0 ms |
| Rechenzeit des Daemons dafür | 0,8–1,0 ms | 1,1–1,5 ms |
| Rechenzeit für eine Antwort aus 20.000 Stücken | 0,05 s | 0,12–0,17 s |
| Last, während 8 Agenten gleichzeitig schreiben | 2–4 % eines Kerns | 5–6 % eines Kerns |
| Last, während 8 Agenten ruhen | unter 1 % | 0 % |
| Mit 8 Agenten wirklich benutzter Speicher | 5 MB | 9 MB |
| Mit 8 Agenten vorgemerkter Speicher | 17–22 MB | 10–13 MB |

Ohne Agenten (`blood/tests/boundary.py` dreimal, `state.py`, und einmal mit gefüllter Datenbank):

| | Blood | Rust |
|---|---|---|
| Vom Start bis zur Begrüßung, leer | 37 ms | 53 ms |
| Dasselbe mit 20 Projekten und 500 Threads | 43 ms | 51 ms |
| Diese 500 Threads an das Fenster geben | 1,5 ms | 2,5 ms |
| Ein Befehl, gespeichert und beantwortet | 155 µs | 172 µs |
| Eine Frage und ihre Antwort, Median | 16 µs | 22 µs |
| 200 Fragen auf einmal | 273.000 Antworten/s | 193.000 Antworten/s |
| In Ruhe wirklich benutzter Speicher | 3,5 MB | 7,2 MB |
| In Ruhe vorgemerkter Speicher | 14–15 MB | 8 MB |
| Vorgemerkt mit 150 Verbindungen | 34 MB | 16 MB |
| Programmdatei des Daemons | 16 MB | 35 MB |
| Programmdatei von `crucible.exe` | 0,7 MB | 5,1 MB |
| `crucible status`, vom Start bis zum Ende | 5,3 ms | 6,7 ms |

**Was die Zahlen sagen und was nicht:**

- Blood ist bei kurzen Durchläufen so schnell wie Rust oder etwas schneller und braucht weniger Rechenzeit.
- Für den Nutzer ist der Unterschied kaum zu merken. Ein Durchlauf dauert so lange, wie das Modell braucht. Merken lässt er sich bei großen Verläufen, siehe unten.
- Jeder Arbeiter in Blood merkt gut 1 MB vor und benutzt davon wenig. Deshalb entstehen weitere erst, wenn alle anderen zu tun haben, und die für Maschinen, Browser und llama-server erst mit ihrer ersten Aufgabe. Die Größe legt der Compiler fest.
- Vom Start gehen 24 ms in die Suche nach den Programmen der Agenten.
- Nach einer kleinen Änderung prüft der Compiler das ganze Backend in gut einer Sekunde und baut den Release-Daemon in gut drei. In Rust dauert der Release-Daemon von vorn mehrere Minuten.

### Womit der Daemon schneller wurde

- Was ein Agent auf einmal sagt, wird in einem Zug gespeichert. Erst danach erfährt es jemand.
- Das Protokoll der Datenbank kommt in die Datei, wenn zwei Sekunden lang nichts geschrieben wurde, sonst erst nach 4.000 Seiten.
- Ob über einem Projekt ein Repository liegt, merkt sich der Daemon zehn Sekunden. Im Projekt selbst sieht er jedes Mal nach.
- Zu je 256 Nachrichten merkt sich die Datenbank, welche Folgen aus drei Bytes darin vorkommen (`said_marks`, Schema 5). Teile, in denen ein Wort nicht stehen kann, liest die Suche nicht. Beim ersten Mal nach dem Umstieg legt sie die Merker an.
- `elsewhere-places.json` hält fest, wie weit die Aufzeichnungen der Agenten gelesen sind. Nach einem Neustart geht das Zählen dort weiter. Viel auf einmal lesen vier Arbeiter gleichzeitig.

### Stärker optimierte Builds

Ein kurzer Durchlauf, 3.000 je Fassung im Wechsel. Die Zeile mit `--opt 3` stammt aus einem früheren Lauf mit 2.400, in dem der normale Build 1,04 ms brauchte. Rust ist normal gebaut, ohne Profil.

| Build | Median | Rechenzeit | Datei | Bauzeit |
|---|---|---|---|---|
| `--release` | 0,89 ms | 0,89 ms | 16,6 MB | 3 s |
| `--release` mit Profil | 0,76 ms | 0,75 ms | 16,2 MB | 20 s |
| `--release --opt 3 --lto full` | 0,96 ms | 0,93 ms | 17,8 MB | 92 s |
| Rust | 0,95 ms | 1,11 ms | 35 MB | mehrere Minuten |

Fertige Fassungen bekommen deshalb ein Profil, siehe „Bauen unter Windows“. Beides zusammen brachte nicht mehr als das Profil allein.

### Große Datenbank

60.000 Nachrichten, Release-Builds, der Start als Median aus sechs, alles andere ein Lauf:

| | Blood | Rust |
|---|---|---|
| Vom Start bis zur Begrüßung | 270 ms | 500–650 ms |
| Ein häufiges Wort suchen | 3–4 ms | 8–9 ms |
| Nur zwei Buchstaben suchen | 44–57 ms | 171 ms |
| Ein Wort suchen, das es nicht gibt | 1 ms | 1–2 ms |
| Dasselbe, solange die Merker noch entstehen (die ersten drei Suchen) | 69, 26 und 20 ms | – |
| Erste Zählung der Nutzung nach einem Neustart | 61 ms | 153 ms |
| Nutzung zum ersten Mal zählen | 152 ms | 498 ms |
| Nutzung noch einmal zählen | 24 ms | 59 ms |
| Vorgemerkter Speicher | 49 MB | 54 MB |

Beim Start prüfen beide die ganze Datei auf Schäden.

### Browser und Programme, die lauschen

| | Blood | Rust |
|---|---|---|
| 1.500 Bilder zu 150 KB vom nachgestellten Browser zum Fenster | 0,70 s | 0,80 s |
| Rechenzeit des Daemons dafür | 0,28 s | 0,39 s |
| Einen echten Edge öffnen, einmal gemessen | 0,41 s | 0,73 s |
| Alle Programme finden, die lauschen | 1–3 ms | 15–23 ms |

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

## Was wir über Blood wissen

Aus Doku und Repository von Blood und aus der Arbeit damit, das meiste mit Version 0.0.20.

- Windows ist experimentell. Seit 0.0.21 gibt es ein fertiges Paket dafür, vorher entstand der erste Compiler unter Linux. Der Wechsel von 0.0.19 auf 0.0.20 brauchte keine Änderung am Backend.
- Eine Pipe nur für den eigenen Nutzer bietet `std` nicht. Die Aufrufe von Windows gehen aber direkt aus Blood, ohne C. An der Pipe geprüft: Besitzer und Rechte sind dieselben wie bei Rust.
- Schalter für den Linker lässt Blood kaum zu. Der Daemon ist deshalb ein Konsolenprogramm. Beim Start durch das Fenster stört das nicht, von Hand gestartet öffnet er eine Konsole.
- Vorhanden sind JSON, Prozesse mit Pipes, Aufgaben mit Abbruch und Zeitlimit, HTTP, JSON-RPC, Pseudoterminals auch für Windows, ein eigener Nachbau von SQLite und ein Terminal-Zustand.
- Der Nachbau von SQLite (`bsqlite`) ist unter Windows von sich aus langsam, rund 0,9 ms je Speichern gegen 0,04 ms beim Original. Er sucht bei jedem Befehl vier Dateinamen zweimal nach. Liegt vor dem Öffnen eine leere `-shm`-Datei bereit, lässt er das, und es sind etwa 0,05 ms. Der Daemon legt sie deshalb selbst an. Das echte SQLite fand danach keinen Fehler in der Datei.
- Ein `UPDATE` über eine Id aus Text liest bei `bsqlite` die ganze Tabelle, auch wenn es einen Index gibt. Ein `INSERT … ON CONFLICT DO UPDATE` tut das nicht. Ohne Grenze behält `bsqlite` bis zu 8 MB Seiten, der Daemon wuchs dabei auf 28 MB. Mit einer Grenze von 2 MB bleibt er bei 11 MB.
- `max(x)` und `WHERE x = (SELECT …)` lesen bei `bsqlite` ebenfalls die ganze Tabelle. `ORDER BY x DESC LIMIT 1` tut das nicht.
- Ein Enum mit 34 großen Varianten ließ sich nicht übersetzen, der Compiler brach mit einem inneren Fehler ab. Auf zwei verteilt geht es.
- `bsqlite` kann die Datenbank des Daemons in Rust nicht öffnen, weil ihm `auto_vacuum` und die Suche mit Trigrammen fehlen. Der Daemon in Blood hat eine eigene, `blood.db`. Die Volltextsuche hat deshalb einen eigenen Index.
- Die Prüfung der Speichersicherheit hat bekannte Lücken. TLS und Kryptografie hat niemand unabhängig geprüft.
- Lücken in `std` unter Windows, um die wir herumgebaut haben: Verweise auf Ordner verfolgt es nicht überall, ein einzelner `\` gilt als voller Pfad, und die Angaben zu einer Datei zu holen dauert rund 40 µs. Dort ruft der Daemon Windows direkt auf.
- Ein Paket hat genau ein Programm. `crucible` ist deshalb ein zweites Paket, das den Code des Daemons mitbenutzt. `blood/workspace.blood` hält beide zusammen.
- `blood lint` prüft mehr als der Compiler. Drei Warnungen bleiben: Dort kommt als Fehler nur ein Enum in Frage, und einzeln aufzählen hilft nicht. In `blood/blood-lint.json` ausgeschaltet ist `empty_catch_swallow`. Es meldet jede Stelle, an der ein Fehler mit Absicht folgenlos bleibt, etwa beim Löschen einer Zwischendatei. Diese rund 100 Stellen sind durchgesehen und nennen, welchen Fehler sie erwarten. Von den Ratschlägen sind etwa 350 offen, die meisten über gleiche Namen für eine Angabe und eine Variable.
- `blood lint --dead --entry crucibled.main` zeigt, was kein Programm erreicht. So fiel auf, dass das Anmelden im Terminal fehlte.
- Neue Versionen können bestehenden Code brechen. Crucible legt sich deshalb auf eine Version fest, siehe „Neue Versionen von Blood“.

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
| **6 Übrige Anbieter** ✅ | Codex, dann ACP und die anderen | Ihre Tests laufen gegen die nachgestellten Programme |
| **7 Rest** ✅ | Pull Requests, Issues, Nutzung, Browser, Maschinen, Werkzeuge für Agenten | Die Tests über die Pipe sind alle grün |

## Was offen ist

- Ob echte Agenten, Server, Maschinen und Passwortspeicher sich so verhalten wie die nachgestellten.
- macOS und Linux. Der Daemon ruft an vielen Stellen Windows direkt auf.
- Ob es das Backend in Rust ablöst.

## Bauen unter Windows

Gebraucht werden Python ab 3.11, LLVM (Clang ab 16 und `lld-link`) und Visual Studio mit C++. Das holt die festgelegte Version von Blood in einen leeren Ordner und vergleicht ihre Prüfsumme:

```powershell
python tools\blood.py fetch C:\blood
$env:PATH = "C:\blood\bin;$env:PATH"
```

`BLOOD_STD_STORE` darf dabei nicht gesetzt sein, sonst nimmt der Compiler eine fremde Standardbibliothek. Findet er Clang nicht von selbst, zeigt `BLOOD_CC` auf `clang.exe`.

Dann im Ordner `blood/`, wieder in einer Developer PowerShell:

```powershell
blood test
blood build crucibled.main --release -o crucibled.exe
blood build crucible.main --release -o crucible.exe
python tests\boundary.py crucibled.exe C:\leerer\ordner
python tests\state.py <crucibled.exe in Rust> crucibled.exe C:\noch\ein\leerer\ordner
rustc -O tests\stand_in.rs -o C:\nachgestellt\claude.exe
python tests\agent.py <crucibled.exe in Rust> crucibled.exe C:\nachgestellt C:\dritter\leerer\ordner
python tests\speed.py <crucibled.exe in Rust> crucibled.exe C:\nachgestellt C:\vierter\leerer\ordner
```

Die übrigen Skripte sagen oben in der Datei, was sie brauchen. Alle zusammen startet `all.py`. Es bekommt je einen Ordner mit `crucibled.exe` und `crucible.exe` in Rust und in Blood:

```powershell
python tests\all.py ..\target\debug C:\in-blood C:\leerer\ordner
```

Für eine fertige Fassung zählt ein Build zuerst mit, was oft vorkommt. Der Ordner muss angegeben sein, sonst schreibt der Daemon nichts:

```powershell
blood build crucibled.main --release --pgo generate=C:\profil -o zaehlt.exe
python tests\speed.py <crucibled.exe in Rust> zaehlt.exe C:\nachgestellt C:\fuenfter\leerer\ordner
llvm-profdata merge -o C:\profil\daemon.profdata C:\profil
blood build crucibled.main --release --pgo use=C:\profil\daemon.profdata -o crucibled.exe
```

`bsqlite` holt `blood pkg fetch` aus dem Repository von Blood, festgelegt in `blood/package.lock`.

Zum Ausprobieren mit dem Fenster `crucibled.exe` neben ein `crucible-desktop.exe` legen und `CRUCIBLE_DATA` auf einen eigenen Ordner setzen. Ohne die Variable startet der Daemon in Blood nicht, und einen Ordner mit den Daten des Daemons in Rust lehnt er ab.

## Neue Versionen von Blood

Welche Version gilt, steht samt Prüfsumme in `tools/versions.toml`. `bsqlite` muss zur selben Version gehören.

1. Der Workflow **Update Blood** sieht jeden Morgen nach. Gibt es eine neue Version mit einem Paket für Windows, setzt er sie ein, zieht `bsqlite` nach und öffnet den Pull Request „Move to Blood …“. Darin steht, was Blood selbst als Bruch nennt. Von Hand startet ihn `gh workflow run blood-update.yml`.
2. Der Workflow **Blood** prüft, testet und baut das Backend damit und vergleicht es mit dem in Rust.
3. Ist alles grün, kann der Pull Request auf `main`. Ist etwas rot, kommt die Anpassung als weiterer Commit auf den Zweig `update/blood`.

Es ist immer nur ein Pull Request offen. Kommt inzwischen eine noch neuere Version, ersetzt sie die vorgeschlagene, außer auf dem Zweig liegen schon eigene Anpassungen. Dann ist sie nach dem Zusammenführen dran.

Damit der Workflow Pull Requests öffnen darf, muss im Repository unter Settings → Actions → General „Allow GitHub Actions to create and approve pull requests“ an sein.
