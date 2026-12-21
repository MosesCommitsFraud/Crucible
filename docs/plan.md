# Crucible: Plan

> **Zuerst kommt die [Portierung von T3 Code und DevBench](portierung.md).** Bei Aussehen, Umfang und Reihenfolge gilt sie vor diesem Plan, vor allem vor den Abschnitten 1, 8 und 11.

Stand 21.12.2026. Der Blood-Compiler ist noch nicht veröffentlicht (zuletzt geprüft am 21.12.2026).
Direkt zu den [Meilensteinen](#meilensteine), den [Updates installierter Komponenten](#711-updates) und der [Pflege von Abhängigkeiten](#abhängigkeiten).
Was sich durch Blood noch ändern kann, steht gesammelt in [Abschnitt 5](#5-blood). Der Rest des Plans funktioniert auch ohne Blood.

**Inhalt**

1. [Ziel und Umfang](#1-ziel-und-umfang)
2. [Grundsätze](#2-grundsätze)
3. [Architektur](#3-architektur)
4. [Daten und Protokoll](#4-daten-und-protokoll)
5. [Blood](#5-blood)
6. [Agenten](#6-agenten)
7. [Funktionsbereiche](#7-funktionsbereiche)
8. [Oberfläche](#8-oberfläche)
9. [Ausbaubarkeit](#9-ausbaubarkeit)
10. [Sicherheit](#10-sicherheit)
11. [Phasen](#11-phasen)
12. [Qualität](#12-qualität)
13. [Risiken](#13-risiken)
14. [Offene Entscheidungen](#14-offene-entscheidungen)

Welcher vorhandene Code übernommen wird, steht getrennt in [uebernahme.md](uebernahme.md).

---

## 1. Ziel und Umfang

Crucible ist eine native Desktop-App, in der mehrere Coding-Agenten gleichzeitig arbeiten. Der ganze Weg einer Änderung liegt in einem Fenster: Issue, Agent, Diff, Pull Request, Checks, Merge. Dazu kommen die Rechner, auf denen gearbeitet wird.

**Oberfläche:** Rune. **Kern:** Rust. **Einzelne Rechenarbeiten:** Blood, sobald es sich bewährt hat.

### Muss in 1.0

| Bereich | Umfang | Phase |
|---|---|---|
| Agenten | Claude Code, Codex und OpenCode über ihre CLIs, viele gleichzeitig | 2, 3 |
| Ordnung | Threads nach Projekt gruppiert, anheften, zurückstellen, erledigen, archivieren, suchen | 3 |
| Worktrees | pro Thread wählbar, Git-Checkpoints pro Turn, sicheres Zurücksetzen nach 7.2 | 2, 4 |
| Speicherplatz | Einstellungsseite mit Größe aller Projekte, Worktrees, Build-Ordner und App-Daten, dort löschen, Automatik nach dem Erledigen | 2, 3 |
| Terminal | echtes Terminal in der App, läuft ohne Fenster weiter | 4 |
| Diffs | pro Turn, nicht committet, ganzer Branch, einzelne Commits; Zeilen kommentieren und an den Agenten geben | 4 |
| Prüfung | andere Modelle lesen die Änderungen, Funde auswählen und beheben | 5 |
| Subagenten | native der CLIs und von Crucible gestartete, auch mit anderem Anbieter | 5 |
| Team | Orchestrator, Advisor und günstige Arbeiter mit einem Schalter | 5 |
| Agent zu Agent | Nachrichten, Rückfragen, Aufgaben übergeben | 5 |
| MCP | eigene Werkzeuge für alle Agenten, fremde MCP-Server zentral verwalten | 5 |
| Issues | lesen, anlegen, bearbeiten, kommentieren, Thread daraus starten | 6 |
| Pull Requests | Details, Review, Checks mit Logs, bearbeiten, mergen | 6 |
| Nutzung | Tokens, Kosten, Limits je Anbieter und Konto | 7 |
| Updates | lokale App und Daemon, Anbieter-CLIs, entfernte Daemons und Browser | 1C, 7, 8, 11 |
| Linux-Server | als Umgebung nutzen, aufwecken, herunterfahren, Status, bedienen | 8 |
| VMs | starten, stoppen, Bildschirm, Befehle; auch für Agenten | 9 |
| Lokale Modelle | auf dem Server starten, stoppen, laden und Agenten anbieten | 10 |
| Browser | eingebaut, von dir und von Agenten bedienbar | 11 |
| Themes | fünf mitgelieferte und ein Editor für eigene | 12 |

### Später

Weitere Anbieter (über ACP), weitere Git-Hoster, Workflows, Sprachdiktat, Plugins, Zugriff vom Handy, macOS, Aufträge nach Zeitplan, das aktive Fenster per Tastenkürzel an einen Thread hängen.

### Nicht geplant

- Linear und Jira
- Telemetrie
- Cloud-Dienst oder Konto bei Crucible
- Mehrbenutzerbetrieb

---

## 2. Grundsätze

1. **Du bist der einzige Autor deiner Beiträge.** Crucible erzeugt keine Agenten-Autoren oder Co-Autoren in Commits, PRs, Issues oder Release Notes. Eigene Commits vor dem Push prüfen, auch in fremden Repos. Die CI prüft neu eingebrachte eigene Beiträge. Bestehende fremde Beiträge und Lizenzhinweise bleiben unverändert.
2. **Nichts Persönliches im Repo.** Keine Adressen, Hostnamen, Pfade oder Geheimnisse. Alles Rechnerspezifische kommt aus den Einstellungen.
3. **Arbeit läuft im Daemon.** Schließen, Absturz oder reines UI-Update unterbrechen keinen Agenten. Für einen Austausch des Daemons gilt 7.11.
4. **Lokal und entfernt sind derselbe Fall.** Jede Funktion geht durch das Protokoll. Die Oberfläche liest nie direkt Dateien des Projekts.
5. **Fähigkeiten statt Namen.** Die Oberfläche fragt „kann dieser Anbieter steuern?“ und nie „ist das Claude?“.
6. **Was du kannst, können Agenten auch.** Jede Aktion ist zuerst eine Funktion im Daemon. Knopf, Tastenkürzel, CLI und MCP-Werkzeug rufen dieselbe Funktion auf, mit eigenen Rechten.
7. **Zustände sind ausdrücklich.** Prozess, Turn, Update und Maschine sind Zustandsautomaten mit benannten Übergängen und keine Sammlung von Booleans.
8. **Einfach bleiben.** Neue Mechanik erst, wenn es dafür zwei echte Verwender gibt.

---

## 3. Architektur

```text
                     Dein PC
┌──────────────────────────────────────────────┐
│  crucible-desktop (Rune)   crucible (CLI)    │
│        │                        │            │
│        └──────── Protokoll ─────┘            │
│                    │ Named Pipe              │
│  ┌─────────────────▼──────────────────────┐  │        SSH        ┌──────────────────────┐
│  │ crucibled (Daemon)                     │◄─┼──────────────────►│ crucibled            │
│  │  Threads · Turns · Nachrichten         │  │   gleiches        │ auf dem Linux-Server │
│  │  Git · Terminals · MCP · Nutzung       │  │   Protokoll       │                      │
│  └──┬─────────┬──────────┬───────────┬────┘  │                   │  VMs (libvirt)       │
│     │         │          │           │       │                   │  Modelle             │
│  claude     codex     opencode   Blood-      │                   │  Agenten             │
│   CLI        CLI        CLI      Worker      │                   └──────────────────────┘
└──────────────────────────────────────────────┘
```

### Prozesse

| Prozess | Aufgabe | Wenn er abstürzt |
|---|---|---|
| `crucible-desktop` (App) | Darstellung und Eingabe | neu verbinden, lokale Entwürfe wiederherstellen |
| `crucibled` | besitzt Zustand, Agenten, Terminals, Git, Maschinen | Wiederanlauf nach Abschnitt 4, unterbrochene Arbeit sichtbar machen |
| Anbieter-CLI | führt eine oder mehrere Sitzungen | alle betroffenen Sitzungen einzeln abgleichen, andere Prozesse arbeiten weiter |
| Worker (Rust oder Blood) | abgegrenzte Rechenarbeit | sichere Aufträge wiederholen, sonst Fehler melden |
| Browser-Engine | Chromium | Tab wird neu geladen |
| `crucible-mcp` | kleine stdio-Brücke vom Agenten zum Daemon | Agent verliert Crucible-Werkzeuge, der Turn läuft weiter |

Windows-Jobobjekte und Linux-Prozessgruppen gehören jeweils einem Prozess samt Kindern. Nur den eigenen, eindeutig zugeordneten Baum beenden. Ein Thread-Stopp folgt zuerst dem Anbieterprotokoll (6.3). Prozesse werden nie über ihren Namen gesucht und beendet.

### Terminals bei Daemon-Updates

Ein Austausch des Daemons trennt in 1.0 die von ihm gehaltenen Terminals und CLI-Prozesse.

- **1.0** wartet auf Leerlauf. Vor dem Schließen offener Terminals oder einem Abbruch entscheidet der Benutzer. Bei fehlender Antwort bleibt das Update ausstehend. Gespeicherte Gespräche können danach über die Sitzungs-ID fortgesetzt werden.
- **Später, falls es stört:** ein winziger `crucible-pty`-Halter, der selten aktualisiert wird und die Terminals besitzt.

### Workspace

```text
crucible/
├── apps/
├── Cargo.toml, Cargo.lock, rust-toolchain.toml
├── tools/                  Versionen und Prüfsummen externer Werkzeuge
├── apps/
│   ├── desktop/             crucible-desktop (Rune)
│   ├── cli/                 crucible (Kommandozeile)
│   ├── mcp-bridge/          crucible-mcp
│   └── setup/               Installer und kleines Startprogramm für Updates
├── crates/
│   ├── proto/               Protokolltypen, Version, Frames
│   ├── client/              Verbindung, Wiederverbinden, lokaler Zustand
│   ├── core/                Threads, Turns, Nachrichten als reine Zustandsautomaten
│   ├── store/               SQLite, Migrationen, Ereignisprotokoll
│   ├── agent/               Schnittstelle für Anbieter und Ereignismodell
│   ├── agent-claude/
│   ├── agent-codex/
│   ├── agent-acp/           OpenCode und spätere ACP-Agenten
│   ├── git/                 Worktrees, Checkpoints, Diffs, Commits
│   ├── disk/                Größen messen, Build-Ordner löschen
│   ├── pty/                 Prozesse und Terminals
│   ├── term/                Bildschirm eines Terminals aus der Ausgabe
│   ├── forge/               Schnittstelle plus GitHub
│   ├── machines/            SSH, Wake-on-LAN, Status, libvirt
│   ├── models/              llama-server, Ollama, GPU-Belegung
│   ├── screen/              VNC
│   ├── browser/             Chromium über CDP
│   ├── usage/               Verlauf lesen, Preise, Limits
│   ├── updates/             App, Daemon, Anbieter
│   ├── secrets/             Schlüsselspeicher des Systems
│   └── worker/              Aufruf externer Worker (Grenze zu Blood)
├── ui/
│   ├── theme/               Farben, Schrift, Abstände, Icons
│   ├── kit/                 eigene Bausteine auf rune-kit
│   └── features/            je Bereich ein Crate (chat, diff, terminal, pulls, …)
├── blood/                   Blood-Programme
├── docs/
└── design/
```

Regeln:

- `core` macht keine Ein- oder Ausgabe. Eingabe rein, Liste von Wirkungen raus. Das macht den kritischen Teil ohne echte CLI testbar.
- `ui/features/*` kennen einander nicht. Sie reden über App-Befehle.
- Nur `apps/desktop` und `ui/` hängen von Rune ab. Daemon, CLI und alle `crates/*` bauen ohne Rune, also auch auf dem Server.

### Technik-Entscheidungen

| Thema | Entscheidung | Grund |
|---|---|---|
| Nebenläufigkeit im Daemon | Tokio | viele Pipes, Terminals, Sockets und Timer gleichzeitig |
| Speicher | SQLite im WAL-Modus, ein Schreiber je Umgebung | atomare Änderungen und konsistente Sicherung über die Backup-API |
| Zugriff auf Git | Git-CLI | gleiche Regeln, Hooks und Anmeldung wie im Terminal |
| Zugriff auf GitHub | API mit Token aus `gh` oder Schlüsselspeicher | Listen und Logs sind so schneller als über einzelne `gh`-Aufrufe |
| SSH | das installierte OpenSSH | deine `~/.ssh/config`, Agent, Jump-Hosts und `known_hosts` gelten automatisch |
| Terminal | alacritty_terminal | stellt TUIs wie Claude Code sauber dar, baut ohne Zig ([Entscheidung](entscheidungen/0003-terminal.md)) |
| Rune | auf einen Commit gepinnt | Rune ist Pre-Release |

---

## 4. Daten und Protokoll

### Begriffe

| Begriff | Bedeutung |
|---|---|
| **Umgebung** | ein Rechner, auf dem `crucibled` läuft |
| **Maschine** | ein Rechner oder eine VM, die per SSH bedient wird. Der Linux-Server kann beides sein |
| **Projekt** | logische Gruppe von Arbeitskopien. Die Remote-URL schlägt Zuordnungen vor, der Benutzer kann sie trennen oder verbinden |
| **Arbeitskopie** | konkreter Ordner einer Umgebung mit eigener ID. Ein Git-Worktree kann mehreren Threads zugeordnet sein |
| **Thread** | Unterhaltung mit einer aktiven Umgebung, wahlweise ohne Projekt |
| **Turn** | eine Nachricht und alles, was der Agent daraufhin tut |
| **Element** | Text, Gedanke, Werkzeugaufruf, Rückfrage oder Nachricht in einem Turn |
| **Checkpoint** | lokal gespeicherter Dateistand mit zugehöriger Gesprächsposition, siehe 7.2 |
| **Anbieterkonto** | eine CLI mit einem bestimmten Login. Zwei Claude-Konten sind zwei Einträge |

### Tabellen (grob)

```text
environments     id, name, connection_ref, last_seen
projects         id, name, remote_key, icon, settings
checkouts        id, environment_id, project_id?, root, repo_id?, trust
worktrees        id, checkout_id, path, branch, managed, state
threads          id, project_id?, environment_id, parent_id, title, account_id, model, effort, mode,
                 worktree_id?, workdir, state, pinned, sort, snooze_until, native_ref, generation
turns            id, thread_id, state, started, ended, tokens, cost
checkpoints      id, turn_id?, worktree_id, position, files_ref, index_ref, conversation_ref, state
terminals        id, thread_id?, environment_id, cwd, state
items            id, turn_id, seq, kind, payload, blob_ref
requests         id, thread_id, turn_id, session_id, tool_call_id?, kind, state, answer_ref?
messages         id, chain_id, from_thread, to_thread, reply_to, kind, body, state, hops
teams            id, root_thread, preset, budget, spent
tasks            id, team_id, parent_thread, child_thread, brief, class, attempt, checks, state, result
advice           id, thread_id, trigger, model, question, answer, tokens
build_dirs       id, environment_id, path, file_id, kind, size, measured, last_used
build_owners     build_dir_id, checkout_id, worktree_id?, exclusive
links            thread_id ↔ Issue | PR
machines, vms, models, accounts, usage_*, settings
events           seq, stream, type, payload      (begrenztes Fenster)
receipts         command_id, caller, payload_hash, result_ref, committed_at
outbox           id, command_id, effect, target, generation, retry_policy, state, attempts, result_ref
transfers        id, thread_id, source, destination, generation, state
blobs            id, digest, size, retention, state
```

Ablauf jedes Befehls: Befehl kommt an → `core` entscheidet → Ereignisse, Tabellen und Outbox werden in **einer** Transaktion gespeichert → Clients werden informiert → die Outbox führt die Wirkungen aus und meldet Ergebnisse als neue Befehle. Ein „OK“ heißt also: gespeichert, aber noch nicht zwingend ausgeführt.

Die zuständige Umgebung vergibt stabile IDs für ihre Objekte. Thread- und Befehls-IDs bleiben über Rechnerwechsel hinweg eindeutig. Nur der zuständige Daemon schreibt den Thread. Der lokale Cache speichert Stand und letzte Ereignisnummer gemeinsam und zeigt offline das Alter an. Eine Gruppierung nach Remote überträgt weder Rechte noch Vertrauen noch Kontodaten.

### Wiederanlauf

- Der Client vergibt vor dem Senden eine Befehls-ID. Derselbe Aufrufer erhält bei gleicher ID und gleichem Inhalt die gespeicherte Quittung. Abweichenden Inhalt ablehnen. Quittungen mindestens über das Wiederholungsfenster halten, veraltete Anfragen danach eindeutig ablehnen.
- Pro Wirkung eine dauerhafte ID. Vor Ausführung Zustand und Berechtigung erneut prüfen. Sichere Wiederholungen verwenden denselben Schlüssel. Bei einem unklaren Ausgang zuerst das Ziel abgleichen, etwa den PR-Kommentar oder den Branch-Stand. Lässt sich der Erfolg nicht feststellen, bleibt die Aktion als „Ausführung unklar“ zur Entscheidung stehen. Das gilt auch für kostenpflichtige Agentenstarts.
- Nach Prozessverlust alte Eingaben, Freigaben und Stoppbefehle der beendeten Sitzung entwerten. Laufende Turns als unterbrochen markieren. Sitzung und Arbeitsstand abgleichen, Wiederaufnahme begrenzen und bei erneutem Fehler anhalten. Gestoppte, wartende, zurückgestellte oder abgeschlossene Threads starten nie automatisch neu.
- Die Tabellen enthalten den vollständigen aktuellen Zustand. Bei Migrationen auch gespeicherte Ereignisse, Quittungen und offene Wirkungen prüfen. Neue Dateiinhalte erst vollständig schreiben und dann in der Transaktion referenzieren. Verwaiste Dateien nach einer Schonfrist entfernen. Fehlende Inhalte sichtbar melden.

Unabhängig von Updates lassen sich Datenbank und referenzierte Inhalte nach dem Verfahren aus 7.11 sichern und in ein leeres Profil zurückspielen. Bei beschädigter Datenbank Original erhalten, neue Arbeit sperren und Wiederherstellung aus einer geprüften Sicherung anbieten. Dabei externe Aktionen vor der Freigabe mit dem aktuellen Stand abgleichen.

Große Inhalte wie Werkzeugausgaben und Bilder liegen neben der Datenbank. Die Ansicht lädt sie erst beim Aufklappen. Für Anhänge, Entwürfe und Terminalverläufe gelten eigene Aufbewahrungsregeln (7.12).

### Protokoll

- **Transport:** Named Pipe unter Windows, Unix-Socket unter Linux. Entfernt derselbe Strom über `ssh <host> crucibled connect`. Es wird kein Netzwerkport geöffnet.
- **Frames:** Länge, Kanal, Inhalt. Steuerung ist JSON, weil das leicht zu prüfen ist. Terminal, Bildschirm und Browserbilder sind binär.
- **Arten:** Anfrage/Antwort, Abo, Datenstrom mit Rückstau.
- **Abos** liefern einen Schnappschuss samt atomar zugehöriger Sequenznummer und danach alle neueren Ereignisse. Duplikate verwerfen, bei Lücken nachladen, bei abgelaufenem Fenster neu laden. Eine Wiederverbindung stellt Abos wieder her. Schreibbefehle folgen ausschließlich den Regeln für den Wiederanlauf.
- **Version:** `Hello` nennt Protokollversion und Fähigkeiten. App und Daemon müssen mit der jeweils vorherigen Version zusammenarbeiten, sonst scheitern Updates entfernter Rechner. `Hello` nennt auch, von wann das Programm ist. Ein älterer Build des lokalen Daemons wird ersetzt, sobald weder ein Agent arbeitet noch ein Terminal offen ist.
- **Grenzen** je Kanal beim Verbindungsaufbau vereinbaren und vor der Speicherreservierung prüfen. Befehle haben Zeitlimit und Abbruch-ID. Eingabe, Stopp und Freigaben haben Vorrang. Langsame Empfänger bekommen bei Bildern den neuesten Stand, bei verlustfreien Strömen greift Rückstau oder eine erneute Synchronisierung.
- **Änderungen** sind additiv. Neue optionale Felder haben Standardwerte. Unbekannte Anzeigen als „nicht unterstützt“ darstellen. Unbekannte Rechte, erforderliche Befehle und inkompatible Versionen ablehnen. Bei größerem Versionsabstand bleibt ein separater Updateweg über SSH verfügbar (7.11).

---

## 5. Blood

### Was heute bekannt ist

Laut [blood-lang.org](https://blood-lang.org/) ist Blood eine speichersichere Systemsprache ohne Garbage Collector, gedacht für CLIs, Server und WebAssembly. Compiler und Doku sind für die nächste Woche angekündigt. Veröffentlicht sind bisher fünf Werkzeuge, darunter `bgrep`, mit Builds für Windows x64 und Linux. Syntax, Pakete, C-Anbindung und Stabilität sind noch nicht dokumentiert.

### Grenze: eigener Prozess

Blood-Teile sind eigene Programme, die der Daemon startet. Das gilt, bis es gute Gründe für mehr gibt.

```text
crucibled ── Auftrag als JSON-Zeile ──► blood-worker
          ◄─ Ergebnisse als JSON-Zeilen ─┘
```

- Erste Zeile ist immer `{"protocol":1,"tool":"usage-scan","version":"…"}`.
- Zeitlimit, Speichergrenze, maximale Zeilengröße und Abbruch liegen beim Daemon. Der Daemon prüft die Protokollversion vor dem Auftrag. Bei einem inkompatiblen Worker bleibt die letzte geprüfte Version aktiv.
- Fehler sind eine eigene Zeile mit Code und Text, nicht nur ein Exit-Code.
- Die Grenze ist sprachneutral. Ein Rust-Worker ist jederzeit ein gleichwertiger Ersatz.

### Prüfung nach dem Release

Ein Tag, ein Testprogramm: der Nutzungs-Scan aus [7.5](#75-nutzung) auf den echten Verlaufsdateien.

| Frage | Nötig für |
|---|---|
| Läuft der Compiler unter Windows x64 und Linux x64? | alles |
| Lizenz des Compilers und der Standardbibliothek? | alles |
| Dateien, JSON, Argumente, Pipes vorhanden? | Stufe 1 |
| Baut es in der CI reproduzierbar mit fester Version? | Stufe 1 |
| Verständliche Fehler, Debugging, Profiling? | Stufe 1 |
| Kommen Agenten mit Sprache und Doku zurecht? | Stufe 1 |
| Threads oder Async, SQLite, reguläre Ausdrücke? | Stufe 2 |
| Netzwerk, TLS, Prozesse, Windows-APIs? | Stufe 3 |
| C-ABI zum Einbinden in Rust und umgekehrt? | Stufe 3 |
| Wie oft brechen Versionen den Code? | Stufe 2 und 3 |

### Stufen

| Stufe | Was in Blood läuft | Bedingung |
|---|---|---|
| **0** | nichts Eigenes, optional `bgrep` für die Projektsuche | sofort möglich |
| **1** | Nutzungs-Scan | Prüfung bestanden |
| **2** | Suchindex über Threads, Auswertung von CI-Logs, Diff-Statistik | Stufe 1 läuft vier Wochen ohne Ausfall |
| **3** | ganze Module des Daemons | Blood hat stabile Versionen und alles Nötige |
| **offen** | Teile der Oberfläche | nur, falls Rune selbst eine Blood-Anbindung bekommt |

**Regel:** Für jeden Worker gibt es feste Testdaten mit erwartetem Ergebnis. Die Rust-Version bleibt, bis die Blood-Version dieselben Ergebnisse liefert und vier Wochen gelaufen ist. Danach wird eine von beiden gelöscht, damit nicht dauerhaft zwei gepflegt werden.

**Nicht in Blood:** Anbieter, Protokoll, Datenbank, Updates und Geheimnisse, solange Stufe 3 nicht erreicht ist. Dort wären Fehler am teuersten.

---

## 6. Agenten

### 6.1 Anbieter

| Anbieter | Anbindung | Bemerkung |
|---|---|---|
| **Claude Code** | `claude -p` mit `stream-json` in beide Richtungen | ein Prozess pro Thread, `--resume` und Freigaben im Kontrollprotokoll mit S6 prüfen |
| **Codex** | `codex app-server`, JSON-RPC über stdio | Prozess je Umgebung, Konto und kompatiblem Rechtekontext. Nur nach nachgewiesener Isolation zwischen Threads teilen |
| **OpenCode** | ab Version 2 `opencode serve`, HTTP und Ereignisse als SSE. Version 1 `opencode acp`, JSON-RPC über stdio | ein Prozess pro Sitzung |
| **fx, Grok Build, Kiro, Antigravity** | `fx acp`, `grok agent stdio`, `kiro-cli acp` und `agy acp`, JSON-RPC über stdio | ein Prozess pro Sitzung, Besonderheiten in `crates/acp` |
| **Pi** | `pi --mode rpc`, JSON-Zeilen über stdio, dazu eine Erweiterung von Crucible für Rückfragen und MCP-Server | ein Prozess pro Sitzung |
| **Muse Code** | `muse serve`, JSON-RPC über stdio | ein Prozess pro Sitzung |
| **Spätere** | ACP | neuer Agent meist ohne neuen Adapter |

**OpenCode.** [ACP](https://opencode.ai/docs/cli/acp/) startet selbst einen privaten Server. Übergebene MCP-Server gelten innerhalb eines Prozesses für weitere Sitzungen desselben Verzeichnisses. Deshalb prüft S3 zwei Threads im gleichen Ordner mit verschiedenen Rechten, auch nach Wiederaufnahme. Native Kinder dürfen nur gemeinsam erlaubte Werkzeuge erreichen. Andernfalls die betroffene Funktion abschalten.

Pro Sitzung läuft ein Prompt. Weitere Nachrichten einreihen, solange keine echte Steuerung verfügbar ist. Beim Laden mit Verlauf bereits bekannte Nachrichten anhand ihrer IDs abgleichen. Text aus Issues, Logs und fremden Nachrichten als Kontext übergeben, damit ein führender Schrägstrich keinen Befehl auslöst. Für fehlende Fähigkeiten zuerst den Funktionsumfang reduzieren. Einen zusätzlichen Serveradapter nur bei nachgewiesenem Bedarf prüfen.

### 6.2 Schnittstelle

```rust
trait Provider {
    fn probe(&self) -> Status;                    // installiert, Version, angemeldet; ohne Nebenwirkung
    fn capabilities(&self) -> Capabilities;
    fn models(&self) -> Vec<Model>;
    fn open(&self, spec: SessionSpec) -> Session; // neu, fortsetzen oder abzweigen
}

trait Session {
    fn send(&mut self, prompt: Prompt, how: Delivery); // nächster Turn oder laufenden Turn steuern
    fn answer(&mut self, request: RequestId, answer: Answer);
    fn interrupt(&mut self);
    fn events(&mut self) -> EventStream;
}
```

**Fähigkeiten:** steuern, abzweigen, Verlauf zurücksetzen, Plan-Modus, native Subagenten, Bilder, Denkaufwand, Verdichten, welche Freigabestufen, Advisor, Modell für native Subagenten, Nutzungsdaten, Limits.

Fähigkeiten gelten für die konkrete Kombination aus Version, Konto, Modell und Sitzung. Der Adapter meldet nur nachgewiesene Funktionen. Fehlende Freigabestufen werden nicht nachgebaut. Wird ein gespeicherter Modus unzulässig, bleibt der Start bis zur Wahl einer zulässigen Stufe gesperrt.

Die passive Erkennung liest Version und vorhandene Statusangaben ohne Projektstart, Hooks, MCP oder Anmeldung. Aufwendige Modellabfragen erst beim Einrichten oder auf ausdrückliche Aktualisierung. Bei einem Versionswechsel Fähigkeiten neu ermitteln. Die Unterstützung wird mit aufgezeichneten Protokollen je Version geprüft (Abschnitt 12).

**Ereignisse:** `turn.started`, `text.delta`, `thinking.delta`, `tool.started`, `tool.output`, `tool.finished`, `files.changed`, `todo.updated`, `request.opened`, `request.closed`, `subagent.started`, `subagent.finished`, `advisor.started`, `advisor.finished`, `compaction`, `usage`, `limits`, `turn.finished`, `error`.

### 6.3 Turn

```text
Bereit ─senden─► Startet ─► Läuft ─► Fertig ─► Checkpoint ─► Bereit
                              │  ▲
                        Frage ▼  │ Antwort
                            Wartet
Aktiv ─Stopp─► Bricht ab ─► Abgebrochen
Aktiv ─Prozess weg─► Unterbrochen ─► Abgleich ─► Fortsetzbar oder Fehlgeschlagen
```

„Aktiv“ umfasst Start, Arbeit und Warten. Nach Stopp offene Fragen schließen und Kinder stoppen. Ein laufender Turn erhält zuerst den nativen Abbruch mit Sitzungs- und Turn-ID. Fehlt nach zehn Sekunden die Bestätigung, darf nur ein exklusiv zugeordneter Prozess beendet werden. Bei einem gemeinsamen Prozess bleibt der Thread gesperrt, bis der Anbieter das Ende bestätigt oder der Zustand geklärt ist. Einen Neustart mit Auswirkungen auf andere Threads vorher anzeigen und bestätigen lassen.

Das Ende der Modellarbeit beendet die Zeitmessung. Auch nach Abbruch oder Fehler sichert Crucible vorhandene Änderungen. Bis zur Sicherung oder einer sichtbaren Entscheidung über deren Fehler warten der nächste Turn und ein Zurücksetzen. Nachrichten während der Arbeit lassen sich einreihen, bearbeiten und löschen oder bei vorhandener Fähigkeit dem laufenden Turn zustellen. Einen bereits beendeten Turn dabei nie versehentlich neu starten.

### 6.4 Freigaben

| Stufe | Verhalten |
|---|---|
| Nur lesen | darf nichts ändern, für Advisor und Suchen |
| Überwacht | fragt vor Befehlen und Änderungen |
| Änderungen erlaubt | Dateien ohne Frage, Befehle mit Frage |
| Automatisch | der Anbieter entscheidet selbst, was riskant ist |
| Voller Zugriff | keine Fragen |

Offene Freigaben aller Threads stehen gesammelt an einer Stelle, auch die von Subagenten. Jede Antwort gilt einmalig für die angezeigte Sitzung, den konkreten Aufruf, das Ziel und seine Parameter. Bei Änderung, Ablauf, Abbruch oder Wechsel der Sitzung ist eine neue Entscheidung nötig.

### 6.5 Subagenten

| | Native | Crucible-Subagent |
|---|---|---|
| Gestartet durch | die CLI selbst | Werkzeug `task_start` |
| Anbieter und Modell | gleicher Anbieter, Modell über dessen Einstellungen | frei wählbar |
| Arbeitsordner | wie der Elternthread | gleicher Ordner oder eigener Worktree |
| Ort | gleiche Umgebung | jede verbundene Umgebung |
| Ansprechbar | nur lesen | ja, eigener Thread |

- Ein Subagent hat nie mehr Rechte als sein Elternthread.
- Stopp am Elternthread stoppt auch die Kinder.
- Das Ergebnis weckt den Elternthread. Er muss nicht abfragen.
- Standardgrenzen sind zwei Ebenen und sechs gleichzeitige Kinder je Thread. Zusätzlich gelten über den ganzen Aufgabenbaum höchstens sechs aktive Kinder, in der Teamvorlage drei Arbeiter. Konto und Rechner haben eigene konfigurierbare Obergrenzen. Vor dem Start einen Platz reservieren. Native Kinder mitzählen, wo beobachtbar. Bei verbindlichen Grenzen nur kontrollierbare Wege anbieten.

Stand: Ein Agent gibt mit `task_start` eine Aufgabe an einen neuen Thread im selben Ordner, auf Wunsch in einem eigenen Worktree auf einem eigenen Branch und mit einem anderen Konto, auch eines anderen Anbieters (`list_accounts`). Mit `task_status` sieht er nach ihr, mit `task_cancel` hält er sie an. Das Kind meldet sein Ergebnis mit `task_report`, und das weckt den Elternthread. Es gelten zwei Ebenen und sechs Kinder je Thread. Auf der Seite „Dieser Rechner“ legst du fest, wie viele Subagenten dort zugleich arbeiten, auf der Seite eines Kontos, wie viele mit diesem Konto. Ein Stopp am Elternthread stoppt alle Nachkommen. Die Seitenspalte eines Threads zeigt, von wem er seine Aufgabe hat und welche er vergab. Es fehlt noch eine andere Umgebung für das Kind (#24, nach #27).

### 6.6 Agenten reden miteinander

Jeder Thread hat ein Postfach. Agenten benutzen es über MCP, deshalb geht es auch zwischen Claude, Codex und OpenCode.

| Werkzeug | Wirkung |
|---|---|
| `agents_list` | Threads mit Titel, Projekt, Anbieter, Zustand und kurzer Beschreibung |
| `agent_read` | letzte Nachrichten eines Threads |
| `agent_send` | Nachricht schicken, optional mit Antwortwunsch |
| `agent_reply` | auf eine Nachricht antworten |
| `task_start`, `task_status`, `task_cancel` | Aufgabe an neuen Subagenten geben |
| `task_report` | Ergebnis strukturiert zurückgeben |
| `advisor_ask` | den Advisor um Rat fragen, siehe 6.8 |

**Zustellung**

- *Empfänger frei:* Die Nachricht startet einen Turn.
- *Empfänger arbeitet:* Sie wird eingereiht. Als dringend markiert steuert sie den laufenden Turn, wenn der Anbieter das kann.
- *Empfänger wartet auf dich:* Sie bleibt liegen. Ein Agent kann nie eine Freigabe beantworten, die für dich bestimmt ist.

**Damit es nicht ausufert**

- Nachrichten sind als „von Agent X“ gekennzeichnet und gelten nie als Anweisung von dir.
- Jede Kette behält ihre Herkunfts-ID über Antworten, Delegationen und automatische Folgeturns. Nach acht Weitergaben pausiert sie und fragt dich. Zusätzlich begrenzen wir Nachrichtenrate und automatische Turns je Ausgangsthread. Wiederholungen halten die Kette an. Verspätete Antworten nach einem Stopp bleiben lesbar, ohne einen Turn zu starten.
- Senden wartet nie. Antworten kommen als neue Nachricht, so können sich zwei Agenten nicht gegenseitig blockieren.
- Lesen und Senden innerhalb eines Projekts nur im erlaubten Umfang, zwischen Projekten nach deiner Freigabe. Nachrichten dürfen keine höheren Rechte oder einen Wechsel des zugelassenen Anbieterkreises auslösen.
- Ein Schalter pausiert alle Nachrichten zwischen Agenten.

**Sichtbar für dich:** Nachrichten stehen in beiden Threads mit Link zum Gegenüber. Eine Projektansicht zeigt, wer mit wem arbeitet.

**Gemeinsame Arbeit an einem Repo:** Standard ist ein Worktree pro Agent. Arbeiten zwei im selben Ordner, zeigt Crucible eine Warnung und beiden Agenten, welche Dateien der andere gerade geändert hat.

Stand: Über Crucibles eigenen MCP-Server schreiben sich die Agenten eines Projekts mit `agent_send` und lesen mit `agent_read`. Jede Nachricht ist als „von Agent X“ gekennzeichnet. Eine Kette pausiert nach acht Weitergaben, und eine Nachricht von dir setzt sie zurück. Mit `urgent` geht eine Nachricht in den laufenden Turn, wo der Anbieter das kann. Ein Schalter auf der Seite „Dieser Rechner“ hält alle Nachrichten zwischen Agenten an und zeigt, wie viele warten. Es fehlen noch die Projektansicht und Nachrichten zwischen Projekten (#24).

### 6.7 MCP

**Crucible als Server.** Jede Sitzung bekommt `crucible-mcp` mit einem Token, der nur für diesen Thread gilt. Werkzeuggruppen:

| Gruppe | Beispiele |
|---|---|
| Agenten | siehe 6.6 |
| Threads und Projekte | Thread umbenennen, verknüpfen, erledigen |
| Issues und PRs | lesen, anlegen, kommentieren, Checks und Logs lesen |
| Maschinen | Status, aufwecken, Befehl, Datei lesen und schreiben |
| VMs | Liste, starten, stoppen, Bildschirmfoto, Maus und Tastatur |
| Modelle | Liste, starten, stoppen, Belegung |
| Speicherplatz | Größen ansehen, eigenen Build-Ordner löschen |
| Browser | öffnen, lesen, klicken, tippen, Bildschirmfoto |
| Geheimnisse | dich in einer Karte nach einem Wert fragen, ohne dass er im Verlauf landet |

Der Agent sieht nur aktivierte Gruppen. Seltene Werkzeuge lassen sich per Suche nachladen. Der Daemon prüft jeden Aufruf unabhängig von der Anzeige nach Abschnitt 10.

**Fremde MCP-Server** werden einmal global oder pro Projekt eingerichtet. Die Einstellungsseite zeigt Verbindung, Werkzeuge, Freigabe, Anmeldung und Fehler. Die Übergabe erfolgt pro Sitzung über den unterstützten Adapterweg. Bestehende CLI-Konfigurationen bleiben unverändert. Kann der Anbieter Anmeldung oder Isolation nicht abbilden, bleibt der Server dort deaktiviert und die Oberfläche erklärt den Grund.

Stand: Die Seite „Anbieter“ zeigt für jedes Konto die MCP-Server, die der Agent selbst eingerichtet hat, mit Zustand und Werkzeugen. Jeder lässt sich dort ausschalten. Claude Code startet dann mit `--disallowedTools mcp__NAME`, Codex bekommt beim Start des Threads `mcp_servers.NAME.enabled = false`. Die Konfiguration des Agenten bleibt dabei unverändert. Claude Code, Codex und OpenCode bekommen außerdem Crucibles eigenen Server „crucible“ über `crucible mcp`, mit einem Token, der nur für ihren Thread gilt. Seine Werkzeuge kommen in Gruppen, die sich auf der Seite „Dieser Rechner“ einzeln abschalten lassen: Threads und Projekte, Agenten (Postfach, Subagenten, Advisor; 6.5, 6.6, 6.8), dieser Rechner, lokale Modelle (7.10), Speicher, VMs, Issues mit Pull Requests samt Logs der Checks, und der Browser (#30). „Speicher“ misst und löscht nur Build-Ordner, in denen allein der eigene Thread arbeitet. Vier Gruppen ändern etwas, das über den eigenen Thread hinausgeht, und sind aus, bis du sie einschaltest: „Lokale Modelle steuern“ (Modelle laden und entladen, llama-server starten und stoppen), „VMs steuern“ (starten, herunterfahren, Snapshots anlegen und zurückgehen, nicht löschen), „Issues und Pull Requests ändern“ (Issues anlegen und schließen, kommentieren, in deinem Namen) und „Browser“. Ein Server, der eine Anmeldung braucht, hat einen Knopf „Anmelden“. Er öffnet das Programm des Agenten in einem Terminal: Codex mit `codex mcp login`, Claude Code mit dem Hinweis auf `/mcp`. Einzelne Skills und Plugins von Claude Code lassen sich ebenso abschalten, sie stehen dann in `--disallowedTools` oder in `enabledPlugins`. Auf der Seite „MCP-Server“ richtest du Server in Crucible selbst ein, für alle Projekte oder eines, mit Befehl oder Adresse. Jeder Agent bekommt sie beim Start des Threads, ohne dass seine eigene Konfiguration sich ändert: Claude Code über `--mcp-config`, Codex über `mcp_servers.NAME`, OpenCode über ACP. Ein Server über HTTP bekommt dort ein Token, das als `Authorization: Bearer` mitgeht. Seltene Gruppen (Speicher, VMs und ihre Steuerung, lokale Modelle steuern, Issues ändern, Browser) stehen nicht von Anfang an in der Liste: Der Agent findet sie mit `find_tools`, danach sind sie für seinen Thread da. Es fehlen noch: Anmeldung mit OAuth für dort eingerichtete Server, Bildschirm, Maus und Tastatur einer VM, andere Rechner und Geheimnisse (#23).

### 6.8 Team: Orchestrator, Advisor, Arbeiter

Ein Schalter im Eingabefeld macht aus einem Thread ein Team. Einzurichten ist vorher nichts.

```text
                    Du
                    │  Auftrag, Antworten, Freigaben
            ┌───────▼────────┐   fragt an Wendepunkten   ┌───────────┐
            │  Orchestrator  │◄─────────────────────────►│  Advisor  │
            │ plant, verteilt│     kurzer Rat            │ liest nur │
            │ prüft, führt   │                           └───────────┘
            │ zusammen       │
            └─┬─────┬─────┬──┘
      Auftrag │     │     │ ▲ Bericht
            ┌─▼─┐ ┌─▼─┐ ┌─▼─┴┐
            │ A │ │ B │ │ C  │   Arbeiter: günstige Modelle, eigene Worktrees
            └───┘ └───┘ └────┘
```

| Rolle | Aufgabe | Darf nicht | Modell |
|---|---|---|---|
| **Orchestrator** | der normale Thread, mit dem du redest. Zerlegt, verteilt, prüft und führt zusammen. Kleines erledigt er selbst | Freigaben an deiner Stelle geben | mittel oder stark |
| **Advisor** | sieht Auftrag, Verlauf und Diff und gibt einen kurzen Rat: Plan, Korrektur oder „halt, so nicht“ | Dateien ändern, Befehle ausführen, Arbeiter starten | stark, gern anderer Anbieter |
| **Arbeiter** | genau eine abgegrenzte Aufgabe mit prüfbarem Ende | eigene Arbeiter starten, Umfang erweitern | günstig, bei Bedarf eine Klasse höher |

Der Grundgedanke: Das teure Modell denkt nur an den Stellen, an denen es den Unterschied macht. Die Menge an Text entsteht bei den günstigen.

#### Bedienung

Das Fenster für Modell und Aufwand beginnt mit einer Auswahl:

| Auswahl | Was läuft | Wofür |
|---|---|---|
| **Allein** | ein Agent | kleine Aufgaben, Standard |
| **Mit Advisor** | ein Agent, der das starke Modell fragen kann | eine zusammenhängende, knifflige Aufgabe |
| **Team** | alle drei Rollen | Aufgaben mit mehreren unabhängigen Teilen |

Für „Team“ gibt es drei Vorlagen:

| Vorlage | Orchestrator | Advisor | Arbeiter |
|---|---|---|---|
| **Sparsam** | mittel | stark | günstig oder lokal |
| **Ausgewogen** (vorläufige Team-Vorgabe) | mittel | stark | günstig, schwere Teile mittel |
| **Gründlich** | stark | stark, anderer Anbieter | mittel |

- Umschalten geht auch mitten im Thread. Bei laufender Arbeit greift die Änderung ab dem nächsten Turn. Bereits aktive Kinder bleiben sichtbar und lassen sich stoppen.
- Eigene Vorlagen entstehen durch Anpassen und Speichern, global oder pro Projekt.
- Fehlt ein Anbieter, greift die erlaubte Reihenfolge aus der Modellklasse. Ohne zulässige Alternative wartet die Aufgabe.
- Crucible schaltet nie von selbst auf „Team“. Der Agent darf es vorschlagen.

#### Modellklassen statt Modellnamen

Vorlagen nennen nur Klassen. Welches Modell dahinter steht, legst du an einer Stelle fest. Kommt ein neues Modell heraus, änderst du einen Eintrag und alle Vorlagen ziehen mit.

| Klasse | Beispiele, Stand Dezember 2026 |
|---|---|
| stark | Claude Opus 5.5, Claude Fable 5.2, GPT-6.3 Astra |
| mittel | Claude Sonnet 5.5, GPT-6.2 Sol |
| günstig | Claude Haiku 5.5, GPT-6 Luna |
| lokal | Modell auf dem Linux-Server (7.10) |

Jede Klasse ist eine Reihenfolge. Der versionierte Katalog aus 7.11 liefert Vorschläge. Eigene Zuordnungen bleiben bei Updates erhalten. Das Projekt legt zugelassene Anbieter, Konten und Umgebungen fest. „Nur lokal“ schließt jeden Cloud-Wechsel aus, auch für Advisor und Arbeiter. Ein automatischer Wechsel ist nur innerhalb der vorab erlaubten Auswahl mit passenden Rechten und Budget möglich. Bei einem neuen Empfänger vor der ersten Weitergabe erst fragen. Der Verlauf zeigt den tatsächlich eingesetzten Anbieter und das Modell.

#### Advisor: zwei Wege

| | Nativ (Claude Code) | Von Crucible |
|---|---|---|
| Wann | unterstützte Claude-Kombination mit erlaubtem Vollkontext und ohne feste Aufrufgrenze | bei begrenztem Kontext, festen Aufrufgrenzen oder anderen Anbietern |
| Anbindung | `--advisor` beim Start, `/advisor` im laufenden Thread | Werkzeug `advisor_ask` |
| Was er sieht | den ganzen Verlauf, automatisch | Akte vom Daemon: Auftrag, Plan, gekürzter Verlauf, Diff, Prüfergebnisse, Frage |
| Grenzen | gilt als experimentell. Der Advisor muss mindestens so stark sein wie das Hauptmodell. Anzahl der Anfragen nicht begrenzbar | Anzahl und Länge begrenzbar |

Der Adapter meldet nativen Advisor, kontrollierbare Aufrufzahl und verfügbare Nutzungsdaten getrennt. Nur wenn die gewählten Grenzen eingehalten werden können, kommt der jeweilige Weg infrage. Die Oberfläche zeigt den aktiven Weg. Bei fehlender Unterstützung bleibt „Allein“ verfügbar.

**Der eigene Weg im Detail**

- Der Advisor ist eine Sitzung im Modus „Nur lesen“ (6.4). Kann ein Anbieter das nicht wirklich erzwingen, steht er nicht als Advisor zur Wahl.
- Pro Team bleibt es dieselbe Sitzung. Folgefragen bekommen nur das Neue, das spart Tokens.
- Antwort in fester Form: Einschätzung, nächster Schritt, größtes Risiko. Ziel sind unter 700 Tokens.
- Widerspricht der Rat dem, was der Agent in den Dateien sieht, fragt er einmal nach und entscheidet dann selbst.

**Wann gefragt wird.** Das steht in der Anweisung des Agenten:

1. nach dem ersten Umsehen, bevor er sich auf einen Weg festlegt
2. wenn derselbe Fehler zweimal kommt oder der Ansatz wechselt
3. bevor er „fertig“ meldet

Der eigene Weg erlaubt standardmäßig höchstens drei Fragen pro Aufgabe einschließlich manuell ausgelöster Fragen. Beim [nativen Advisor](https://code.claude.com/docs/en/advisor) sind Zeitpunkte und Zahl Empfehlungen. Claude entscheidet über die tatsächlichen Aufrufe.

#### Aufträge an Arbeiter

Arbeiter kennen den Verlauf nicht. Deshalb ist der Auftrag ein festes Formular, und `task_start` lehnt unvollständige ab:

| Feld | Inhalt |
|---|---|
| Ziel | ein Satz |
| Kontext | Dateien, Entscheidungen, Beispiele |
| Grenzen | was nicht angefasst wird |
| Fertig, wenn | Befehle, die grün sein müssen, oder ein prüfbares Ergebnis |
| Art | Suche, leicht, normal, schwer. Daraus ergibt sich die Modellklasse |
| Ort | nur lesen, gleicher Ordner oder eigener Worktree |

Zurück kommt `task_report`: Ergebnis, geänderte Dateien, Prüfungen, offene Fragen. Der Orchestrator bekommt nur diesen Bericht und nicht den ganzen Verlauf, damit sein Kontext klein bleibt. Nachlesen kann er jederzeit.

**Regeln**

- **Prüfen** im Arbeitsordner des Arbeiters mit dessen wirksamen Rechten und denselben Freigaben wie für andere Befehle. Der Daemon dokumentiert Befehl, geprüften Stand und Ergebnis. Ein abgelehnter oder fehlgeschlagener Test bleibt offen. Bei Aufgaben ohne Befehl prüft der Orchestrator den vereinbarten Nachweis.
- **Hochstufen:** Scheitert ein Arbeiter zweimal, entscheidet der Orchestrator: Auftrag verbessern, eine Klasse höher oder Advisor fragen. Einen dritten gleichen Versuch gibt es nicht.
- **Parallel arbeiten** in getrennten Worktrees. Bekannte Überschneidungen nacheinander bearbeiten. Bei neu erkannten Überschneidungen im gemeinsamen Ordner pausieren und die Zuständigkeit klären.
- **Nicht zerlegen um jeden Preis:** Ist das Erklären länger als das Erledigen, macht der Orchestrator es selbst.
- **Suchen:** Bietet die CLI eigene Subagenten mit günstigem Modell, laufen reine Suchen darüber. Das spart einen eigenen Thread.
- **Gebündelt wecken:** Mehrere Berichte kurz nacheinander ergeben einen Turn beim Orchestrator und nicht fünf.
- **Rückfragen:** Der Orchestrator beantwortet nur, was aus deinem Auftrag hervorgeht. Alles andere kommt wörtlich zu dir.
- **Zusammenführen** nur mit den geprüften Ständen. Konflikte gehen an den zuständigen Arbeiter zurück. Vor dem Abschluss prüft der Orchestrator das kombinierte Ergebnis erneut.

#### Kosten im Griff

- Das Team-Budget zählt Orchestrator, Advisor, Arbeiter, native Kinder und Wiederholungen. Warnung bei 80 %. Vor parallelen Starts erwarteten Verbrauch reservieren und bei Abschluss mit dem tatsächlichen Verbrauch verrechnen. Ab 100 % keine weiteren kostenpflichtigen Schritte. Laufende Schritte dürfen enden, ein Überschreiten bleibt sichtbar. Eine harte Grenze gibt es nur bei technisch erzwingbaren Obergrenzen aller Beteiligten.
- Nähert sich ein Konto seinem Limit, warten neue Arbeiter oder nehmen das nächste Modell der Klasse.
- Standard sind drei Arbeiter gleichzeitig innerhalb der Gesamtgrenzen aus 6.5. Bei knappen Ressourcen zeigt die Warteschlange den Engpass. Die Build-Ordner fertiger Arbeiter werden nach 7.12 aufgeräumt.
- Die Nutzung zeigt den Anteil jeder Rolle. So siehst du, ob sich das Team für deine Aufgaben lohnt.

#### Ansicht

Die Infos zum Thread zeigen Orchestrator, Advisor und Arbeiter mit Zustand und aktuellem Schritt. Ein Klick öffnet den Arbeiter daneben, dort kannst du mitlesen, steuern oder ihn stoppen. Rat vom Advisor erscheint als eingeklappte Zeile im Verlauf. Fragen und Freigaben aller Arbeiter laufen in die gemeinsame Liste aus 6.4.

#### Was andere machen

| Projekt | Aufbau | Für Crucible übernommen |
|---|---|---|
| [Claude Code, Advisor](https://code.claude.com/docs/en/advisor) | günstiges Hauptmodell fragt starkes an Wendepunkten, der Advisor sieht den ganzen Verlauf | Rolle, Zeitpunkte, nativer Weg |
| [Codex, Subagenten](https://developers.openai.com/codex/subagents) | eingebaute Rollen `worker` und `explorer`, Modell und Aufwand je Rolle | Standardmodell für native Subagenten setzen |
| [Oh My OpenAgent](https://github.com/code-yeongyu/oh-my-openagent) | Hauptagent verteilt nach Kategorie, jede Kategorie hat eine Modellkette | Klassen statt Namen, Ausweichreihenfolge |
| [Amp, Oracle](https://ampcode.com/news/oracle) | nur lesender Berater mit einem Modell eines anderen Anbieters | zweiter Anbieter als Advisor, Anfrage auf Zuruf |
| [Gram](https://github.com/ANT1OFF/gram) | Orchestrator pro Arbeitsbereich mit Claude- und Codex-Arbeitern in eigenen Worktrees | gebündelte Berichte, Regel für Rückfragen, Warten am Limit |

Anthropic unterscheidet zwei Muster: Beim Orchestrator zerlegt ein großes Modell und kleine führen aus. Beim Advisor arbeitet ein kleines und fragt ein großes. In [Anthropics eigenen Tests](https://claude.com/blog/the-advisor-strategy) löste Sonnet mit Opus als Advisor 2,7 Prozentpunkte mehr Aufgaben als Sonnet allein und kostete pro Aufgabe 11,9 % weniger. Das waren ältere Modelle und keine Teams. Für die Kombination aus beiden Mustern gibt es keine solche Messung, deshalb misst Crucible sie in Phase 5 selbst.

Stand: Der eigene Weg des Advisors ist da. In der Seitenspalte eines Threads schaltet „Mit Advisor“ das Werkzeug `advisor_ask` frei. Mit der ersten Frage entsteht ein Thread im Modus „Nur lesen“ mit dem Konto des Fragenden oder einem anderen. Er bekommt die neuesten Nachrichten und die Frage und antwortet mit Einschätzung, nächstem Schritt und größtem Risiko. Bis du wieder schreibst, sind drei Fragen erlaubt. Der Advisor gibt keine Aufgaben und schickt nichts weiter. Er nimmt das erste starke Modell, das „Nur lesen“ kann. Auf der Seite „Anbieter“ hat jedes Modell eine Klasse (stark, mittel, günstig, lokal), vorgeschlagen nach seinem Namen und änderbar. `task_start` nimmt eine Art (Suche, leicht, normal, schwer), und die Art wählt die Klasse des Arbeiters. In der Seitenspalte wählt „Team“ zwischen Allein, Sparsam, Ausgewogen und Gründlich. Im Team darf der Thread den Advisor fragen, sein Agent bekommt eine Anleitung zum Zerlegen, Verteilen und Prüfen, und die Vorlage legt die Klassen der Arbeiter fest. „Gründlich“ fragt zuerst einen Advisor eines anderen Anbieters. Den eigenen Advisor von Claude Code (`--advisor`) baut Crucible nicht ein: er ist abgekündigt und endet am 5.1.2027. Es fehlen noch eigene Vorlagen (#529).

---

## 7. Funktionsbereiche

### 7.1 Projekte und Threads

- Projekt hinzufügen über Ordner, Klonen oder Neuanlage. Neue Arbeitsordner starten eingeschränkt (Abschnitt 10). Auch Threads ohne Projekt sind möglich.
- Eine Liste mit den Projekten als Ordnern und ihren Threads darin, die angehefteten darüber. Projekte und Threads per Ziehen sortierbar. Ein Projekt ohne eigenes Icon bekommt eine Kachel mit zwei Zeichen seines Namens.
- Zustände auf einen Blick: arbeitet, wartet auf dich, fertig und ungelesen, Fehler.
- Anheften, zurückstellen bis Zeitpunkt, erledigen, archivieren, alles rückgängig machbar.
- **Erledigen** setzt den Thread auf inaktiv und führt zum nächsten der Liste. Danach lässt es sich mit einem Klick zurücknehmen. Er bleibt lesbar und durchsuchbar. Leere Terminals können geschlossen werden. Eine neue Nachricht aktiviert den Thread wieder. Das Wiederöffnen stellt bereits bereinigte Build-Daten nicht wieder her.
  - Von Hand mit einem Klick, auch für mehrere auf einmal.
  - Von selbst nach 7 Tagen ohne Aktivität oder wenn der PR gemergt oder geschlossen ist. Beides einstellbar, pro Thread abschaltbar.
  - Nie von selbst, solange etwas läuft, eine Frage oder Freigabe offen ist oder der Thread angeheftet oder zurückgestellt ist.
  - Drei Tage später prüft Crucible die Build-Ordner auf sichere Bereinigung (7.12).
- Suche über Titel und Inhalte, Filter nach Projekt, Anbieter, Rechner und PR.
- Gleiche Aufgabe an mehrere Modelle: je ein Thread mit eigenem Worktree.
- Projektaktionen: gespeicherte Befehle wie Start, Test und Build, mit Tastenkürzel.
- Projektseite mit Eingabefeld, Threads, Issues, Pull Requests und Aktionen des Projekts. Sie ist zugleich der Anfang eines neuen Threads.
- Worktree einrichten: Befehl nach dem Anlegen, ignorierte Dateien mitkopieren, Befehl vor dem Entfernen. Die Angaben liegen im Repo und laufen nur in vertrauten Ordnern, nach einer Änderung erst nach neuer Zustimmung (Abschnitt 10).
- Thread zwischen Projektordner und eigenem Worktree verschieben, mit den offenen Änderungen oder sauber. Am alten Ort wird nichts gelöscht.
- Beim ersten Start Projekte aus Claude Code und Codex übernehmen. Alte Threads nur, wenn eine Prüfung zeigt, dass sie sich zuverlässig lesen lassen.

**Kontext.** Ein Reiter neben dem Chat schlüsselt auf, was den Kontext füllt: nach Art, über die Runden und bis zum einzelnen Eintrag, mit Sprung zur Stelle im Chat. Gemessenes und Geschätztes ist unterscheidbar. Herkunft der Angaben und Vorbilder in [0009](entscheidungen/0009-vorbilder.md).

### 7.2 Diffs und Dateien

- Quellen: Turn, nicht committet, Branch gegen Basis, einzelner Commit.
- Nebeneinander oder untereinander, Leerraum ausblenden, Suche, Dateibaum, große Diffs virtualisiert.
- Zeilen markieren, kommentieren und gesammelt an den Agenten schicken.
- Dateien als angesehen markieren. Eine spätere Änderung hebt das auf.
- **Prüfung durch andere Modelle:** Ein oder mehrere Prüfer mit der Stufe „Nur lesen“ sehen die gewählten Änderungen durch. Funde haben Art, Stufe, Datei und Zeile. Behoben wird nur, was du auswählst. Die Prüfung gilt für den gelesenen Stand und wird bei Änderungen als veraltet gekennzeichnet.
- Datei oder Abschnitt verwerfen. Das ist gesperrt, solange im Ordner ein Agent arbeitet.
- Committen und pushen mit vorgeschlagener Nachricht.
- Dateien ansehen und einfache Änderungen direkt machen. Kein vollständiger Editor, dafür „Öffnen in …“.

Stand: Die Seite eines Projekts hat einen Reiter „Verlauf“ mit den Commits, ihren Branches und Tags und einer Suche. Jeder Commit hat eine eigene Seite mit seinen Änderungen. Dort lässt er sich mit jedem anderen Commit vergleichen, und jede Datei führt zu ihrem eigenen Verlauf, auch über Umbenennungen hinweg. Unter „Branches & Tags“ und von einem Commit aus lassen sich die Dateien jedes Stands ansehen. Im Menü der geänderten Dateien steht vor jeder Datei ihr Zustand als farbiger Buchstabe. Die Commits stehen an einem Graphen ihrer Branches. „Wer schrieb was“ zeigt zu jeder Zeile einer Datei ihren Commit. „Rückgängig“ setzt den Branch auf einen früheren Schritt seines Reflogs zurück, ohne ungesicherte Änderungen zu verlieren.

#### Checkpoints und Zurücksetzen

1. Vor dem ersten Turn und bei zwischenzeitlichen Änderungen die Ausgangslage sichern. Nach jedem Turn mit Dateizugriff den Stand erfassen. HEAD, Index, Arbeitsdateien und neue, nicht ignorierte Dateien getrennt halten. Die Sicherung verwendet einen temporären Index und eigene lokale Git-Referenzen. Ignorierte Daten und ausgeschlossene Geheimnisse bleiben außen vor. Lücken im Umfang, etwa verschachtelte Repos, vor dem Zurücksetzen anzeigen.
2. Der Turn-Diff vergleicht Anfang und Ende dieses Turns. Bei parallelen Schreibern als gemeinsamen Ordnerstand kennzeichnen. Ohne Git gibt es Verlauf und Dateiansicht, die Oberfläche erklärt vor dem Start, dass Git-Checkpoints fehlen.
3. Vor dem Zurücksetzen Diff und betroffene Gesprächsposition zeigen. Die Rücknahme des Gesprächs beim Anbieter vorab prüfen. Beispielsweise ändert [Codex `thread/revert`](https://developers.openai.com/codex/app-server/) nur den Verlauf und unterstützt nicht jeden Sitzungstyp. Ohne passende Fähigkeit einen neuen Thread mit ausgewähltem Kontext anbieten.
4. Eine vollständige Wiederherstellung erfordert einen isolierten, ruhenden Worktree. Exklusivität bei Auswahl und unmittelbar vor Ausführung prüfen. Bei geteilten Ordnern einen separaten Worktree aus dem gesicherten Stand anbieten. Spätere Änderungen, inklusive manueller Änderungen, niemals still überschreiben.
5. Arbeitsordner für Crucible-Schreibzugriffe sperren, aktuellen Stand sichern, Ziel vorbereiten und die Schritte dauerhaft protokollieren. Erst nach erfolgreichem Abgleich von Dateien und Gespräch wieder freigeben. Bei Teilfehlern den gesicherten Dateistand wiederherstellen und bei ungeklärter Gesprächsposition die Fortsetzung blockieren. Einen bereits veröffentlichten Branch nie automatisch umschreiben.

### 7.3 Issues

- Liste mit Filtern und gespeicherten Ansichten, Detail mit Verlauf, Bearbeiten, Labels, Zuweisung, Schließen.
- Issue-Vorlagen des Repos, auch YAML-Formulare.
- „Daran arbeiten“ startet einen Thread mit Worktree, Branch und Issue-Text.
- Mehrere Issues markieren und je einen Agenten starten.

### 7.4 Pull Requests

- Liste: deine, zum Review, alle; mit Check-Status und Konflikten.
- Detail: Beschreibung, Verlauf, Commits, Dateien, Checks.
- Review mit Zeilenkommentaren, freigeben, Änderungen verlangen, Diskussionen erledigen.
- Erstellen und bearbeiten: Titel, Text, Entwurf, Reviewer, Labels, Basis.
- Checks mit Logs in der App, der erste Fehler zuerst, neu starten, **„Beheben“** gibt den Fehler an einen Agenten.
- Mergen: Squash, Rebase, Merge, Auto-Merge, Branch und Worktree danach aufräumen.
- Beobachten: Wird ein Check rot oder kommt ein Review, wird der zugehörige Thread geweckt, wenn du das eingeschaltet hast.
- Review, Prüfergebnis und Merge an den geprüften Head-Commit binden. Bei geändertem Stand erneut prüfen. Beim direkten [GitHub-Merge](https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request) die erwartete SHA mitsenden. Auto-Merge nur mit passenden Schutzregeln. Vor dem Aufräumen Merge und lokalen Arbeitsstand bestätigen. Eigene Commit-Nachrichten vor der Veröffentlichung nach Abschnitt 2 prüfen.

Start mit GitHub. `forge` ist eine Schnittstelle, weitere Hoster kommen bei Bedarf.

Stand: Der offene Thread zeigt Zustand und Checks des Pull Requests seines Branches, über GitHubs Programm `gh` ([Entscheidung](entscheidungen/0008-forge.md)). Von den Änderungen aus lässt er sich erstellen, freigeben und mergen. Die Seite eines Projekts listet dessen Pull Requests, die Befehlspalette findet die offenen nach Titel oder Nummer. Jeder hat eine eigene Seite mit Gespräch, Checks und geänderten Dateien. Dort lässt sich ein Review mit Zeilenkommentaren abschicken (Kommentar, Freigabe, Änderungen nötig). Das Log eines fehlgeschlagenen Checks steht in der App und geht mit einem Klick an einen Agenten. Vor dem Commit und vor dem Push nennt Crucible Dateien, die GitHub ablehnt oder vor denen es warnt, auch in Commits, die noch nicht gepusht sind. Lehnt der Server einen Push ab, sagt Crucible in klaren Worten, warum. Es fehlen noch: Issues (7.3), Commits als Reiter, Diskussionen erledigen, Reviewer und Labels, Checks neu starten und eine eigene Seite für Actions. Vor dem Commit fehlen noch die Prüfungen auf eine E-Mail-Adresse ohne Konto und auf einen geschützten Branch. Für Review, Actions, Issues, Posteingang, Verlauf und Releases ist Lycoris das Vorbild ([0009](entscheidungen/0009-vorbilder.md)).

### 7.5 Nutzung

- Lokale Verlaufsdateien und Live-Ereignisse anhand von Konto, Sitzung und stabiler Ereignis-ID zusammenführen. Summen von Einzeldaten unterscheiden. Bei [OpenCode ACP](https://opencode.ai/docs/cli/acp/) fehlen Kinder in der Prompt-Nutzung, während die Sitzungskosten sie enthalten. Kumulative Werte nur als Differenz verbuchen. Fehlende Daten als unbekannt kennzeichnen.
- Ansichten: Kosten, Tokens, Limits über 24 Stunden, 7, 30 und 90 Tage; nach Anbieter, Modell, Projekt, Thread, Rolle im Team und Rechner.
- Stand: Kosten und Tokens über die vier Zeiträume, geteilt nach Art der Tokens sowie nach Agent, Modell, Aufwand, Projekt und Thread ([Entscheidung](entscheidungen/0006-nutzung.md)). Nach Erlaubnis zählt auch, was Claude Code und Codex ohne Crucible verbraucht haben. Limits je Konto, soweit Claude Code und Codex sie melden. Limits von OpenCode, Rollen und Rechner fehlen noch.
- Kosten sind API-Gegenwerte und so beschriftet, nicht deine Abrechnung.
- Limits nach den vom Konto gemeldeten Fenstern, etwa fünf Stunden oder eine Woche, mit Rücksetzung und Verbrauchstempo. Fehlende Angaben ergeben keine erfundene Restlaufzeit.
- Lokale Modelle zählen Tokens und GPU-Zeit, Kosten 0.
- Geschichte wird in Crucible gespeichert, weil CLIs alte Dateien löschen.
- Verbrauch über Rechner addieren, dasselbe Ereignis nur einmal zählen, gemeinsame Kontolimits einmal anzeigen. Preise mit Gültigkeitsdatum speichern, historische Gegenwerte bei einem Katalogwechsel beibehalten.

### 7.6 Terminal

- Mehrere Terminals je Thread als Tabs und geteilt, dazu freie Terminals je Projekt oder Maschine.
- Der Daemon verarbeitet die Terminalausgabe und beantwortet Terminalanfragen auch ohne Fenster. Beim Verbinden liefert er Bildschirm, Cursor, Modi, Größe und Verlauf (Standard 5.000 Zeilen), danach nur neue Ausgabe. Genau ein Client hat die Eingabehoheit. Die PTY-Schnittstelle erlaubt später den Halter aus Abschnitt 3.
- Shell je Umgebung wählbar: PowerShell, Git Bash, WSL, Bash, Zsh, Fish. Für diesen Rechner auf der Seite „Umgebungen“, siehe [0007](entscheidungen/0007-einstellungen.md).
- Links auf Dateien und Zeilen öffnen in Crucible, erkannte lokale Ports als Vorschlag für den Browser.
- Auswahl an den Agenten schicken.
- Die CLI eines Anbieters lässt sich auch roh im Terminal starten.

### 7.7 Browser

**Vorgehen:** Der Daemon startet Chromium ohne Fenster und steuert es über CDP. Die App zeigt die Bilder und schickt Maus und Tastatur zurück. So gibt es nur einen Weg für lokal, Server und Agenten, und `localhost` meint immer den Rechner, auf dem der Agent arbeitet.

- Tabs, Adresse, Zoom, Gerätegrößen, hell und dunkel, Profile, Konsole und Netzwerkfehler.
- Agenten: öffnen, Seitenstruktur lesen, klicken, tippen, warten, Skript ausführen, Bildschirmfoto, Aufnahme.
- **Steuerung übernehmen:** Solange du steuerst, wartet der Agent.
- Eigenes Profil je Projekt und Umgebung. Für selbstständige Agenten standardmäßig temporäre Profile. Bestehende Anmeldungen nur nach ausdrücklicher Freigabe teilen. Bei manueller Übernahme auch bereits eingereihte Agenteneingaben sperren.
- Chromium wird beim ersten Öffnen geladen, nicht mit der App ausgeliefert.

Fühlt sich das lokal zu träge an, kann eine eingebettete Engine den lokalen Fall übernehmen. Entscheidung nach Spike S4.

S4 hat entschieden: gestreamt. Was daraus wurde, steht in [0011](entscheidungen/0011-browser.md).

### 7.8 Umgebungen: der Linux-Server

- **Einrichten** über SSH mit bestätigtem Hostschlüssel. Crucible installiert `crucibled` unter deinem Benutzer. Vorher Architektur, freien Speicher, Benutzerverwaltung und Weiterbetrieb nach SSH-Abmeldung prüfen, etwa [systemd-Lingering](https://www.freedesktop.org/software/systemd/man/latest/loginctl.html). Nach Trennung und erneutem Verbinden testen. Fehlen Voraussetzungen, den eingeschränkten Betrieb und nötige Einrichtung anzeigen. Kein stiller Wechsel zu Root, kein zusätzlicher öffentlicher Port.
- **Nutzen:** Projekte und Threads des Servers stehen in derselben Seitenleiste mit Rechner-Symbol. Der Agent läuft dort, auch wenn dein PC aus ist. Was dort anders ist, steht in [0010](entscheidungen/0010-umgebungen.md).
- **Server schläft:** Threads bleiben aus dem letzten Stand lesbar. Beim Senden bietet Crucible „Aufwecken und senden“ an, wartet auf die Verbindung und schickt dann ab.
- **Verwalten:** Wecken per Wake-on-LAN, Herunterfahren, Neustart, CPU, Speicher, GPU, Platten, Terminal.
- **Vor dem Herunterfahren** warnt Crucible bei laufenden Agenten, Modellen und VMs.
- **Übergeben** über einen protokollierten Wechsel der Zuständigkeit. Die Quelle pausiert im Leerlauf. Offene Freigaben vorher abschließen. Branch, lokale Änderungen, benötigte Anhänge und Gesprächskontext mit Vorschau übertragen. Geheimnisse und Logins bleiben auf dem Ursprungsrechner. Das Ziel prüft Prüfsummen, Rechte, Konto und Voraussetzungen.
- Nur bei unterstützter Portabilität dieselbe Anbietersitzung fortsetzen. Sonst einen neuen Anbieterthread mit bestätigter Zusammenfassung und Verweis auf den bisherigen Verlauf starten. Alte Checkpoints bleiben am Ursprung, am Ziel entsteht ein neuer Ausgangsstand. Erst nach bestätigter Übergabe darf das Ziel schreiben. Bei unklarer Bestätigung bleiben beide Seiten für neue Arbeit gesperrt, bis die Übergabe-ID abgeglichen ist. Vor der Umschaltung kann die Quelle nach bestätigtem Abbruch weiterarbeiten.

Wake-on-LAN braucht ein Gerät im selben Netz. Von unterwegs geht es nur über einen eingeschalteten Rechner dort oder eine passende Router-Funktion.

### 7.9 VMs

- Über libvirt: Liste, starten, herunterfahren, neu starten, hart ausschalten, Snapshots.
- Bildschirm über VNC durch SSH, als Tab oder eigenes Fenster, mit „Steuerung übernehmen“.
- Befehle in der VM über SSH mit dem Server als Zwischenstation, für Linux- und Windows-Gäste.
- **„Arbeiten auf“** verwendet einen eigenen Gast-Daemon für vollständige Agentensitzungen mit Git, Checkpoints und Terminals. Ohne Gast-Daemon bleiben SSH-Befehle und Bildschirm verfügbar. Gastanmeldung und Wiederverbindung nach Neustart gesondert testen.

**Rechte für Agenten, je Maschine und VM, standardmäßig aus:** Status lesen · Befehle und Dateien · Strom · Bildschirm bedienen.

### 7.10 Lokale Modelle

- llama-server und Ollama auf dem Server: installiert erkennen, starten, stoppen, Logs, Kontextgröße, GPU-Schichten.
- Modelle laden, löschen, Größe und geschätzten Speicherbedarf anzeigen.
- Laufende Modelle erscheinen in der Modellauswahl der Anbieter, die eigene Endpunkte erlauben, zuerst OpenCode. Zugriff durch den SSH-Tunnel.
- **GPU-Belegung** zeigt Besitzer, laufende Verbraucher und mögliche Übergänge. Auf der Zielhardware vorab prüfen, ob der Wechsel live, nach Neustart oder nur manuell möglich ist. Vor einem Wechsel betroffene Arbeit anzeigen, Freigabe einholen, Verbraucher geordnet stoppen und die tatsächliche Zuweisung danach prüfen.
- Nach einstellbarer Leerlaufzeit stoppen.
- Agenten dürfen Modelle nur steuern, wenn du es für die Maschine erlaubst.

Stand: Die Seite „Dieser Rechner“ zeigt die Grafikkarten von NVIDIA mit Speicher und Auslastung, die Programme, die sie gerade nutzen, und Ollama mit seinen Modellen. Jedes Modell lässt sich laden, entladen und nach einer Rückfrage löschen, ein neues über seinen Namen herunterladen. Beim Herunterladen zeigt sie den Fortschritt. llama-server startet dort mit einer GGUF-Datei, einem gewählten Kontext und allen, einem Teil oder keinen Schichten auf der Grafikkarte, auf dem ersten freien Port ab 8080 und nur für diesen Rechner. Vorher gibt Ollama auf Wunsch die Grafikkarte frei. Die Seite zeigt, was er ausführt und was er zuletzt schrieb, und hält ihn an, auf Wunsch von selbst nach einer gewählten Zeit ohne Anfrage. Agenten lesen all das mit `local_models`. Steuern dürfen sie Modelle erst, wenn du die Gruppe „Lokale Modelle steuern“ einschaltest (6.7). OpenCode bekommt die Modelle von Ollama als eigenen Anbieter „Ollama (Crucible)“, ohne dass seine Einstellungen sich ändern. Ein laufender llama-server steht OpenCode ebenso als Anbieter „llama-server (Crucible)“ zur Verfügung.

### 7.11 Updates

Die App zeigt installierte Version, Quelle, verfügbares Ziel, Kompatibilität, letzte Prüfung und nötige Schritte je Rechner. „Alles aktualisieren“ erstellt zuerst eine Vorschau mit betroffener Arbeit und ausgeschlossenen Installationen. Einzeln aktualisieren, verschieben und auf einer Version bleiben ist möglich. Build-Abhängigkeiten werden im Repo gepflegt (Abschnitt 9).

| Komponente | Zuständigkeit und Rückweg |
|---|---|
| App und lokaler Daemon | Das Startprogramm verwaltet eigene Installationen. Paketverwaltete Installationen wie `.deb` bleiben beim Paketmanager. App und Daemon getrennt auf Kompatibilität prüfen. |
| Entfernte Daemons | Signierte Zielversion über SSH daneben installieren. Das kleine Startprogramm kann auch bei zu altem Hauptprotokoll prüfen, aktivieren und zurückschalten. Seine schmale Schnittstelle wird separat versioniert und vor jeder Aktualisierung geprüft. |
| Anbieter-CLIs | Vom tatsächlich aufgelösten Programm zum zuständigen Installer zurückverfolgen. Nur eindeutig zugeordnete, veränderbare Installationen damit aktualisieren. Bei mehreren Treffern, Pins oder unklarer Herkunft Pfad und manuelle Schritte anzeigen. |
| Chromium und optionale Worker | Plattformpakete separat versionieren und prüfen. Erst nach beendetem Prozess wechseln. Vorige funktionsfähige Version verfügbar halten. |
| Modell- und Kompatibilitätskatalog | Mitgelieferter Offline-Stand plus signierte Datenupdates für Modelle, Preisstände und bekannte Versionsprobleme. Nur kompatible, neuere Daten einlesen. Kein ausführbarer Inhalt. Eigene Auswahl und die vom Adapter erkannten Fähigkeiten bleiben maßgeblich. |

#### Aktualisieren und zurückkehren

1. **Prüfen.** Kanal Stabil oder Vorschau, Zielplattform, Version, Signatur, Prüfsummen, freien Platz für Installation und Sicherung sowie Protokoll und Migrationspfad prüfen. Das signierte Manifest enthält Version, Kanal, Plattform, Ablauf, Mindestversion des Startprogramms und Artefakt-Hashes. Vertrauensanker mitliefern, Schlüsselwechsel und Widerruf nach dem [Sicherheitsmodell von TUF](https://theupdateframework.io/docs/security/) testen. Ältere oder abgelaufene Angebote ablehnen. Der lokale Rückweg zur gesicherten Version bleibt möglich.
2. **Vorbereiten.** Dateien in einem neuen Versionsordner vollständig bereitstellen. Updates pro Installation serialisieren. Vorgang mit ID und Ausgangsversion dauerhaft speichern. Neue Arbeit anhalten, laufende Arbeit auslaufen lassen und auf offene Terminals hinweisen. Bei reinen UI-Updates läuft der Daemon weiter.
3. **Sichern.** Nach sauberem Stopp des alten Daemons eine konsistente [SQLite-Sicherung](https://www.sqlite.org/backup.html) samt referenzierten Dateien erstellen und prüfen. Unveränderliche Dateien können über ein geschütztes Verzeichnis mit Prüfsummen referenziert bleiben. Bis zum Abschluss keine Bereinigung. Bei zu wenig Platz oder defekter Sicherung bleibt die alte Version aktiv.
4. **Probestart.** Der neue Daemon migriert, öffnet Speicher und lokale Schnittstelle und meldet Bereitschaft. Bis zur dauerhaften Freigabe durch das Startprogramm laufen weder Agenten noch Outbox, Timer oder Schreibbefehle der Clients.
5. **Umschalten.** Das Startprogramm speichert die aktive Version atomar und gibt erst dann Arbeit frei. Bei Fehler oder Zeitüberschreitung davor den Kandidaten stoppen, Sicherung wiederherstellen und alte Version starten. Nach Stromausfall anhand der Vorgangs-ID fortsetzen. Nach Freigabe nie automatisch neue Benutzerdaten mit einer alten Sicherung überschreiben. Die App prüft nach Wiederverbindung tatsächliche Version und Ergebnis.
6. **Mehrere Rechner.** Vor jedem Schritt die gemeinsame Protokollmenge prüfen. Offline-Rechner bleiben ausstehend. Bei übersprungenen Versionen zuerst das Aktualisierungsprogramm oder eine getestete Zwischenversion einsetzen. Teilfehler pro Rechner melden. Ein defekter Server blockiert keine unabhängigen Updates.

**Anbieter.** Während einer aktiven Sitzung die CLI unangetastet lassen. Im Leerlauf zugehörige Hintergrundprozesse geordnet beenden. Vorherigen Stand erfassen, danach Pfad, Version, Protokoll und Fähigkeiten prüfen. Auch externe Versionswechsel beim nächsten Start erkennen. Bei Fehler nur die betroffene Integration anhalten. Falls der Installer eine gezielte Rückkehr unterstützt, diese anbieten, sonst den geprüften manuellen Weg zeigen. Betrieb ohne Netz nutzt den letzten funktionierenden Stand.

**Release.** Tags `v*` bauen Windows x64 (Setup) und Linux x64 (AppImage und `.deb`), dazu Daemon und CLI einzeln für Server. Eine Probe durchläuft dieselben Prüfungen ohne Veröffentlichung. Erst die signierten Artefakte und `SHA256SUMS` als GitHub-Release bereitstellen und prüfen, dann den Kanal auf diese Version schalten. Für zurückgezogene Versionen den Kanal sperren und eine korrigierte Version bereitstellen.

### 7.12 Speicherplatz

Jeder Worktree behält seinen eigenen, normalen Build-Ordner. Crucible begrenzt weder Anzahl noch Größe und greift nicht in den Build ein. Die Speicherseite unterscheidet gefundene Verzeichnisse von solchen, die Crucible sicher bereinigen kann.

**Anlass:** Am 14.12.2026 lagen auf dem Entwicklungsrechner 666 GB in 18 Rust-Build-Ordnern, bis 142 GB in einem einzigen. Cargo räumt alte Zwischenstände dort nicht auf, und niemand hat es angezeigt.

#### Einstellungen → Speicher

| Bereich | Was dort steht |
|---|---|
| **Projekte** | jeder Projektordner mit seinen Build-Ordnern und Paketen |
| **Worktrees** | alle Worktrees aller Projekte, mit Thread und dessen Zustand |
| **Build-Ordner** | alle gefundenen Build-Ordner in einer Liste, größte zuerst. Auch zusätzliche, etwa durch `--target-dir` |
| **App-Daten** | Worktrees, Ordner ohne Projekt, Datenbank, Anhänge, Werkzeugausgaben, Logs, Browser, alte Versionen und Sicherungen |
| **Checkpoints** | Anzahl, Alter und geschätzter Platz je Repo, angeheftete Stände und verwaiste Referenzen |
| **Verwaist** | Worktrees und Ordner in den App-Daten, zu denen es keinen Thread mehr gibt |

- Übersicht nach Rechner und Laufwerk. Belegten und voraussichtlich freigebbaren Platz getrennt anzeigen. Überlappende Pfade, Hardlinks und gemeinsam genutzte Git-Objekte nicht mehrfach addieren. Wo die Freigabe unsicher ist, eine Schätzung oder „unbekannt“ anzeigen.
- Jede Zeile zeigt Größe, Pfad und letzte Nutzung. Sortieren und nach Projekt filtern geht.
- Gemessen wird im Hintergrund mit niedriger Priorität: beim Öffnen der Seite, nach Builds und einmal am Tag. Bis dahin steht der letzte Wert mit Uhrzeit da.
- Hinweis, wenn ein Projekt über 50 GB Build-Daten hat oder auf dem Laufwerk weniger als 50 GB frei sind. Beide Werte sind einstellbar. Der Hinweis führt zur Seite und hält nichts an.

#### Löschen von Hand

- Einzeln, mehrere markiert oder „Alle Build-Ordner erledigter Threads“. Vorschau mit Pfad, Nutzern, geschätztem Gewinn und Ausschlussgründen. Externe und geteilte Ziele nur nach Einzelprüfung durch den Benutzer.
- **Build-Ordner und Pakete:** Code und Worktree bleiben. Der nächste Build dauert einmal länger.
- **Worktree:** Es gilt die Regel aus Abschnitt 10. Mit ungesicherten Änderungen fragt Crucible und zeigt, was verloren ginge. Der Branch bleibt.
- **App-Daten:** Logs, alte Versionen und Werkzeugausgaben sind löschbar. Datenbank und Einstellungen werden nur angezeigt.
- **Projektordner** selbst löscht diese Seite nie, nur die Build-Ordner darin.
- Vor jeder Löschung die Regeln unten anwenden. Bei laufendem Build, Agenten oder Programm aus dem Ordner überspringen und Grund anzeigen.
- Agenten können über `storage_status` nachsehen und über `storage_clean` den Build-Ordner ihres eigenen Worktrees löschen. Dasselbe geht mit `crucible storage` im Terminal.

#### Automatisch nach dem Erledigen

1. Ein Thread wird erledigt, von Hand oder von selbst (7.1). Damit ist er inaktiv.
2. Nach **3 Tagen** werden ausschließlich nachweislich entbehrliche Build-Ordner und Pakete im von Crucible verwalteten Worktree zur Bereinigung fällig.
3. Schreibst du vorher wieder in den Thread, ist er aktiv und die Frist beginnt beim nächsten Erledigen neu. Schreibst du später, baut er einmal neu.

- Standardmäßig an, Frist änderbar, pro Projekt abschaltbar.
- Nutzen mehrere Threads denselben Worktree, müssen alle erledigt sein.
- Arbeitet der Thread direkt im Projektordner, löscht die Automatik dort nichts. Den Ordner nutzt du auch selbst.
- Zusätzlich einschaltbar: den ganzen Worktree entfernen, wenn nichts Ungesichertes darin liegt. Auch ignorierte Dateien wie `.env` zählen als ungesichert. Öffnest du den Thread wieder, wird der Worktree aus dem Branch neu angelegt.
- Die Seite zeigt, was zuletzt automatisch gelöscht, behalten oder übersprungen wurde und warum.

#### Was als Build-Ordner gilt

- Fund und Löschfreigabe trennen. [`CACHEDIR.TAG`](https://bford.info/cachedir/) kennzeichnet allgemein Caches. Cargo braucht zusätzlich die Zuordnung zum tatsächlichen Build-Ziel und passende Artefakte. Bei `node_modules` Installationsmetadaten und Lockdatei prüfen. Der Name allein berechtigt nie zur Löschung.
- Automatisch nur exklusive, reproduzierbare Verzeichnisse innerhalb eines verwalteten Worktrees bereinigen. Bei unklarer Herkunft, lokalen Paketänderungen, versionierten Inhalten, privaten Dateien, fremden Unterverzeichnissen, geteilten Zielen oder unsicherer Nutzung überspringen. Git-Ignorieren allein genügt nie. Bei unbekannter Reproduzierbarkeit nur manuell anbieten.
- Direkt vor dem Löschen unter einer gemeinsamen Sperre für Start und Bereinigung Frist, Threadzustände, aktuelle Nutzer, Dateisystemidentität und Zugehörigkeit erneut prüfen. Verknüpfungen, Junctions und Mount-Grenzen nie durchlaufen. Kann der Pfad nicht sicher gebunden werden, abbrechen. Bei Wiederholung alle Prüfungen erneut ausführen. Für App, CLI, `storage_clean` und `xtask` gilt dieselbe Prüflogik.

#### Crucibles eigene Daten

- Verwaiste Worktree-Einträge erst bei erreichbarem Laufwerk prüfen. Gesperrte, fremde oder vorübergehend fehlende Worktrees erhalten. Kein pauschales `prune` über fremde Einträge.
- Checkpoints nach einstellbarer Frist bereinigen. Anfangsstand aktiver Threads, angeheftete Stände und laufende Wiederherstellungen schützen. Nur eigene Referenzen entfernen, die Freigabe der Git-Objekte Git überlassen und interne Referenzen lokal halten. Crucible pusht ausschließlich explizit gewählte Branches.
- Logs und Werkzeugausgaben haben eine Obergrenze. Nur unreferenzierte Anhänge nach Schonfrist löschen. Entwürfe bis zum Senden oder Verwerfen behalten, Terminalverlauf bis zum Sitzungsende. Vorige Version und letzte intakte Sicherung erst nach erfolgreicher Aktivierung ablösen.

#### Im Crucible-Repo selbst

Crucible wird gebaut, bevor es sich selbst verwalten kann. Ab dem ersten Workspace-Commit sind diese Hilfen vorgesehen.

- `cargo xtask platz` zeigt die Build-Ordner aller Worktrees des Repos mit Größe, `cargo xtask platz --loeschen` räumt sie weg.
- Knappe Debugdaten im Entwicklungsprofil (`debug = "line-tables-only"`), für Abhängigkeiten keine. In einem Mini-Versuch sparte die erste Einstellung allein etwa 30 %.

**Verworfen:** ein gemeinsamer Build-Ordner für mehrere Worktrees. Im Versuch mit Cargo 1.99 lieferte er dem zweiten Worktree ohne Warnung das Programm des ersten. Auch eine feste Zahl von Build-Ordnern mit Warteschlange ist verworfen, weil sie große Projekte ausbremst.

---

## 8. Oberfläche

Aufbau mit einer Seitenleiste links, in der die Projekte als Ordner mit ihren Threads stehen, der Unterhaltung in der Mitte und der Arbeitsfläche rechts. Die Seitenleiste lässt sich ausblenden. Die Gestaltung ist nativ, ruhig und dicht, aber nicht flach: Was sich drücken lässt, darf sich abheben.

Farben, Schriften, Maße und Glas stehen in [0001](entscheidungen/0001-design.md), die einzelnen Ansichten in [0002](entscheidungen/0002-ansichten.md), neuere Änderungen daran in [0004](entscheidungen/0004-tiefe-und-farbe.md), die Leiste und die Tiefe in [0005](entscheidungen/0005-projekt-leiste.md), die Nutzung in [0006](entscheidungen/0006-nutzung.md), die Einstellungen in [0007](entscheidungen/0007-einstellungen.md). Bei Widersprüchen gelten diese Dokumente, das neueste zuerst.

```text
┌────┬──────────────┬───────────────────────────────┬──────────────────────────┐
│ ◉  │ Projekt A  ＋ │ Titel         Branch  Rechner │ Diff │ PR │ Browser │ +   │
│ ── │ Suche        ├───────────────────────────────┤                          │
│ A ●│              │                               │                          │
│ B  │ ● Thread 1   │   Unterhaltung                │   Arbeitsfläche          │
│ C  │ ◐ Thread 2   │   Werkzeuge eingeklappt       │   (teilbar, abtrennbar)  │
│ ＋ │ ○ Thread 3   │                               │                          │
│    │              │                               │                          │
│    │              ├───────────────────────────────┤                          │
│    │              │ Eingabe                       │                          │
│ ▦  │ Issues · PRs │ Modell · Aufwand · Rechte     ├──────────────────────────┤
│ ◔  │ Zurückgest.  │ Arbeiten auf                  │ Terminal                 │
│ ⚙  │ Erledigt     │                               │                          │
└────┴──────────────┴───────────────────────────────┴──────────────────────────┘
```

Links oben steht das Zeichen von Crucible und führt zu allen Projekten. Links unten stehen laufende Arbeit, Nutzung, Maschinen und die Einstellungen.

Knöpfe, Schalter und der gewählte Reiter stehen erhaben da: ein leichter Verlauf von oben nach unten, eine Kante, die oben heller und unten dunkler ist, und ein kurzer Schatten. Die Hauptaktion trägt dasselbe in ihrer eigenen Farbe. Knöpfe nur mit Symbol bleiben ohne Fläche, bis man auf sie zeigt. Öffnen sie etwas, stehen sie erhaben da, solange es offen ist. Im Kontrast-Theme des Systems ist alles flach. Einzelheiten stehen in [0009](entscheidungen/0009-vorbilder.md).

- **Farbe** nur für Zustände: Bernstein heißt „du bist dran“, Rot heißt Fehler, immer mit Symbol oder Text. Die Hauptaktion hebt sich durch Helligkeit ab. Alles andere bleibt neutral. Durchscheinend ist nur der Rahmen.
- **Vermeiden:** bunte Statistik-Karten, Ringanzeigen, Verläufe als reine Dekoration, Status-Pillen überall.
- **Diagramme** schlicht: dünne Linien, feines Raster, kleine Beschriftung.
- Befehlspalette mit Strg+K, alles per Tastatur, Kürzel änderbar.
- Hell und dunkel, Schriftgröße, reduzierte Bewegung.
- Deutsch und Englisch von Anfang an über Textschlüssel. Die Sprache folgt dem System und lässt sich in den Einstellungen festlegen.
- Werkzeugaufrufe sind zusammengefasst und lassen sich aufklappen.
- Normale Eingaben bleiben als Entwurf erhalten, auch nach einem Absturz. Geheimnisfelder sind davon ausgenommen.

Layout, Tastaturfokus, Barrierefreiheit, Textauswahl, Skalierung, Übersetzungen und virtualisierte Listen entstehen ab Phase 1A in `ui/kit`. Die Gestaltungswerte stehen in `ui/theme`.

---

## 9. Ausbaubarkeit

| Erweiterung | Was dafür nötig ist |
|---|---|
| neuer Agent mit ACP | Startbefehl und bestandene Vertragstests für die angebotenen Fähigkeiten |
| neuer Agent mit eigenem Protokoll | Crate, das `Provider` erfüllt |
| neuer Git-Hoster | Crate, das `Forge` erfüllt |
| neues Agenten-Werkzeug | Funktion im Daemon, Eintrag im Werkzeugverzeichnis |
| neuer Bereich in der App | Crate unter `ui/features`, Eintrag bei den Panels |
| neue Team-Vorlage oder Modellklasse | Eintrag in den Einstellungen |
| Aufräumen für eine weitere Sprache | Erkennung, Nachweis der sicheren Zuordnung und Tests mit schützenswerten Dateien |
| neuer Worker | Programm, das den Vertrag aus Abschnitt 5 erfüllt |
| anderer Client, etwa Handy | spricht dasselbe Protokoll |

- Schnittstellen entstehen mit dem zweiten Verwender. Für Anbieter gibt es drei von Anfang an, für Hoster erst einen. Dort bleibt sie klein.
- Plugins für Dritte kommen erst nach 1.0, wenn die inneren Grenzen gehalten haben.
- Größere Entscheidungen stehen kurz unter `docs/entscheidungen/` mit Frage, Entscheidung und Grund.

### Abhängigkeiten

**Ziel.** Für eine Aktualisierung gibt es je Komponente eine maßgebliche Versionsangabe und einen wiederholbaren Prüfweg. `Cargo.lock` hält die konkrete Auflösung fest. Niemand muss Versionsnummern in Adaptern, Skripten und CI-Jobs zusammensuchen.

| Was | Maßgebliche Stelle | Aktualisierung |
|---|---|---|
| Rust, rustfmt und Clippy | `rust-toolchain.toml` mit exakter Version und Komponenten | eigener PR mit Builds auf Windows und Linux |
| Rust-Bibliotheken | `[workspace.dependencies]` in der zentralen `Cargo.toml`, Mitglieder erben mit `workspace = true` | kompatible Versionen bevorzugt über die gemeinsame, eingecheckte `Cargo.lock` aktualisieren. Nur benötigte Features je Crate aktivieren |
| Rune und weitere Git-Abhängigkeiten | vollständige Commit-ID im Workspace, alle zugehörigen Crates auf demselben Stand | Rune alle zwei Wochen als eigener Vorschlag, UI- und Eingabetests auf beiden Systemen. Kein Rune-Import in Daemon, CLI oder deren Abhängigkeiten |
| Ghostty, Zig, Chromium, optionale Compiler und CI-Werkzeuge außerhalb von Cargo | `tools/versions.toml` mit Quelle, exaktem Stand, Zielplattform und Prüfsumme je Artefakt | zusammengehörige Versionen wie Ghostty und Zig gemeinsam testen. Skripte und Paketierung lesen denselben Eintrag. Geprüfte Downloads nach Hash cachen |
| GitHub Actions | vollständige Commit-SHA in den Workflows, zugehörige Release-Version als Kommentar | eigene Gruppe. Leserechte als Standard, Signatur und Veröffentlichung nur im getrennten Release-Job |
| Übernommene Quellen | Herkunft, Commit, lokale Abweichungen und Tests in der Übernahmeliste | Änderungen der Quelle gezielt vergleichen. Wiederverwendbare Bibliotheken mit stabiler Schnittstelle als reguläre Abhängigkeit bevorzugen |

#### Pflegeablauf

- **Vorschläge.** Ab Phase 1A ein gemeinsamer [Renovate-Regelsatz](https://docs.renovatebot.com/modules/manager/) für Cargo, Rust-Toolchain und GitHub Actions. Wöchentlich kompatible Änderungen nach Funktionsbereich bündeln. Einmal im Monat einen getrennten Vorschlag zur [Lockdatei-Pflege](https://docs.renovatebot.com/modules/manager/cargo/) einschließlich indirekter Abhängigkeiten prüfen. Major-Sprünge, Toolchain, Rune, Datenbank-, Protokoll- und native Komponenten getrennt prüfen. Keine automatische Übernahme. Änderungen an gemeinsam genutzten Schnittstellen erhalten einen eigenen Migrationstest. Sicherheitsmeldungen unabhängig vom Wochenrhythmus bearbeiten.
- **Abdeckung.** In einem Probelauf prüfen, welche Git-Pins und externen Werkzeuge Renovate tatsächlich erkennt. Für übrige Quellen liest `cargo xtask deps check` dieselbe Versionsliste und meldet verfügbare oder nicht prüfbare Updates. Prüfsummen nur aus überprüfter Herkunft erneuern. Keine zweite Automatik mit konkurrierenden PRs.
- **Einzelupdate.** Für ein kompatibles Einzelupdate im Workspace `cargo update -p <Paket>` verwenden, für eine bestimmte Version zusätzlich `--precise <Version>`. Bei geändertem Versionsbereich zuerst das zentrale Manifest anpassen. Für externe Binärpakete nur den betroffenen Eintrag in `tools/versions.toml` samt verifizierten Prüfsummen anpassen. Nur beabsichtigte Änderungen an Manifesten und Lockdatei gemeinsam übernehmen. Keine ungezielten Komplettupdates im Feature-PR.
- **Prüfen.** `cargo xtask deps verify` prüft lokal ohne Versionswechsel zentrale Angaben, widersprüchliche Pins, Artefakt-Hashes und Build-Grenzen. CI nutzt dieselben Prüfungen, `cargo fmt --all -- --check`, Clippy, Tests und Builds mit `--locked`. Client und Server zusätzlich getrennt bauen. Bei geänderten nativen Komponenten einmal ohne Cache bauen. Der Server-Build benötigt keine UI-Bibliothek und kein Chromium. Falls der VT-Kern im Daemon läuft, dessen native Bauvoraussetzungen für Server ausdrücklich mitprüfen.
- **Risiken.** `cargo deny check` prüft Quellen, Lizenzen, Mehrfachversionen und RustSec-Meldungen bei Änderungen und täglich. Ausnahmen haben Begründung und Ablaufdatum. Externe Binärdateien und kopierte Quellen separat auf Herstellerhinweise prüfen. Ein Release enthält die verwendeten Versionen und Lizenzhinweise. Ein fehlerhaftes Update vor Auslieferung durch Rücknahme des ganzen Update-PRs samt Lockdatei zurücksetzen, danach gilt 7.11.

Grundlagen sind [Cargo Workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), [gezielte Cargo-Updates](https://doc.rust-lang.org/cargo/commands/cargo-update.html), [Renovate für Cargo](https://docs.renovatebot.com/modules/manager/cargo/), [RustSec](https://rustsec.org/) und [GitHub Actions](https://docs.github.com/en/actions/reference/security/secure-use).

### Vergleich mit anderen Projekten

| Geprüfte Praxis | Entscheidung für Crucible |
|---|---|
| T3 Code, [Befehle und Checkpoints](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/01_architecture.md) und [Schutz geteilter Ordner](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/apps/server/src/orchestration-v2/CheckpointRestoreSafety.ts) | Quittungen zusammen mit Änderungen speichern, Wiederherstellung nur im isolierten Ordner (4 und 7.2) |
| T3 Code, [Server-Updates](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/07_server-updates.md) und [Anbieter](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/03_providers.md) | Stabiles Startprogramm, Probestart ohne externe Aktionen, passive Erkennung und eindeutige Installer-Zuordnung (6.2 und 7.11) |
| OpenCode, [ACP-Vertrag](https://opencode.ai/docs/cli/acp/) | Rechte je Prozess isolieren und Nutzungswerte je Ereignistyp auswerten (6.1 und 7.5) |
| Zed, [Worktree Trust](https://zed.dev/docs/worktree-trust), [Workspace](https://github.com/zed-industries/zed/blob/main/Cargo.toml) und [Toolchain](https://github.com/zed-industries/zed/blob/main/rust-toolchain.toml) | Vertrauen pro Arbeitsordner, gemeinsame Abhängigkeiten und feste Rust-Version (9 und 10) |

---

## 10. Sicherheit

- Neue Arbeitsordner beginnen eingeschränkt. Vertrauen gilt pro Umgebung und konkretem Ordner, ist widerrufbar und wird bei Austausch des Ordners erneut geprüft. Erst danach projektgesteuerte Aktionen, Hooks oder MCP-Server zulassen. Kann eine CLI das beim Start nicht gewährleisten, ihren Start bis zur Freigabe zurückstellen.
- Der Daemon hört nur auf Pipe oder Socket des Benutzers und authentifiziert App, CLI und MCP mit eigenen Sitzungsrechten. Benutzerbestätigungen brauchen einen dafür autorisierten Kanal. Der Daemon prüft für jede Aktion die Schnittmenge aus Auftraggeber, Elternrechten, Sitzungsmodus, Projekt und Ziel. Das gilt auch für Prüfkommandos, delegierte Arbeit und gespeicherte Aktionen.
- Geheimnisanfragen erlauben nur kurzlebige Verweise. Werte direkt über einen geschützten Eingabekanal an die vorgesehene Verwendung übergeben. Weder Klartext noch wiederverwendbare Zugänge in Antworten, Ereignissen, Entwürfen, Outbox oder Diagnoseprotokollen speichern. Für dauerhafte Werte den Systemschlüsselspeicher verwenden. Fremde Ausgaben, Anhänge, Bildschirmbilder und Terminaldaten können sensible Inhalte enthalten. Vor Weitergabe Vorschau und Auswahl anbieten.
- Hostschlüssel werden nie ungefragt akzeptiert.
- MCP-Token an Thread, Sitzung, Generation und erlaubte Gruppen binden, bei Widerruf oder Sitzungsende ungültig machen. Ein Agent darf keine Benutzerfreigabe erteilen. Bei fehlender Isolation die Funktion nicht anbieten.
- Inhalte aus Issues, PRs, Webseiten, Logs und von anderen Agenten gelten als fremde Daten und werden den Agenten so gekennzeichnet.
- Immer mit Rückfrage an dich, unabhängig von der Freigabestufe, sofern über Crucible-Werkzeuge ausgelöst: PR mergen, VM oder Snapshot löschen, Server herunterfahren. Pro Projekt oder Maschine abschaltbar.
- Worktrees werden nur gelöscht, wenn nichts Ungesichertes darin liegt. Sonst fragt Crucible und zeigt, was verloren ginge.
- Im vollen Zugriff kann ein Agent über seine eigene Shell alles, was dein Benutzer kann. Crucible-Regeln begrenzen nur Crucible-Werkzeuge. Das sagt die Oberfläche auch so.

---

## 11. Phasen

Reihenfolge nach Nutzen: erst ein vollständiger kleiner Weg, dann Breite. Größe: **S** klein, **M** mittel, **L** groß, relativ zueinander.

| Phase | Inhalt | Größe | Hängt ab von |
|---|---|---|---|
| 0 | Grundsatzprüfungen, weitere Spikes nach Bedarf vor der jeweiligen Phase | M | keine |
| 1A | Workspace, Daemon, Protokoll und Abhängigkeiten | M | 0 |
| 1B | erster echter Turn | S | 1A |
| 1C | Installation, Updates und Wiederherstellung | L | 1B |
| 2 | Ein Agent von Anfang bis Ende | L | 1C |
| 3 | Drei Anbieter, viele Threads, Projekte und Live-Nutzung | L | 2 |
| 4 | Terminal, Diffs, Commit | L | 2 |
| 5 | MCP, Subagenten, Agent zu Agent, Team | L | 3, 4 und M1 |
| 6 | Issues und Pull Requests | L | 3, 4 und M1 |
| 7 | Nutzung und Anbieter-Updates | M | 3 und M1 |
| 8 | Linux-Server als Umgebung | L | 1C, 3, 5 |
| 9 | VMs und Bildschirm | L | 8 |
| 10 | Lokale Modelle und GPU-Zuordnung | L | 8, für VM-Wechsel auch 9 |
| 11 | Browser | L | 5, für Serverbetrieb auch 8 |
| 12 | Gestaltung und 1.0 | M | alle |

Die Tabelle nennt Voraussetzungen für den Abschluss. 3 und 4 können parallel laufen, nach M1 auch 5, 6 und 7. Nach Phase 8 können VMs, Modelle und Browser parallel entwickelt werden. Blood bleibt ein eigener Versuch ohne Abhängigkeit für die Auslieferung.

### Meilensteine

- **M1 nach 3 und 4** erfordert fünf echte Arbeitstage an einem Projekt mit Agent, Terminal, Diff und Push. Nötige Wechsel zur bisherigen Anwendung mit Grund erfassen und wiederkehrende Blocker beheben.
- **M2 nach 5 und 6** bedeutet, dass Crucible mit den eigenen Teams und dem eigenen PR-Ablauf weitergebaut wird.
- **M3 nach 8, 9 und 10** deckt Server, VMs und Modelle ab.
- **1.0, nach Phase 12.**

Jeder Meilenstein liefert eine installierbare und aktualisierbare Zwischenversion. Erst wenn M1 im Alltag funktioniert, beginnt Phase 5, 6 oder 7.

### Phase 0: Prüfungen

| Spike | Frage | Ergebnis |
|---|---|---|
| **S1 Blood** | Nach dem Compiler-Release die Tabelle aus Abschnitt 5 prüfen | optionale Stufe, bis dahin Rust |
| **S2 Rune** | Fenster mit Seitenleiste, 10.000 Elementen Verlauf, Eingabefeld, Terminal. Bauzeit, Scrollen, Umlaute, hohe DPI, Screenreader | weiter oder Grenzen notieren |
| **S3 OpenCode** | Zwei ACP-Sitzungen im selben Ordner mit verschiedenen Rechten, Abbruch, MCP, Modellwahl, Warteschlange, Kinder und erneutes Laden testen | belegte Fähigkeiten vor Phase 3 |
| **S4 Browser** | Verzögerung und Schärfe von CDP-Bildern in Rune | gestreamt oder eingebettet |
| **S5 Übernahme** | Alte Crates getrennt bauen, Abhängigkeiten, Lizenzen und tatsächlichen Aufwand prüfen | Übernahmeliste je Baustein vor dessen Einsatz |
| **S6 Claude und Advisor** | `claude -p`, `stream-json`, Freigaben und Wiederaufnahme vor 1B prüfen. Vor Phase 5 Advisor, Nutzungsdaten und „Nur lesen“ je Anbieter testen | geprüfte Adapterwege |
| **S7 Wiederanlauf** | Absturz vor und nach einer externen Wirkung, geteilte Prozesse, Checkpoint mit manuellen Änderungen | Zustände und Testfälle vor 1A |
| **S8 Updates** | Erkennung eines Cargo-Updates und eines Git-Pins im Test-Workspace prüfen. Umgang mit nativen Paketen, Lizenzhinweisen und Installationswegen einschließlich [Claude Code](https://code.claude.com/docs/en/legal-and-compliance) prüfen | Zuständigkeiten vor 1A, Updateprobe in 1C |
| **S9 Maschinen** | Weiterbetrieb nach SSH-Abmeldung, Gast-Daemon und GPU-Wechsel auf Zielhardware prüfen | Server- und Gastbetrieb vor 8, GPU-Fähigkeiten vor 9 |

Für S2 zunächst das UI-Grundgerüst prüfen, für S5 zunächst den Daemon und das Protokoll. Weitere Prüfungen vor dem jeweiligen Einsatz abschließen. S4 entscheidet vor Phase 11 über die Browserintegration.

**Abschluss von Phase 0.** Die Entscheidungen aus S2 und S5 für das Fundament, das Wiederanlaufmodell aus S7 und die Zuständigkeiten aus S8 sind dokumentiert. Für jede offene Frage sind ein Prüfzeitpunkt und ein Ausweichweg festgelegt.

### Phase 1A – Fundament

- Workspace, zentrale Versionspflege, Renovate-Probelauf, Formatierung, Clippy und CI für Windows und Linux. Eigene Autorenangaben, persönliche Daten und Drittanbieterhinweise prüfen.
- Für das eigene Repo nach 7.12: `cargo xtask platz` und knappe Debugdaten.
- `proto`, `client`, `store`, `core` mit Umgebung, Rechtemodell, Thread, Befehlsquittung, Wiederanlauf und simulierten Wirkungen.
- Daemon: Start durch die App, nur eine Instanz pro Datenordner, sauberer Stopp, Logs.
- App-Gerüst mit Rune, Fokus, Tastatur, Übersetzungen, Layout und virtueller Liste. CLI mit `status` und `logs`.

**Abnahme.** Nach einer Verbindungsunterbrechung wird ein Testbefehl nur einmal verarbeitet. Ein gezieltes Paketupdate, eine indirekte Aktualisierung der Lockdatei und die Rücknahme bestehen die Prüfungen aus Abschnitt 9. Für jede Versionsquelle steht fest, ob Renovate oder der ergänzende Prüfbefehl sie abdeckt. Der Daemon lässt sich unabhängig von der Oberfläche bauen.

### Phase 1B – Erster echter Turn

- Minimaler Claude-Adapter im ausdrücklich gewählten Testordner. Text senden, Ausgabe sehen, Freigabe beantworten und stoppen. Noch nicht verfügbare Funktionen bleiben deaktiviert.

**Abnahme.** Eine echte Anfrage durchläuft App, Daemon und Anbieter. Beim Schließen der App läuft der Turn weiter. Nach dem Öffnen sind Ausgabe und offene Rückfragen genau einmal sichtbar.

### Phase 1C – Installation und Updates

- Setup für Windows, AppImage und `.deb` für Linux, Startprogramm und signierte Updates nach 7.11. Paketverwaltete Installationen über ihren Paketmanager prüfen. Release-Pipeline ohne Veröffentlichung durchspielen.

**Abnahme.** Unter Windows und Linux eine installierte Version aktualisieren. Eine defekte Migration und einen abgebrochenen Probestart simulieren. Die alte Version kommt mit intakten Daten zurück. Vor Aktivierung lief keine externe Wirkung. App und CLI erkennen den tatsächlichen Stand nach der Wiederverbindung.

### Phase 2: Ein Agent von Anfang bis Ende

- Claude-Adapter aus 1B um das vollständige Ereignismodell erweitern.
- Projekt öffnen, Thread starten, wahlweise im Worktree. Einrichtung des Worktrees nach 7.1.
- Verlauf live, Eingabe mit Dateien und Bildern, Einreihen, Steuern, Stopp.
- Freigaben und Rückfragen, Modell und Aufwand.
- Ausgangsstand und Checkpoints pro Turn nach 7.2, einschließlich Fehler und Abbruch.
- Einstellungsseite „Speicher“ mit Größen und Löschen von Hand (7.12), zusammen mit den ersten Worktrees.

**Abnahme.** Eine echte Aufgabe übersteht das Schließen der App. Nach einem CLI-Absturz zeigt Crucible den unterbrochenen Turn und setzt nach Abgleich auf Wunsch fort. Ein eigener Rust-Build-Ordner wird korrekt gemessen und sicher entfernt. Beim nächsten Build entsteht er neu.

### Phase 3: Drei Anbieter, viele Threads

- Codex und OpenCode, mehrere Konten.
- Seitenleiste mit Projekten, Sortieren, Suche, Zurückstellen, Erledigen, Archiv.
- Freigabestufen, gesammelte offene Fragen, Benachrichtigungen des Systems.
- Anbieterseite mit Version, Anmeldung, Modellen und Kompatibilitätskatalog. Live-Nutzungswerte nach Rolle, Konto und Sitzung für Phase 5 sammeln.
- Erledigen von Hand und von selbst, Hinweis bei wenig Platz und Aufräumen 3 Tage nach dem Erledigen (7.12).

**Abnahme.** Acht Threads mit drei Anbietern laufen flüssig. Der Abbruch eines Codex-Turns lässt die anderen weiterarbeiten. Getrennte Konten und gleichzeitige ACP-Sitzungen behalten ihre Rechte. Die Oberfläche enthält keine Abfrage nach einem Anbieternamen.

### Phase 4: Terminal, Diffs, Commit

- Terminal nach 7.6, Diffs nach 7.2, Dateiansicht, Commit und Push, Zurücksetzen auf Checkpoint.

**Abnahme.** Eine Aufgabe vom Auftrag bis zum gepushten Branch ohne anderes Programm bearbeiten. Ein Diff mit 20.000 Zeilen scrollt flüssig. Ein Zurücksetzen stellt Dateien und Gespräch konsistent wieder her und schützt fremde Änderungen. Anschließend M1 zusammen mit Phase 3 prüfen.

### Phase 5: MCP, Subagenten, Nachrichten, Team

- `crucible-mcp`, Werkzeugverzeichnis, Rechte je Gruppe.
- Subagenten und Nachrichten nach 6.5 und 6.6.
- Verwaltung fremder MCP-Server, Karte für Geheimnisse.
- Prüfung durch andere Modelle nach 7.2, auf Grundlage der Subagenten.
- Team nach 6.8 mit eigenem Advisor, optionalem nativem Weg nach S6, geprüften Aufgaben, Modellklassen, Vorlagen, Teamübersicht in den Infos zum Thread und Budget auf Basis der Live-Nutzung aus Phase 3.

**Abnahme.** Ein Claude-Thread gibt eine Aufgabe an Codex in einem eigenen Worktree, beantwortet eine Rückfrage und übernimmt das Ergebnis. Eine absichtliche Endlosschleife hält von selbst an. Ein Team erledigt drei unabhängige Teile mit den verfügbaren Konten und prüft das kombinierte Ergebnis. Ein eingeschränkter Arbeiter kann über einen Prüfbefehl keine zusätzlichen Rechte erhalten.

**Messung.** Zehn echte Aufgaben als Pilot jeweils mit mittlerem und starkem Einzelmodell, mit Advisor und im Team vergleichen. Gleicher Ausgangsstand, unabhängige Tests und gleiche Aufgabenstellung. Korrektheit, Zeit, Verbrauch, Eingriffe und Nacharbeit messen. Schwankende oder knappe Ergebnisse wiederholen. Die Standardvorlage erst bei belastbarem Ergebnis ändern.

### Phase 6: Issues und Pull Requests

- Umfang nach 7.3 und 7.4, GitHub zuerst.

**Abnahme.** Issue → Agent → PR → roter Check → „Beheben“ → grün → Merge → aufgeräumt. Bei einem neuen Commit zwischen Review und Merge wird erneut geprüft. M2 gemeinsam mit Phase 5 abnehmen.

### Phase 7: Nutzung und Anbieter-Updates

- Live-Werte aus Phase 3 um Historie, Abgleich, Preise und Limitfenster nach 7.5 erweitern. Nutzungs-Scan in Rust oder nach bestandenem S1 in Blood.
- Anbieter-Updates und „Alles aktualisieren“.

**Abnahme.** Die Zahlen für eine Woche stimmen mit einer unabhängigen Nachrechnung überein. Je Anbieter einen unterstützten Updateweg und eine uneindeutige Installation prüfen. Aktive Threads bleiben ungestört. Nach einem externen Update werden die Fähigkeiten neu geprüft.

### Phase 8: Linux-Server

- Umfang nach 7.8 samt Update entfernter Daemons.

**Abnahme.** Server wecken, Thread starten, PC ausschalten und später das Ergebnis sehen. Übergabe vor und nach dem Umschalten unterbrechen. Nach dem Abgleich hat nur ein Daemon Schreibrecht. Einen mehrere Versionen alten Server über SSH aktualisieren.

### Phase 9: VMs

- Umfang nach 7.9.

**Fertig, wenn:** ein Agent mit deiner Erlaubnis eine Windows-VM startet, dort baut, einen Screenshot macht und klickt, und sofort wartet, sobald du die Steuerung übernimmst.

### Phase 10: Lokale Modelle

- Umfang nach 7.10.

**Abnahme.** Modell starten und mit OpenCode verwenden. Einen unterstützten GPU-Wechsel zur VM nach Rückfrage durchführen. Nicht verfügbare Wechsel mit Grund anzeigen.

### Phase 11: Browser

- Umfang nach 7.7.

**Fertig, wenn:** ein Agent eine lokale Web-App startet, sie im Browser prüft, einen Fehler findet und behebt, und das auch auf dem Server funktioniert.

### Phase 12: Gestaltung und 1.0

- Endgültige Gestaltung, Icon, Onboarding, Einstellungen aufräumen, Barrierefreiheit, Übersetzungen, Anleitung.
- Zwei Wochen nur Fehler und Tempo.

**Abnahme.** Die Tabelle „Muss in 1.0“ ist vollständig. Auf frischen Windows- und Linux-Rechnern führt die App durch Installation und Anmeldung. Erforderliche externe Rechte und manuelle Schritte sind vorab sichtbar.

---

## 12. Qualität

### Tests

| Was | Wie |
|---|---|
| `core` | Zustandsautomaten mit erzeugten Ereignisfolgen |
| Anbieter | aufgezeichnete Protokolle der echten CLIs, je Version, ohne Netz |
| Protokoll | alte App gegen neuen Daemon und umgekehrt |
| Datenbank | Migration von jeder veröffentlichten Version |
| Git | echte Repos in Temp-Ordnern |
| Aufräumen | Ordner mit `.env`, ungesicherten Änderungen, Verknüpfungen und laufendem Build: nichts davon darf verschwinden |
| Oberfläche | Rune ohne Fenster: Elementbaum prüfen, Bilder für wenige Kernansichten |
| Wiederanlauf | Verbindung nach Commit trennen, Prozess nach externer Wirkung beenden. Kein doppelter Start, Kommentar oder Commit. Unklarer Ausgang bleibt sichtbar |
| Rechte | Kontowechsel, zwei ACP-Sitzungen im gleichen Ordner, eingeschränkter Advisor, abgelehnte Prüfbefehle, widerrufene Token und Stromausfall bei Freigabe |
| Checkpoints | Index, unversionierte Datei, manuelle Änderung, geteilter Ordner, fehlende Gesprächsrücknahme und Abbruch während der Wiederherstellung |
| Speicher | Reaktivierung beim Löschen, ausgetauschtes Verzeichnis, gemeinsam genutztes Ziel, unzugängliches Laufwerk, Hardlinks und Wiederherstellung in ein leeres Profil und Erkennung einer beschädigten Sicherung |
| Teams | verspätete Antwort nach Stopp, gleichzeitige Budgetreservierungen, fehlende Verbrauchswerte und Integration einzeln erfolgreicher Änderungen |
| Updates | echte Aktualisierung und Rückkehr in CI, volle Platte, ungültige Signatur, unterbrochener Download, gesperrte Datei, Schlüsselwechsel, alte Server und Fehler vor und nach Aktivierung |
| Abhängigkeiten | gezieltes Update und Rücknahme, unveränderte Lockdatei im normalen Build, sauberer Build ohne Cache, falscher Hash, separater Server-Build |
| Dauerbetrieb | großer Werkzeugstrom parallel zu Eingaben und Freigaben, SSH-Abbruch, wiederholte Fensterstarts und mehrtägiger Verlauf ohne ungebremstes Speicherwachstum |

Oberflächentests benutzen nie die echte Maus, Tastatur oder den Desktop. Echte CLI-Läufe, die Kontingent kosten, starten nur von Hand.

### Zielwerte

Ziele, erst zum Teil gemessen ([Ergebnisse](messungen.md)). S2 prüft die UI-Werte, ab Phase 1A folgt die Messung der Systemwerte. Pro Lauf Hardware, Betriebssystem, Skalierung, Datenmenge und Build-Profil festhalten. Kaltstart mit gestopptem und Warmstart mit laufendem Daemon getrennt messen. Start endet beim ersten bedienbaren Eingabefeld. Zeitziele beziehen sich auf das 95. Perzentil, zusätzlich das 99. ausweisen. Speicher je Prozess und für den gesamten Prozessbaum getrennt erfassen.

| Messwert | Ziel |
|---|---|
| App-Start bis benutzbar | unter 500 ms |
| Tastendruck bis sichtbar | unter 16 ms |
| Thread-Wechsel | unter 50 ms |
| Daemon im Leerlauf | unter 50 MB |
| App mit 10 Threads | unter 300 MB |
| Leerlauf | keine dauernde GPU-Last |

### Arbeitsweise

- Kurze Branches und ein PR pro Schritt, Squash-Merge.
- Commit- und PR-Titel auf Englisch, ohne Vergleich mit anderen Apps.
- Ein PR ist fertig, wenn: Prüfungen grün, in der App angesehen, lokal und entfernt bedacht, alle Anbieter bedacht, Rückweg vorhanden, Texte übersetzt, Doku stimmt.
- Update-PRs nach Abschnitt 9 enthalten Quelle, Ausgangs- und Zielstand, relevante Änderungen, Testergebnis und Rückweg.

---

## 13. Risiken

| Risiko | Umgang |
|---|---|
| **Neubau verliert sich** in der Breite | feste Reihenfolge, M1 muss wirklich benutzt werden, bevor es weitergeht |
| **Rune ändert sich** oder wird eingestellt | Commit pinnen, Rune nur in `apps/desktop` und `ui/`, Daemon unabhängig |
| **Blood enttäuscht** oder verspätet sich | Prozessgrenze, Rust-Version als Ersatz, kein Meilenstein hängt davon ab |
| **CLI-Protokolle ändern sich** | aufgezeichnete Tests je Version, unbekannte Ereignisse nie als Absturz, Warnung bei ungeprüfter Version |
| **Anbieter ändern Regeln** für die Nutzung von Abos in anderen Programmen | Bedingungen und unterstützte Loginwege vor Integration und bei relevanten Änderungen prüfen. Offizielle CLIs unverändert starten, keine Anmeldedaten auslesen |
| **Bauzeiten** durch Rune und viele Crates | Daemon getrennt baubar, schnelle Dev-Profile, gemeinsamer Cache |
| **Agenten treiben Kosten** untereinander | Grenzen für Tiefe, Anzahl und Weitergaben, Pausenschalter |
| **Team kostet mehr, als es spart** | „Allein“ bleibt Standard, Budget pro Team, Messung in Phase 5, Anteil je Rolle sichtbar |
| **Günstige Modelle liefern Unfertiges** | feste Aufträge, Daemon prüft selbst, Hochstufen nach zwei Fehlversuchen |
| **Build-Ordner füllen die Platte** | Größe sichtbar, Hinweis, Löschen mit einem Klick, Automatik bei erledigten Threads |
| **Datenverlust** | geprüfte Sicherungen, Wiederherstellungstest, isolierte Checkpoints und Löschprüfung unmittelbar vor Ausführung |
| **Abhängigkeiten veralten** | zentrale Versionen, planmäßige PRs, tägliche Prüfung auf Sicherheitshinweise, getrennte Tests für native Komponenten |
| **Wiederholte Aktionen oder unzulässige Delegation** | Quittungen, Abgleich externer Wirkungen und Rechteprüfung beim Ausführen |

---

## 14. Offene Entscheidungen

**Entschieden am 12.12.2026**

- **Name:** Crucible bleibt.
- **Repo und Lizenz:** öffentlich, MIT, `Copyright (c) 2026 Moritz Schäfer`. Hinweise aus übernommenem MIT-Code stehen in `THIRD_PARTY_NOTICES.md`.
- **Plattformen:** App und Daemon für Windows und Linux. macOS wird später überlegt, deshalb bleibt plattformabhängiger Code in eigenen Modulen.

- **Logo:** Zeichen „Schmelze“, Schriftzug im Runen-Stil. Dateien liegen unter `design/final/`.

**Entschieden am 14.12.2026**

- **Orchestrierung:** Orchestrator, Advisor und günstige Arbeiter als eingebauter Aufbau, siehe 6.8.
- **Speicherplatz:** keine Begrenzung für Worktrees und Builds. Eine Einstellungsseite zeigt alle Größen und löscht. Automatisch werden Build-Ordner 3 Tage nach dem Erledigen eines Threads gelöscht. Siehe 7.12.

**Planungsstand vom 15.12.2026**

- Die Phasen 1A bis 1C trennen Fundament, ersten Turn und Auslieferung. S1 läuft unabhängig.
- Für Abhängigkeiten ist Renovate mit zentraler Versionspflege vorgesehen. Der Probelauf in S8 entscheidet über die Abdeckung der Git-Pins und externen Werkzeuge.
- Die Dreitagesfrist bleibt bestehen. Automatisches Löschen setzt die eindeutige Zuordnung nach 7.12 voraus.

**Entschieden am 19.12.2026**

- **Gestaltung:** [0001](entscheidungen/0001-design.md) mit Schriften, Farben, Glas und Maßen, [0002](entscheidungen/0002-ansichten.md) mit allen Ansichten. Ersetzt das warme Rot für Hauptaktion und laufende Arbeit.
- **Themes:** fünf mitgelieferte und ein Editor gehören zu 1.0.
- **Ergänzungen zur Bedienung:** Unterthreads in der Seitenleiste, Projektseite, Freigabe am Eingabefeld, Prüfung durch andere Modelle, Einrichtung von Worktrees. Siehe [0002](entscheidungen/0002-ansichten.md). Ein „Immer erlauben“ bleibt ausgeschlossen (6.4).

**Entschieden am 20.12.2026**

- **Seitenleiste:** Die Projekte sind Ordner in der Liste, seit dem 21. Dezember 2026 ohne die Leiste ganz links aus [0005](entscheidungen/0005-projekt-leiste.md). Oben das Zeichen mit Zurück und Vor, darunter Suche, Auswahl der Projekte und neuer Thread, unten Einstellungen, Pull Requests, Issues und Nutzung. Posteingang und Umgebungen stehen dort, sobald es etwas gibt, sonst in der Befehlspalette. Siehe [portierung.md](portierung.md).
- **Wo man ist:** Die Liste folgt dem, was geöffnet wird. Geht man mit der Tastatur zu einem Projekt oder von woanders zu einem Thread, rollt sie dorthin, und was die Zeile verbirgt, klappt auf. Beim Start bleibt zugeklappt, was der Nutzer zugeklappt hat.
- **Tastatur:** Liste der Threads und Seiten der Einstellungen sind für Tab je ein einziger Halt; darin gehen die Pfeiltasten weiter, und die Menütaste oder Umschalt+F10 öffnet das Menü dessen, worauf man steht. Aus dem Text einer Datei führt Esc, dann Tab. So kostet der Weg durch das Fenster gleich viele Drucke, wie viele Projekte und Threads es auch sind. Wo die Tastatur steht, ist immer zu sehen: Eine Zeile einer Liste bekommt den Ring innen an ihrem Rand, auch die gewählte.
- **Lesbarkeit:** Text hält 4,5:1, auch Nebentext in Feldern und Menüs und die blasseste Schrift des Kits. Verlangt das System mehr Kontrast, werden Nebentext, Linien und die blasseste Schrift stärker, die Farben des Themes bleiben. Bringt das System ein Kontrast-Theme mit eigenen Farben mit (Windows), zeichnet Crucible mit diesen.
- **Treffbar:** Was sich drücken lässt, misst mindestens 24 × 24 Punkt. Ausgenommen ist, was in einer Codezeile steht.
- **Kleines Fenster:** Dialoge, Popups und Menüs bleiben auch im kleinsten Fenster (720 × 480) unter der Kopfzeile, weil die Knöpfe des Fensters unter Windows und Linux über allem liegen. Was nicht hineinpasst, rollt in seinem Kasten, und die Knöpfe eines Dialogs bleiben stehen.
- **Erledigen:** Ein erledigter Thread verschwindet aus der Liste, der nächste öffnet sich, und ein Hinweis nimmt es zurück.
- **Anheften:** Ein Thread wird angeheftet, indem man ihn über alle anderen zieht, auch wenn nur ein Projekt zu sehen ist.
- **Tiefe:** Was sich drücken lässt, hebt sich aus der Fläche. Die Oberfläche ist nicht mehr völlig flach. Das gilt unter Windows, Linux und macOS gleich.
- **Nutzung:** eine Seite mit Summe, Verlauf, Arten der Tokens und Aufteilung nach Agent, Modell, Aufwand, Projekt und Thread. Jede Anfrage hält fest, mit welchem Modell und welchem Aufwand sie gestellt war. Die Seite erfindet weder Preise noch Limits. Siehe [0006](entscheidungen/0006-nutzung.md).
- **Einstellungen:** nach Art geordnet, mit eigenen Seiten für Anbieter, Versionsverwaltung und Umgebungen. Siehe [0007](entscheidungen/0007-einstellungen.md). Die Sprache ist dort wählbar.
- **Textgröße des Systems:** Das Fenster zeichnet in der eingestellten Größe mal der Textgröße des Systems, höchstens aber so groß, dass es noch fasst, was das kleinste Fenster fasst.
- **Kleinstes Fenster:** 720 × 480 Punkt bei üblicher Schriftgröße, und es wächst mit ihr. Jede Ansicht passt hinein; ein Test prüft das für jede Szene und jede Schriftgröße.

**Nach dem Blood-Release**

1. Stufe nach Abschnitt 5 und der erste Worker.

**Später**

2. Browser gestreamt oder eingebettet (S4).
3. Daten aus der bisherigen App übernehmen? Vorschlag: nur Projekte und Maschinen importieren, alte Threads bleiben dort lesbar.
4. Standardvorlage für Teams, nach der Messung in Phase 5.
