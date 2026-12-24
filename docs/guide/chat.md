# Chat

## Eingabefeld

`Eingabe` sendet, `Umschalt+Eingabe` beginnt eine neue Zeile. Das lässt sich unter Einstellungen › Chat umstellen.

| Zeichen | Öffnet |
|---|---|
| `@` | Dateien des Projekts |
| `$` | Skills |
| `/` | Befehle |
| `#` | Pull Requests und Issues |

Befehle von Crucible, dazu kommen die des Agenten:

| Befehl | Wirkung |
|---|---|
| `/model`, `/effort`, `/permissions` | Modell, Aufwand und Rechte wechseln |
| `/goal` | ein Ziel setzen, an dem der Agent arbeitet, bis es erreicht ist |
| `/side` | eine Nebenfrage stellen, ohne den Thread zu stören |
| `/fork` | ab der letzten Antwort einen neuen Thread abzweigen |
| `/undo`, `/redo` | die letzte Nachricht zurücknehmen und wiederherstellen |
| `/compact` | das Gespräch zusammenfassen und Kontext freigeben |
| `/clear` | eine neue Sitzung beginnen, der Verlauf bleibt sichtbar |
| `/worktree` | den Thread zwischen Projektordner und eigenem Worktree verschieben |
| `/secret` | einen Schlüssel übergeben, der nicht im Chat steht |

Bilder und Dateien ziehst du ins Feld oder hängst sie mit der Büroklammer an. Einen Entwurf legst du mit `Strg+S` zur Seite.

## Modell und Aufwand

![Die Modellauswahl über dem Eingabefeld](../images/models.webp)

Beide wechselst du auch mitten im Thread. Hinter jedem Modell steht, was von seinem Limit übrig ist.

## Rechte

| Stufe | Was der Agent ohne Rückfrage darf |
|---|---|
| **Beaufsichtigt** | nur lesen. Vor Befehlen und Änderungen fragt er. |
| **Änderungen automatisch annehmen** | Dateien ändern. Vor allem anderen fragt er. |
| **Automatisch** | Routine. Was dazu zählt, entscheidet der Agent, und nicht jeder unterstützt es. |
| **Vollzugriff** | alles, was auch dein Benutzer darf. |

Nimm Vollzugriff nur dort, wo ein Fehler nicht wehtut.

## Freigaben und Fragen

![Ein Agent fragt, ob er eine Migration ausführen darf](../images/approval.webp)

Braucht dich ein Agent, öffnet sich eine Karte über dem Eingabefeld. `Strg+Eingabe` erlaubt, `Strg+Umschalt+Rücktaste` lehnt ab. Schreibst du stattdessen eine Nachricht, lehnst du ab und sagst gleich, was er tun soll.

![Eine Frage mit drei Antworten zur Auswahl](../images/question.webp)

Bei Fragen wählst du eine Antwort oder schreibst deine eigene.

## Während der Agent arbeitet

Eine neue Nachricht lenkt ihn um, sobald der laufende Schritt fertig ist. `Strg+Eingabe` stellt sie stattdessen hinten an. Welches von beidem üblich ist, legst du unter Einstellungen › Chat fest. `Esc` hält den Agenten an, solange das Eingabefeld leer ist.

## Subagenten

![Subagenten neben dem Chat, einer wartet auf eine Freigabe](../images/subagents.webp)

Ein Agent kann Teile seiner Arbeit an andere geben, auch an einen anderen Anbieter. Sie stehen rechts neben dem Chat. Braucht einer von ihnen eine Freigabe, antwortest du direkt im Thread darüber.

Mit **Team** verteilt der Agent von sich aus. „Sparsam“, „Ausgewogen“ und „Gründlich“ bestimmen, wie starke Modelle die Arbeiter bekommen. Eigene Mischungen legst du unter Einstellungen › Team-Vorlagen an.

## Diktieren

![Eine laufende Aufnahme als Linie über dem Eingabefeld](../images/dictation.webp)

Das Mikrofon neben dem Senden-Knopf oder `Strg+Umschalt+D` startet und beendet eine Aufnahme, `Esc` verwirft sie. Was du sagst, wird auf deinem Rechner zu Text und verlässt ihn nicht.

Beim ersten Mal lädt Crucible dafür ein Sprachmodell herunter (2,4 GB). Es versteht 14 Sprachen. Auf Windows mit ARM-Prozessor geht Diktieren noch nicht.
