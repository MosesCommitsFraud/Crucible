# Agenten einrichten

Crucible bringt keinen Agenten mit. Es steuert die Programme auf deinem Rechner, mit deren Anmeldung, Einstellungen und Limits.

| Agent | Befehl | Einrichten in Crucible |
|---|---|---|
| Claude Code | `claude` | ja |
| Codex | `codex` | ja |
| Antigravity | `agy` | ja |
| OpenCode | `opencode` | nach Anleitung des Herstellers |
| fx | `fx` | nach Anleitung des Herstellers |
| Grok Build | `grok` | nach Anleitung des Herstellers |
| Kiro | `kiro-cli` | nach Anleitung des Herstellers |
| Muse Code | `muse` | nach Anleitung des Herstellers |
| Pi | `pi` | nach Anleitung des Herstellers |

![Die Seite Anbieter mit Codex und Claude Code](../bilder/anbieter.webp)

## Einen Agenten hinzufügen

1. Öffne Einstellungen › Anbieter.
2. Ist das Programm installiert, steht es schon in der Liste. Sonst wähle **Anbieter hinzufügen**.
3. Melde dich an. Die Anmeldung macht das Programm des Agenten selbst, Crucible liest dabei nicht mit.

Findet Crucible ein Programm nicht, trägst du seinen Pfad auf der Seite des Anbieters unter „Laufzeit“ ein.

## Mehrere Konten

Füge denselben Anbieter noch einmal hinzu und gib ihm einen Namen, etwa „Arbeit“. Jedes Konto hat eine eigene Anmeldung und eigene Limits. Welches ein Thread nutzt, wählst du dort, wo auch das Modell steht.

## Wenn ein Limit erreicht ist

Unter Einstellungen › Threads legst du fest, was dann geschieht:

- **Nach Nutzungslimits fortsetzen:** Der Thread arbeitet weiter, sobald das Limit neu beginnt.
- **Bis zum Zurücksetzen der Limits zurückstellen:** Der Thread verschwindet so lange aus der Liste.
- **Ersatzmodell:** Neue Threads nehmen ein anderes Modell, wenn der übliche Anbieter kein Kontingent mehr hat.

Wie viel noch übrig ist, zeigt die [Nutzung](nutzung.md).
