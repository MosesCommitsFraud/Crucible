# Befunde aus Phase 0

Stand 19.12.2026. Geprüft auf einem Mac mit Apple-Prozessor, dazu laufen alle Tests in der CI unter Linux, Windows und macOS. „Offen“ heißt: Es gibt noch keinen Nachweis. Die Fragen stehen in [Abschnitt 11 des Plans](plan.md#11-phasen).

## Überblick

| Prüfung | Ergebnis | Offen |
|---|---|---|
| S1 Blood | am 22.12.2026 als 0.0.19 erschienen, erst zurückgestellt, seit 23.12.2026 als zweites Backend auf `main` ([0013](entscheidungen/0013-blood.md)) | eigener Versuch, siehe [Issue 11](https://github.com/MosesCommitsFraud/Crucible/issues/11) |
| S2 Rune | trägt die Oberfläche, Zeiten unter den Zielen ([Messungen](messungen.md)) | Screenreader, hohe DPI unter Windows, Speicher mit zehn Threads |
| S3 OpenCode | angebunden über ACP | ein Turn mit echtem Modell, MCP, Kinder |
| S4 Browser | gestreamt über CDP: schnell und scharf genug ([Messungen](messungen.md)) | Hochladen in die Grafikkarte im echten Fenster, Server |
| S5 Übernahme | neu geschrieben statt übernommen | Referenzbuild der alten Crates |
| S6 Claude | angebunden über `stream-json` | ein Turn mit echtem Modell, Advisor |
| S7 Wiederanlauf | umgesetzt und getestet | Stromausfall |
| S8 Updates | Regeln und Prüfbefehl stehen | Renovate-Probelauf, Updates der App |
| S9 Maschinen | noch nicht begonnen | vor Phase 8 und 9 |

## S2 Rune

**Weiter mit Rune.** Fenster, Seitenleiste, Verlauf, Eingabefeld und Dialoge laufen in headless Tests mit echten Klicks und Tasten, ohne Maus oder Bildschirm zu berühren.

- Lange Verläufe liegen in der virtuellen Liste von Rune. Auch mit 1200 Einträgen oder 20.000 geänderten Zeilen liegt ein Bild in der Mitte unter 4 ms, gemessen ohne GPU. Am 20.12.2026 ist das unter Windows nachgemessen, dazu Start und Leerlauf im echten Fenster.
- Den Zeilen einer Liste, die mit den Pfeiltasten durchlaufen wird, gibt Rune keinen Ring für die Tastatur. Crucible zeichnet ihn dort selbst. Ein Test geht mit Tab durch das ganze Fenster und verlangt an jedem Halt, dass zu sehen ist, wo die Tastatur steht.
- Auf macOS kann ein einzelner Teil des Fensters durchsichtig sein. Auf den anderen Systemen zeichnet Crucible die Seitenleiste deckend.
- Mitteilungen brauchen auf macOS ein App-Bundle.
- Rune hat noch keine stabile Ausgabe. Crucible hängt deshalb an einem festen Commit, und nur `apps/desktop`, `apps/setup` und `ui/` dürfen Rune verwenden. `cargo xtask deps verify` prüft das.

**Ausweichweg:** Daemon, Protokoll und CLI kennen Rune nicht. Eine andere Oberfläche ersetzt nur `apps/desktop`, `apps/setup` und `ui/`.

## S3 OpenCode

Version 1, geprüft mit OpenCode 1.19.6 über `opencode acp`:

- In der Grundeinstellung fragt OpenCode fast nie. Crucible gibt die Rechte beim Start über die Umgebung mit. Bestätigt OpenCode sie nicht, beginnt die Sitzung nicht.
- Jede Sitzung ist ein eigener Prozess. Zwei Sitzungen im selben Ordner haben deshalb getrennte Rechte.
- Das Protokoll kann keine Nachricht in einen laufenden Turn geben. Crucible reiht sie ein.
- „Automatisch“ gibt es bei OpenCode nicht und steht dort nicht zur Wahl.

Ab Version 2 über den HTTP-Server von `opencode serve`, geprüft mit OpenCode 2.6.6, aber ohne eine Nachricht an ein Modell:

- Auch hier hat jede Sitzung ihren eigenen Prozess. Der Server lauscht nur auf diesem Rechner und verlangt ein Passwort, das mit dem Prozess vergeht.
- Die Rechte gehören zur Sitzung und kommen nach denen des Nutzers und des Projekts. Lesen, Ändern, Befehle, fremde Ordner und abgeschaltete Server und Skills antworten in jeder Stufe wie gewollt.
- Befehle des Agenten sähen das Passwort des Servers in ihrer Umgebung und könnten sich damit selbst Rechte geben. Crucible setzt deshalb die Umgebung der Sitzung neu.
- MCP-Server kommen über die Verbindung dazu, damit ihre Geheimnisse nicht in der Umgebung stehen.
- Die Liste der Modelle ist direkt nach dem Start noch leer.

**Offen:** Ein Turn mit echtem Modell läuft nur von Hand, weil er Nutzung kostet: `cargo test -p crucible-opencode -- --ignored answers`.

## S4 Browser

**Gestreamt, wie im Plan.** Der Daemon startet Chromium ohne Fenster und holt die Bilder über `Page.startScreencast`. Eine eingebettete Engine ist nicht nötig. Gemessen mit `crates/browser` gegen das installierte Edge 159 unter Windows: `cargo test -p crucible-browser --release -- --ignored --nocapture`.

- Ein Druck ist im Mittel nach 8 ms im Bild, bei doppelter Pixeldichte nach 15 ms. Auch das langsamste Zwanzigstel liegt unter 25 ms. Dazu kommt das eine Bild, bis das Fenster es zeigt.
- Ein JPEG mit 1600 × 1200 Pixeln wird in 3 ms zu Pixeln. Rune tauscht ein Bild an Ort und Stelle aus (`Pixels`), ein laufendes Bild braucht also keinen neuen Baum.
- **Scharf nur mit dem Startschalter:** Die Pixeldichte aus `Emulation.setDeviceMetricsOverride` kommt im Screencast nicht an. Chromium muss mit `--force-device-scale-factor` in der Dichte des Bildschirms starten, und `startScreencast` braucht `maxWidth` und `maxHeight` in Pixeln. Ändert sich die Dichte, etwa auf einem anderen Bildschirm, startet Chromium neu.
- Den Port nennt Chromium in der Datei `DevToolsActivePort` im Profil. Das ist verlässlicher als seine Ausgabe.

**Offen:** Wie lange das Hochladen eines solchen Bildes in die Grafikkarte im echten Fenster dauert, und die Verzögerung über SSH vom Server. Beides vor Phase 11.

## S5 Übernahme

Der Daemon ist neu geschrieben, mit den Erfahrungen aus DevBench als Vorlage. Der Referenzbuild der alten Crates aus [uebernahme.md](uebernahme.md) ist nicht gelaufen und für das Fundament nicht mehr nötig. Vor der Übernahme einzelner Bausteine für Server oder VMs bleibt er Pflicht.

## S6 Claude Code und Codex

Geprüft mit Claude Code 2.1.330 und Codex 0.171.0.

- Claude Code läuft als `claude -p` mit `stream-json` in beide Richtungen. Freigaben kommen als Anfrage über denselben Strom.
- Codex läuft als `codex app-server`. Alle fünf Rechtestufen öffnen einen Thread. Modelle und Aufwandsstufen nennt Codex ohne Anfrage an ein Modell.
- Beide CLIs behalten ihre Anmeldung selbst. Crucible liest keine Zugangsdaten.

**Offen:** Ein Turn mit echtem Modell, von Hand mit `cargo test -p crucible-claude -- --ignored` und `cargo test -p crucible-codex -- --ignored answers`. Advisor und Nutzungsdaten folgen vor Phase 5.

**Ausweichweg:** Ein Adapter, der versagt, betrifft nur seinen Anbieter. Die anderen arbeiten weiter.

## S7 Wiederanlauf

- Jeder Befehl hat eine ID. Dieselbe ID liefert die erste Quittung, ein abweichender Inhalt wird abgelehnt.
- Ereignisse, Quittung und ausstehende Wirkungen stehen in einer Transaktion.
- War eine Wirkung nach einem Absturz unbestätigt, wird sie einmal gemeldet und nie wiederholt.
- Laufende Turns gelten nach einem Neustart als unterbrochen. Nichts startet von selbst.
- Vor dem Zurücksetzen von Dateien sichert Crucible den aktuellen Stand, auch eigene Änderungen. Das geht nur in einem eigenen Worktree, in dem kein Agent arbeitet.

Getestet mit verlorener Verbindung, hart beendetem Daemon, beschädigter Datenbank und 200 erzeugten Ereignisfolgen.

## S8 Updates und Abhängigkeiten

- Versionen stehen nur im Root-Manifest, Git-Abhängigkeiten an vollständigen Commits, Actions an Commits.
- `cargo xtask deps verify` prüft das in jedem PR. Lizenzen, Quellen und RustSec prüft `cargo-deny`.
- Die CLIs der Anbieter aktualisiert Crucible nicht. Es zeigt ihre Version.

**Offen:** Der Probelauf von Renovate braucht die Installation der GitHub-App ([Issue 3](https://github.com/MosesCommitsFraud/Crucible/issues/3)). Updates der App selbst kommen mit den Paketen ([Issue 14](https://github.com/MosesCommitsFraud/Crucible/issues/14)).

**Ausweichweg:** `cargo update -p <Paket>` von Hand, geprüft durch dieselbe CI.

## Forks von OpenCode und T3 Code

Gelesen wurden die Beschreibungen der Projekte, für OpenCode (Rune) auch der Code. Übernommen ist nichts davon.

| Projekt | Grundlage | Idee für Crucible |
|---|---|---|
| [Overtune](https://github.com/dankuomu/opencode-overtune) | OpenCode (Rune) | passt am besten. Threads aller Projekte mit eigenem Status samt Subagenten, Gruppen unabhängig vom Ordner, Vorschau neben dem Chat |
| [OpenCode Vim](https://github.com/leohenon/opencode-vim) | OpenCode | Vim-Tasten im Eingabefeld, abschaltbar |
| [shuvcode](https://github.com/shuv1337/shuvcode) | OpenCode | folgt OpenCode eng, nichts Eigenes gefunden |
| [M3 Code](https://github.com/MiaAI-Lab/m3code) | T3 Code | findet lokale Modellserver selbst und weicht nie still in die Cloud aus. Nützlich für Phase 10 |
| [N3 Code](https://github.com/jasonkneen/n3code) | T3 Code | native macOS-Hülle statt Electron |
| [T3 Kanban](https://github.com/what1f/t3kanban) | T3 Code | Threads als Aufgaben mit Ziel und Prüfschritt. Nützlich für Phase 5 |

## Prüfzeitpunkte der offenen Fragen

| Frage | Wann | Sonst |
|---|---|---|
| Echter Turn mit allen drei Anbietern | vor M1, von Hand | nur geprüfte Anbieter anbieten |
| Screenreader, hohe DPI, GPU | in M1 im Alltag, spätestens Phase 12 | Grenzen notieren |
| Stromausfall | mit den Updates in 1C | Wiederherstellung aus der Sicherung |
| Advisor, Nutzungsdaten | vor Phase 5 | ohne Advisor beginnen |
| Browser: Hochladen im echten Fenster, Weg vom Server | vor Phase 11 | geringere Bildrate, eigenes Fenster |
| Server, Gast-Daemon, GPU | vor Phase 8 und 9 auf der Zielhardware | nur lokaler Betrieb |
