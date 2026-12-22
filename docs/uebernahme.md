# Crucible: Was aus vorhandenem Code übernommen wird

Arbeitsliste für die geplante Codeübernahme. Stand 19.12.2026.
Die Manifeste und ausgewählte Implementierungen sind geprüft. Build, Integration und Abnahmetests stehen für S5 noch aus. Die Größenangaben schätzen den Anpassungsaufwand.

Zeilenzahlen sind Rust-Zeilen einschließlich Kommentaren und Tests.

## Wichtigster Fund: der frühere Rust-Daemon

In der Git-Geschichte von DevBench liegt beim Commit `9752a5b2` (01.12.2026) ein eigener Rust-Daemon, rund 26.000 Zeilen. Er entspricht in großen Teilen der Architektur im Plan.

Für den Referenzbuild den vollständigen Stand in ein neues, leeres Verzeichnis außerhalb von Crucible entpacken. Die Crates erben Versionen und Abhängigkeiten aus dem Root-Manifest. Das Manifest verweist auch auf `apps/desktop` und `src-tauri`. Ein Export nur der Crates ist kein eigenständig baubarer Workspace.

Die folgenden Beispiele setzen eine vollständige Arbeitskopie von [DevBench](https://github.com/MosesCommitsFraud/DevBench) voraus. Für die Arbeit am Plan ist dieser Schritt optional. Das Archiv enthält den historischen DevBench-Workspace. Die macOS-Kompatibilität der alten Crates ist noch offen.

### macOS und Linux

Im Crucible-Ordner ausführen. Liegt DevBench woanders, die erste Zeile entsprechend anpassen. Der Export braucht Git und tar. Die letzte Zeile prüft mit Cargo, ob die drei alten Pakete auf dem aktuellen System kompilieren.

```sh
(
  set -eu
  repo="../DevBench"
  stand=9752a5b27a19e691e3c0ca010a6af31428bca0ec
  ziel="$(mktemp -d)"
  echo "Referenzstand in $ziel"
  git -C "$repo" archive --format=tar --output="$ziel/quelle.tar" "$stand"
  tar -xf "$ziel/quelle.tar" -C "$ziel"
  cd "$ziel"
  cargo check --locked -p devbench-proto -p devbench-client -p devbenchd
)
```

### Windows

In PowerShell aus dem Crucible-Ordner starten. Die erste Zeile geht ebenfalls von einem benachbarten DevBench-Ordner aus.

```powershell
$env:DEVBENCH_REPO = (Resolve-Path -LiteralPath '../DevBench' -ErrorAction Stop).Path
$ziel = Join-Path ([IO.Path]::GetTempPath()) ("crucible-s5-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $ziel -ErrorAction Stop | Out-Null
$archiv = Join-Path $ziel 'quelle.tar'
git -C "$env:DEVBENCH_REPO" archive --format=tar --output=$archiv 9752a5b27a19e691e3c0ca010a6af31428bca0ec
if ($LASTEXITCODE -ne 0) { throw 'Git-Export fehlgeschlagen' }
tar -xf $archiv -C $ziel
if ($LASTEXITCODE -ne 0) { throw 'Entpacken fehlgeschlagen' }
Push-Location $ziel
try {
    cargo check --locked -p devbench-proto -p devbench-client -p devbenchd
    if ($LASTEXITCODE -ne 0) { throw 'Referenzbuild fehlgeschlagen' }
} finally {
    Pop-Location
}
```

### Auswahl der Crates

`Cargo.lock`, `LICENSE-MIT` und `LICENSE-APACHE` des Referenzstands für den Vergleich aufbewahren. Für Crucible gelten der eigene Workspace und dessen Lockdatei.

| Crate | Zeilen | Inhalt | Für Crucible |
|---|---|---|---|
| `devbenchd` | 12.721 | Terminalbetrieb, Sitzungen, SQLite, Alacritty-Terminalzustand | Prozessverwaltung und Verhalten ohne Fenster prüfen. Keine zweite Terminal-Engine dauerhaft einbauen |
| `devbench-core` | 4.190 | SSH, Weiterleitung, Gäste, Status, Wake-on-LAN, VNC-Client | VNC für `screen`, Rest mit `runebench-machines` vergleichen |
| `devbench-providers` | 4.097 | CLIs erkennen, aktualisieren, Nutzung | `updates`, `usage` |
| `devbench-proto` | 2.496 | WebSocket, JSON und Binärframes, `welcome` verlangt exakt gleiche Protokollversion | Typen und Tests prüfen. Längenrahmen und Versionsaushandlung für N und N−1 neu bauen |
| `devbench-git` | 1.331 | Git | `git` |
| `devbench-client` | 993 | Verbindung | Wiederverbindung und Abos an neues Protokoll anpassen, keine blinde Wiederholung von Schreibbefehlen |
| `devbench-mcp` | 616 | MCP | `mcp-bridge` |

Der Daemon steuerte Agenten über Terminals. Crucible braucht strukturierte Ereignisse, deshalb kommt das Thread-Modell neu. Der alte Plan im selben Commit (`docs/plan-agent-workspace.md`) enthält weitere Überlegungen.

## Aus [RuneBench](https://github.com/MosesCommitsFraud/RuneBench)

Geprüfter Vergleichsstand `54df9930e6e0875d56f821ea9b60392a66e9e2c5`.

| Crate | Zeilen | Hängt an | Aufwand |
|---|---|---|---|
| `agent-codex` | 6.211 | `rune-core::machine` | mittel bis groß. Zustandsautomaten von Rune lösen, Prozessgrenzen nach Konto und Rechten prüfen. `turn.rs` behandelt ausbleibende Abbruchbestätigung bereits separat |
| `agent-claude` | 5.255 | `serde_json`, `opencode-kit` nur für Tests | übernommen als `crates/claude`, auf eigene Ereignisse umgestellt. Modelle meldet die laufende Sitzung, `probe.rs` entfällt |
| `runebench-machines` | 2.907 | nichts aus der App | klein: SSH, Status, Wake-on-LAN, VMs |
| `runebench-forge` | 2.577 | `gh` als Prozess, Netz-Crates | mittel bis groß. Datenmodell und Tests prüfen, direkte GitHub-API benötigt neuen Transport. Linear und Jira weglassen |
| `runebench-local-models` | 1.723 | nichts aus der App | klein: llama-server, Ollama, GPU |
| `terminal` | 8.649 | Rune, `opencode-kit`, WebSocket, `build.rs` und `build_support.rs` für Ghostty und Zig | groß. VT-Kern, PTY-Transport und Darstellung trennen. Versionen und Hashes zentralisieren. Kaltstart ohne Cache und lokales Archiv prüfen |
| `browser-pane` | 25.635 | Rune, `opencode-i18n`, separate CEF-Engine | groß: nur bei Entscheidung für eingebettet |
| `opencode-code-view` | 9.721 | vier OpenCode-Crates | mittel bis groß: virtualisierte Diffs |
| `update-delta` | 1.840 | prüfen | klein: kleinere Update-Downloads |
| `win-install` | 996 | prüfen | klein: Installation pro Benutzer |

**Nicht übernehmen:** `session-view`, `opencode-kit`, `opencode-ui`, `opencode-runtime`, `opencode-storage`, `apps/desktop`, `apps/server`. Sie sind um das OpenCode-Modell gebaut. Als Nachschlagewerk für Rune-Lösungen sind sie trotzdem nützlich.

**Gestaltung:** Werte für Farbe, Schrift und Abstände ansehen und in `ui/theme` neu festlegen. Keine OpenCode-Marken oder -Themes mitnehmen.

## Aus dem aktuellen DevBench (TypeScript)

Vergleichsstand `598c9edb10fd075967083be3022cdda55b6b7553`. Als Vorlage für Verhalten, nicht als Code. Zusätzlich die in Abschnitt 9 des [Plans](plan.md) verlinkten T3-Code-Quellen zu Wiederherstellung, Updates und Anbietergrenzen heranziehen.

| Thema | Ort |
|---|---|
| Entscheidungen und Fallen | `docs/internals/01_architecture.md`, `03_providers.md`, `07_server-updates.md` |
| Claude, Codex und OpenCode im Detail | `apps/server/src/orchestration-v2/Adapters`, `apps/server/src/provider`, `packages/provider-opencode` |
| PR-Beobachtung und Review | `apps/server/src/pullRequest` |
| Werkzeuge für Agenten | `apps/server/src/mcp/toolkits` |
| Maschinen, VMs, VNC | `apps/server/src/machine`, `docs/user/machines.md` |
| Nutzung und Limits | `apps/server/src/usage`, `docs/user/usage.md` |
| Browser für Agenten | `apps/server/src/preview` |
| Layout | `apps/web/src/components` |

## Aus kladde-gpui

`crates/chat/src/usage` (2.489 Zeilen) als Rust-Referenz. Zuerst `devbench-providers/src/usage` samt Preislogik, `limits` und `tests/usage.rs` prüfen. Beide gegen dieselben anonymisierten Daten vergleichen. Nur einen Rust-Scanner weiterpflegen. Ein späterer Versuch mit Blood ([0013](entscheidungen/0013-blood.md)) verwendet dieselben erwarteten Ergebnisse.

## Lizenz

- RuneBench steht unter MIT mit `Copyright (c) 2026 Anomaly`. Bei übernommenem Code muss dieser Hinweis in `LICENSE` oder `THIRD_PARTY_NOTICES.md` bleiben.
- Der historische DevBench-Workspace nennt `MIT OR Apache-2.0`. Vor Übernahme je Datei Quelle, gewählte Lizenz, Hinweise und mitgelieferte Fremdbestandteile prüfen. Bei RuneBench auch die tatsächlich benötigten Einträge aus `THIRD_PARTY_NOTICES.md`, native Bibliotheken und Assets berücksichtigen.
- Öffentliche Lizenzhinweise ohne lokale Pfade mitliefern. Private Pfade und Zugangsdaten bleiben lokal.

## Spätere Aktualisierungen

| Baustein | Herkunft, Commit und Pfade | Lokale Änderungen | Vergleichstest und letzter geprüfter Stand |
|---|---|---|---|
| Noch keine Übernahme | — | — | — |

Beim Einbau pro Baustein eine Zeile anlegen. Eine stabile, eigenständig nutzbare Bibliothek möglichst über Cargo beziehen. Bei kopierten Teilen die Anpassung an Crucible vom ursprünglichen Algorithmus trennen. Bei einem Upstream-Update die betroffenen Pfade vom letzten übernommenen Commit bis zum Kandidaten vergleichen, relevante Korrekturen einzeln portieren und die Vergleichstests ausführen. Erst danach die Zeile aktualisieren. Für externe Versionsangaben gilt Abschnitt 9 des Plans.

## Reihenfolge

1. `proto`, `client` und Daemon-Gerüst (Phase 1A)
2. `agent-claude` (Phasen 1B und 2), `agent-codex` und Live-Nutzung (Phase 3)
3. Terminal-Kern, Diff-Ansicht (Phase 4)
4. `forge` (Phase 6), Nutzung (Phase 7)
5. `machines` (Phase 8), VNC (Phase 9), `models` (Phase 10)
