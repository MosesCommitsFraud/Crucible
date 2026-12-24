# Crucible

Crucible ist eine Desktop-App für die Arbeit mit mehreren Coding-Agenten. Im Mittelpunkt steht der Chat. Sie steuert die Programme, die du schon installiert hast: Claude Code, Codex, OpenCode, fx, Grok Build, Kiro, Antigravity, Muse Code und Pi. Anmeldung, Einstellungen und Limits bleiben dort.

**Stand 24. Dezember 2026** · Frühe Entwicklung. Die aktuelle Version ist 0.2.1. Was als Nächstes kommt, steht in den [Issues](https://github.com/MosesCommitsFraud/Crucible/issues).

## Was schon geht

- Projekte hinzufügen und mehrere Threads nebeneinander laufen lassen
- Verlauf mit Antworten, Gedanken, Befehlen, Suchen, Bildern und Diffs
- Freigaben und Fragen des Agenten beantworten, Rechte und Modell je Thread wählen, mehrere Konten je Anbieter
- Eigene Arbeitsordner je Thread, auf Wunsch fertig eingerichtet, mit Dateistand vor jeder Runde und Wiederherstellen. Threads lassen sich zwischen Projektordner und eigenem Arbeitsordner verschieben
- Nachrichten diktieren, umgewandelt auf dem eigenen Rechner
- Befehle und Skills mit `/`, dazu ein Vorschlag für den nächsten Schritt
- Sehen, welche Server und Aufgaben ein Agent gestartet hat, und sie beenden
- Änderungen prüfen und kommentieren, committen und pushen
- Dateien und Terminals neben dem Chat
- Eine Aufgabe an mehrere Modelle geben und die Ergebnisse vergleichen
- Themes, auch eigene
- Weiterarbeiten ohne Fenster: Die Agenten laufen im Daemon `crucibled`. Schließt du das Fenster, arbeiten sie weiter.
- Pull Requests und Issues aller Projekte lesen, kommentieren und mergen

## Installieren

Die Pakete hängen an der [neuesten Version](https://github.com/MosesCommitsFraud/Crucible/releases/latest):

| System | Datei |
|---|---|
| Windows (x64) | `…-setup.exe`, oder das Archiv `.zip` ohne Installation |
| macOS (Apple Silicon) | `….app.zip` |
| Linux (x64) | `….AppImage`, `.deb` oder das Archiv `.tar.gz` |

Die Pakete sind nicht mit einem Zertifikat von Microsoft oder Apple signiert. Windows warnt deshalb beim ersten Start („Weitere Informationen“, dann „Trotzdem ausführen“). macOS lässt die App erst zu, wenn du sie unter Systemeinstellungen › Datenschutz & Sicherheit freigibst. Ob eine Datei unverändert ist, zeigt der Vergleich mit `SHA256SUMS`.

Das Setup und das AppImage aktualisieren sich danach auf Knopfdruck selbst. Bei allen anderen sagt Crucible Bescheid und öffnet die Seite der neuen Version.

## Selbst bauen

Du brauchst [Rust über rustup](https://rustup.rs) und mindestens einen der drei Agenten, installiert und angemeldet. Die passende Rust-Version wählt das Repository selbst. Unter Linux kommt `libasound2-dev` dazu.

```sh
git clone https://github.com/MosesCommitsFraud/Crucible.git
cd Crucible
cargo build
./target/debug/crucible-desktop
```

Beim ersten Start zeigt die App die gefundenen Agenten und die Projekte, die Claude Code und Codex schon kennen.

`cargo build` baut App, Daemon und Kommandozeile zusammen. Die App startet den Daemon, der im selben Ordner liegt. Der erste Build dauert mehrere Minuten.

| Befehl | Wirkung |
|---|---|
| `./target/debug/crucible status` | zeigt, ob der Daemon läuft und was er tut |
| `./target/debug/crucible logs` | zeigt das Ende seines Protokolls |
| `./target/debug/crucible stop` | beendet ihn, laufende Agenten werden unterbrochen |

Zum Installieren baut `cargo xtask pakete` ein Paket für das System, auf dem du es aufrufst: ein Setup für Windows, AppImage und `.deb` für Linux oder eine App für macOS. Wie eine Version veröffentlicht wird, steht in [0012](docs/entscheidungen/0012-updates.md).

`cargo run -p crucible-setup` zeigt unter Windows das Fenster des Setups und spielt die Installation nur vor.

Mit der Umgebungsvariable `CRUCIBLE_DATA` nutzt Crucible einen anderen Datenordner, zum Beispiel zum Ausprobieren.

**Plattformen** · Die CI baut und testet auf Windows, Linux und macOS.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `apps/` | das Fenster, der Daemon und die Kommandozeile |
| `crates/` | Protokoll, Regeln, Speicher, Verbindung und je ein Adapter für Claude Code, Codex, OpenCode und Agenten über ACP |
| `ui/` | Theme, gemeinsame Bausteine und die Ansichten, gebaut mit [Rune](https://github.com/anomalyco/rune) |
| `xtask/` | Prüfungen für das Repository |

## Mitarbeiten

| Datei | Inhalt |
|---|---|
| [Portierung](docs/portierung.md) | was als Nächstes kommt: der Stand von T3 Code und DevBench in Rune |
| [Plan](docs/plan.md) | Umfang, Architektur, Anbieter, Sicherheit und Updates |
| [Entscheidungen](docs/entscheidungen/) | Schriften, Farben und Aufbau der Ansichten |
| [Befunde](docs/befunde.md) | was vor dem Bau geprüft wurde und was noch offen ist |
| [Messungen](docs/messungen.md) | wie schnell das Fenster ist und was der Daemon im Leerlauf braucht |
| [Übernahmeliste](docs/uebernahme.md) | welche Teile aus anderen Projekten infrage kommen |
| [Markenassets](design/final/) | Logo, Schriftzug und Icons |

Vor einem Pull Request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask deps verify
cargo xtask beitraege
```

Wer etwas am Aussehen ändert, sieht mit `cargo xtask bilder` jede Szene des Fensters hell und dunkel auf einer Seite, `bilder/index.html` im Zielordner von Cargo. Mit einem Wort dahinter, etwa `cargo xtask bilder settings`, nur die passenden.

Die Tests verbrauchen kein Kontingent. Prüfungen mit einem echten Modell sind mit `ignored` markiert und starten nur von Hand.

## Lizenzen

Für Crucible gilt die [MIT-Lizenz](LICENSE). Die Schriftdateien im Designarchiv haben eigene Hinweise unter [SIL OFL 1.1](design/schmelze/fonts/OFL-1.1.txt) und [Apache 2.0](design/schmelze/fonts/Apache-2.0.txt).
