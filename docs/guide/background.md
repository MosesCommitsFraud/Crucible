# Hintergrund und Kommandozeile

Crucible besteht aus zwei Teilen: dem Fenster und dem Daemon `crucibled`. Der Daemon startet die Agenten und Terminals und merkt sich alles. Schließt du das Fenster, läuft er weiter.

## Der Befehl `crucible`

Er liegt im selben Ordner wie die App und fragt den laufenden Daemon.

| Befehl | Wirkung |
|---|---|
| `crucible status` | zeigt, ob der Daemon läuft und was er tut |
| `crucible logs --lines 100` | zeigt das Ende seines Protokolls |
| `crucible storage` | listet die Build-Ordner aller Projekte und Worktrees |
| `crucible storage clean <Ordner>` | löscht einen davon, der nächste Build dauert länger |
| `crucible stop` | beendet den Daemon und unterbricht laufende Agenten |

`status` und `storage` verstehen `--json`. Läuft kein Daemon, endet der Befehl mit dem Code 3.

## Wo die Daten liegen

| System | Ordner |
|---|---|
| Windows | `%LOCALAPPDATA%\Crucible` |
| macOS | `~/Library/Application Support/Crucible` |
| Linux | `~/.local/share/Crucible` |

Dort liegen die Datenbank `state.db`, das Protokoll `crucibled.log`, die Worktrees und die Anmeldungen weiterer Konten. Mit der Umgebungsvariable `CRUCIBLE_DATA` nutzt Crucible einen anderen Ordner.

## Neustart und Ruhezustand

Unter Einstellungen › Threads kannst du festlegen, dass

- unterbrochene Threads nach einem Neustart oder Absturz weiterlaufen,
- der Rechner wach bleibt, solange Agenten arbeiten.

## Speicherplatz

Worktrees und ihre Build-Ordner werden schnell groß. Einstellungen › Worktrees zeigt, was wie viel belegt, und löscht auf Wunsch von selbst. Worktrees mit offenen Änderungen behält Crucible dabei, solange du dort nichts anderes einstellst.
