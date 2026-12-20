# 0009: OpenCode Desktop und DevBench als Vorbilder

Stand 20.12.2026. Grundlage ist die Rückmeldung nach dem ersten längeren Ausprobieren: Viele Funktionen sind zu mager, und Knöpfe, Schalter und Einstellungen gefallen nicht.

## Wer wofür Vorbild ist

| Bereich | Vorbild |
|---|---|
| Chat, Abzweigen, Zurückgehen, Eingabefeld | OpenCode Desktop |
| Aufschlüsselung des Kontexts | OpenCode Desktop, möglichst genau |
| Skills, Plugins, MCP, Browser, Seite „Über Crucible“ | OpenCode Desktop |
| Konten der Anbieter, Nutzung, Quellcodeverwaltung, Pull Requests, Umgebungen | DevBench |
| Knöpfe, Schalter, Einstellungen | Raycast, DevBench, T3 Code |

Zuerst kommen die Funktionen, danach das Aussehen. Die Projektleiste bleibt, wie sie ist.

## Regeln dafür

- Alles im Chat gilt für Claude Code, Codex und OpenCode. Was ein Anbieter nicht kann, fehlt dort sichtbar und wird nicht nachgestellt.
- OpenCode steht unter der MIT-Lizenz. Übernommener oder nachgebauter Code kommt mit Stand und Lizenztext in `THIRD_PARTY_NOTICES.md`.
- Texte in Crucible vergleichen nicht mit anderen Programmen.

## Kontext

Ein Ring im Kopf des Chats zeigt, wie voll der Kontext ist. Er öffnet den Reiter „Kontext“ neben dem Chat: Summe, Karte, Verlauf über die Runden und zwei Listen, deren Einträge zur Stelle im Chat führen.

| Angabe | Woher |
|---|---|
| Summe und Größe | zählt der Anbieter |
| Systemanweisung, Werkzeuge, MCP, Agenten, Regeldateien, Skills | Claude Code nennt sie auf `get_context_usage`, einmal je Sitzung. Dafür geht keine Nachricht an das Modell. |
| Dateien, Befehle, Nachrichten, Gedanken, Bilder, Subagenten | aus der Länge der Einträge geschätzt und in den Rest der Summe eingepasst |
| Nicht zugeordnet | was dann noch übrig ist. Codex und OpenCode über ACP nennen ihre Grundausstattung nicht, dort steht sie hier. |

Nach einer Zusammenfassung zählt nur, was danach kam. Was ein Subagent liest, zählt nicht, weil es in seinem eigenen Kontext liegt.
