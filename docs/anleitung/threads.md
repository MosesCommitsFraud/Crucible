# Projekte und Threads

Ein **Projekt** ist ein Ordner, meist ein Git-Repository. Ein **Thread** ist ein Gespräch mit einem Agenten darin. Du kannst beliebig viele Threads nebeneinander laufen lassen.

![Projektleiste links, daneben die Threads eines Projekts](../bilder/threads.webp)

## Projektleiste

Ganz links stehen deine Projekte. Ein Klick zeigt nur noch die Threads dieses Projekts, das Zeichen von Crucible zeigt wieder alle.

- Läuft ein Ring um eine Kachel, arbeitet dort ein Agent.
- Das Zeichen an der Ecke sagt, was am wichtigsten ist: Ein Thread braucht dich, ist fehlgeschlagen oder ist fertig.
- Kacheln ordnest du durch Ziehen. Ein Rechtsklick öffnet das Menü des Projekts.

Wer die Leiste nicht möchte, schaltet sie unter Einstellungen › Allgemein ab.

## Neuer Thread

![Ein neuer Thread mit der Frage, was gebaut werden soll](../bilder/neuer-thread.webp)

`Strg+N` öffnet einen neuen Thread, `Strg+Alt+N` einen ohne Projekt. In der Zeile unter dem Eingabefeld wählst du links, wo er arbeitet, und rechts Modell, Aufwand und [Rechte](chat.md#rechte).

| Wo | Wann es passt |
|---|---|
| **Projektordner** | Du willst die Änderungen sofort in deinem Ordner sehen. |
| **Neuer Worktree** | Mehrere Agenten sollen sich nicht in die Quere kommen. Der Thread bekommt einen eigenen Ordner und einen eigenen Branch. |

Später verschiebst du einen Thread über sein Menü zwischen Projektordner und Worktree. Offene Änderungen können mitkommen.

## Eine Aufgabe an mehrere Modelle geben

![Die Modellauswahl mit zwei gewählten Modellen](../bilder/mehrere-modelle.webp)

Ist für den neuen Thread ein eigener Worktree gewählt, kannst du in der Liste der Modelle mehrere wählen. Jedes bekommt dieselbe Aufgabe in einem eigenen Thread. Danach vergleichst du die Ergebnisse und behältst das beste.

## Worktrees vorbereiten

Ein neuer Worktree hat noch keine installierten Pakete und keine `.env`. Auf der Seite des Projekts legst du fest, welche Befehle vorher laufen und welche Dateien mitkommen. Das steht in `.crucible/worktree.json` im Repository und gilt für alle, die daran arbeiten. Crucible führt die Befehle erst aus, wenn du sie genehmigt hast, und fragt nach jeder Änderung neu.

Häufige Befehle wie Tests oder einen Dev-Server speicherst du als **Aktion**. Die ersten neun startest du mit `Alt` und ihrer Nummer. Ein Repository kann Aktionen in `.crucible/actions.json` vorschlagen:

```json
{ "actions": [{ "name": "Test", "command": "cargo test", "sign": "test" }] }
```

## Ordnung halten

| Aktion | Wirkung |
|---|---|
| **Anheften** | Der Thread bleibt oben. |
| **Zurückstellen** | Er verschwindet und kommt zur gewählten Zeit wieder. |
| **Erledigen** (`Strg+Umschalt+S`) | Er rückt an den Fuß der Liste. Neue Aktivität holt ihn zurück. |
| **Archivieren** | Er steht nur noch in Einstellungen › Archiv. |

Zum Anheften, Zurückstellen und Erledigen kannst du einen Thread auch ziehen. Ist sein Pull Request gemergt, erledigt Crucible ihn auf Wunsch von selbst.

Alte Worktrees räumst du unter Einstellungen › Worktrees automatisch auf. Der Branch und der Verlauf bleiben immer erhalten.

![Einstellungen für Worktrees und ihre Bereinigung](../bilder/worktrees.webp)
