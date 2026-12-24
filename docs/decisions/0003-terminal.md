# 0003: Terminal

Stand 19.12.2026. Gehört zu [Plan 7.6](../plan.md).

**Entscheidung:** `alacritty_terminal` macht aus der Ausgabe eines Programms den Bildschirm. Der Plan sah dafür bisher `libghostty-vt` vor.

## Warum

| | alacritty_terminal 0.26 | libghostty-vt 0.2 |
|---|---|---|
| Bauen | nur Rust | braucht Zig auf jedem Entwicklungsrechner und in der CI |
| Lizenz | Apache-2.0 | MIT oder Apache-2.0 |
| Im Einsatz | seit Jahren in Alacritty und Zed | Schnittstelle noch jung |
| Verlauf, Umbruch, Auswahl, Suche | dabei | zum Teil |

Nur `crates/term` kennt die Bibliothek. Ein späterer Wechsel bleibt damit auf ein Crate begrenzt.

## Aufbau

- Der Daemon führt den Bildschirm jedes Terminals und beantwortet die Anfragen der Programme, auch ohne Fenster.
- Endet der Daemon, endet auch, was in den Terminals läuft. Ihr Text liegt unter `terminals/` im Datenordner. Der nächste Daemon zeigt ihn wieder, und sobald jemand hinsieht, geht darunter eine neue Shell weiter.
- Ein Fenster führt einen eigenen Bildschirm mit derselben Bibliothek. Beim Öffnen schickt der Daemon Ausgabe, die Verlauf, Bildschirm, Cursor und Modi nachbaut. Danach folgt nur noch die Ausgabe des Programms.
- Gezeichnet wird mit dem Zeichenraster `grid` von Rune.

## Grenzen

- Programme erreichen die Zwischenablage nicht (OSC 52). Kopieren geht über die Auswahl.
- Links aus OSC 8 und die Auswahl fehlen im Nachbau.
- Gesammelte Aktualisierungen (Modus 2026) wirken sofort. Falls Programme dadurch flackern, kommt ein Zeitgeber dazu.
- Das erweiterte Tastaturprotokoll von Kitty ist aus.
