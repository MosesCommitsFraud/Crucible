# 0009: OpenCode Desktop und DevBench als Vorbilder

> Während der [Portierung](../portierung.md) gilt das Aussehen von T3 Code und DevBench.

Stand 20.12.2026. Grundlage ist die Rückmeldung nach dem ersten längeren Ausprobieren: Viele Funktionen sind zu mager, und Knöpfe, Schalter und Einstellungen gefallen nicht.

## Wer wofür Vorbild ist

| Bereich | Vorbild |
|---|---|
| Chat, Abzweigen, Zurückgehen, Funktionen des Eingabefelds | OpenCode Desktop |
| Seitenleiste, Modellauswahl, Aussehen des Eingabefelds, Infos zum Thread, Karte der Änderungen | DevBench |
| Aufschlüsselung des Kontexts | OpenCode Desktop, möglichst genau |
| Skills, Plugins, MCP, Browser, Seite „Über Crucible“ | OpenCode Desktop |
| Konten der Anbieter, Nutzung, Quellcodeverwaltung, Pull Requests, Umgebungen | DevBench |
| Knöpfe, Schalter, Einstellungen | Raycast, DevBench, T3 Code |
| Arbeit mit Git und GitHub: Review, Actions, Issues, Posteingang, Verlauf, Releases; ruhiges, dunkles Aussehen | Lycoris |
| Limits der Abos immer im Blick, mehrere Konten, Rückmeldungen aus GitHub an den Agenten | Orca |

Die schmale Projektleiste am Rand bleibt, wie sie ist. Die Liste der Threads daneben folgt DevBench.

## Liste der Threads

Oben stehen die Suche, ein Knopf für ein weiteres Projekt und einer für einen neuen Thread. Ein Projekt ist eine Überschrift, die seine Threads ein- und ausklappt. Eingeklappt nennt sie deren Zahl. Ein Thread hat zwei Zeilen: Titel mit Zustand oder Alter, darunter der eigene Branch oder der Rechner und das Zeichen des Anbieters. Die zweite Zeile lässt sich in den Einstellungen abschalten. Bleibt der Zeiger auf einem Thread, steht daneben eine Karte mit allem, was in der Zeile keinen Platz hat.

## Infos zum Thread

Sie stehen neben dem Chat in einer eigenen Box mit runden Ecken, so hoch wie ihr Inhalt. Oben steht, wo gearbeitet wird: Ordner, Editor und Projektaktionen. Darunter folgen Branch, Pull Request, der nächste Schritt zum Server und die Änderungen. Erst dann kommen Agent, Aufgaben, Subagenten und Dateien. In einem schmalen Fenster ist dieselbe Liste ein Menü.

## Knöpfe

Knöpfe sind nicht mehr flach. Sie haben dieselbe Tiefe wie die Kacheln der Projektleiste: oben etwas heller als unten, eine Kante, die oben Licht fängt, und einen kurzen Schatten. Der Hauptknopf behält seine Farbe, ist oben etwas heller und hat eine Kante, die oben hell und unten dunkel ist. Das ersetzt für Knöpfe „keine Farbverläufe, keine hellen Kanten“ aus [0004](0004-tiefe-und-farbe.md). Der gewählte Reiter steht ebenso erhaben da. Schalter bekommen dieselbe Tiefe: die Bahn einen Schimmer, der Knopf eine Kante und einen Verlauf. Eingabefelder bleiben ohne Schatten. In einem Kontrastthema von Windows fallen Verlauf und Schatten weg, die Kante bleibt.

## Regeln dafür

- Alles im Chat gilt für Claude Code, Codex und OpenCode. Was ein Anbieter nicht kann, fehlt dort sichtbar und wird nicht nachgestellt.
- OpenCode steht unter der MIT-Lizenz. Übernommener oder nachgebauter Code kommt mit Stand und Lizenztext in `THIRD_PARTY_NOTICES.md`.
- Lycoris steht unter der GPL-3.0, Crucible unter MIT. Von dort kommen nur Abläufe und Gestaltung, kein Code. Was fehlt, steht in den Issues #404 bis #409.
- Orca steht unter der MIT-Lizenz. Was davon übernommen wird, steht in den Issues #414 bis #417.
- Texte in Crucible vergleichen nicht mit anderen Programmen.

## Zurückgehen und Abzweigen

An jeder Nachricht lässt sich zurückgehen oder in einem neuen Thread weitermachen.

- **Zurückgehen** blendet die Nachricht und alles danach aus und legt ihren Text ins Eingabefeld. Bis zur nächsten Nachricht lässt sich das rückgängig machen. Erst mit ihr ist der Rest weg. Was er verbraucht hat, bleibt in der Nutzung gezählt.
- **Abzweigen** legt einen Thread mit demselben Verlauf bis dorthin an. Kopierte Runden zählen nicht in die Nutzung. Er arbeitet im selben Ordner oder auf Wunsch in einem eigenen Worktree mit den Dateien von damals.
- **Dateien** gehen nie von selbst mit zurück. In einem eigenen Worktree steht der Knopf dafür direkt daneben. Sonst erfährt der Agent mit der nächsten Nachricht, dass in den Dateien schon Späteres stehen kann.

Jede Runde merkt sich ihre Stelle beim Anbieter. Die nächste Sitzung zweigt dort ab, die alte bleibt beim Anbieter unverändert.

| Anbieter | Weg |
|---|---|
| Claude Code | `--resume`, `--resume-session-at` mit der letzten Nachricht des Agenten und `--fork-session` |
| Codex | `thread/fork` mit `lastTurnId` |
| OpenCode ab Version 2 | `fork` mit der Nachricht, die auf die Stelle folgt |
| OpenCode 1 über ACP | kennt nur das Abzweigen ganzer Sitzungen. Die Knöpfe fehlen dort. |

Runden aus der Zeit davor haben keine solche Stelle. Hinter ihnen geht es nicht zurück.

## Kontext

Ein Ring im Kopf des Chats zeigt, wie voll der Kontext ist. Er öffnet den Reiter „Kontext“ neben dem Chat: Summe, Karte, Verlauf über die Runden und zwei Listen, deren Einträge zur Stelle im Chat führen.

| Angabe | Woher |
|---|---|
| Summe und Größe | zählt der Anbieter |
| Systemanweisung, Werkzeuge, MCP, Agenten, Regeldateien, Skills | Claude Code nennt sie auf `get_context_usage`, einmal je Sitzung. Dafür geht keine Nachricht an das Modell. |
| Dateien, Befehle, Nachrichten, Gedanken, Bilder, Subagenten | aus der Länge der Einträge geschätzt und in den Rest der Summe eingepasst |
| Nicht zugeordnet | was dann noch übrig ist. Codex und OpenCode über ACP nennen ihre Grundausstattung nicht, dort steht sie hier. |

Nach einer Zusammenfassung zählt nur, was danach kam. Was ein Subagent liest, zählt nicht, weil es in seinem eigenen Kontext liegt.

## Limits der Abos

Unten in der Seitenleiste steht je Abo das Zeitfenster, das seinem Limit am nächsten ist, darüber auf Druck alle Fenster mit Stand und Neubeginn. Es zählt nur, was die Programme der Anbieter selbst sagen:

| Anbieter | Weg |
|---|---|
| Claude Code | `rate_limit_event` in einer laufenden Sitzung |
| Codex | `account/rateLimits/read` am `app-server`, beim Start und in jeder Sitzung |

Crucible liest keine Zugangsdaten der Anbieter und fragt keine Schnittstellen der Anbieter selbst ab. Anthropic erlaubt Programmen anderer nur, das unveränderte Claude Code zu starten, mit der Anmeldung, die die Person dort selbst vorgenommen hat.
