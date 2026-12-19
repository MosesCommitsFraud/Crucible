# Crucible

Crucible ist eine geplante Desktop-App für die Arbeit mit mehreren Coding-Agenten. Im Mittelpunkt steht der Chat. Projekte, Git-Änderungen, Terminals und Pull Requests sollen im selben Fenster erreichbar sein.

**Stand 19. Dezember 2026** · Das Repository enthält die Planung, die Bewertung vorhandener Komponenten und die Markenentwürfe. Der Chatprototyp wurde verworfen. Es gibt noch keinen startbaren Crucible-Build.

## Am MacBook weiterarbeiten

Öffne das Terminal und prüfe mit `git --version`, ob Git installiert ist. Falls es fehlt, starte mit `xcode-select --install` die Installation der [Command Line Tools von Apple](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/). Für die Dokumentation und die fertigen Grafikdateien brauchst du weder Rust noch Blood.

### Beim ersten Mal

```sh
mkdir -p ~/Developer
cd ~/Developer
git clone https://github.com/MosesCommitsFraud/Crucible.git
cd Crucible
open .
open design/final/uebersicht.png
```

Der Finder zeigt den Projektordner. Öffne diesen Ordner in deinem Editor oder deiner Coding-App. Die Übersicht zeigt das ausgewählte Logo und den Schriftzug. Alle Angaben mit `docs/` und `design/` beziehen sich auf diesen Projektordner.

### Beim Rechnerwechsel

Auf dem bisherigen Rechner die gewünschten Änderungen committen und pushen. Auf dem Mac im vorhandenen Projektordner zuerst den Status prüfen. Wenn er lokale Änderungen zeigt, sichere sie vor dem Pull.

```sh
cd ~/Developer/Crucible
git status --short --branch
git pull --ff-only
```

Falls der Pull wegen auseinanderlaufender Branches abbricht, erst die unterschiedlichen Commits prüfen. Zum Pushen brauchst du ein GitHub-Konto mit Schreibzugriff.

## Wo geht es weiter?

| Datei | Inhalt |
|---|---|
| [Plan](docs/plan.md) | Produktumfang, Architektur, Anbieter, Sicherheit und Updates |
| [Phase 0](docs/plan.md#phase-0-prüfungen) | Erste technische Prüfungen. Rune, Daemon, Wiederanlauf und Abhängigkeiten lassen sich vor dem Blood-Release untersuchen. |
| [Übernahmeliste](docs/uebernahme.md) | Welche Teile aus DevBench und RuneBench infrage kommen. Enthält einen optionalen Referenzbuild für das macOS-Terminal. |
| [Markenassets](design/final/) | Ausgewählte SVGs und fertige Icons. Die übrigen Designordner dokumentieren frühere Entwürfe. |

Für eine neue Arbeitssitzung zuerst den Plan und die Übernahmeliste lesen. Bei der Oberfläche sind die Markenassets gesetzt, das Chatlayout ist offen. Die ursprünglichen Grafikskripte setzen teilweise Windows und Edge voraus. Die fertigen PNGs und SVGs kannst du direkt auf dem Mac ansehen.

**Plattformen** · Das MacBook kann als Entwicklungsrechner dienen. Die ersten geplanten Zielplattformen für App und Daemon sind Windows und Linux. Ein nativer macOS-Build ist noch offen.

## Lizenzen

Für Crucible gilt die [MIT-Lizenz](LICENSE). Die Schriftdateien im Designarchiv haben eigene Hinweise unter [SIL OFL 1.1](design/schmelze/fonts/OFL-1.1.txt) und [Apache 2.0](design/schmelze/fonts/Apache-2.0.txt).
