# Messungen

Stand der Zielwerte aus [Abschnitt 12 des Plans](plan.md#12-qualität).

## 19.12.2026

Apple M4, 16 GB, macOS 27.2.1. Dev-Profil, eigene Crates mit `opt-level=3`, Abhängigkeiten mit 2. Jeweils der schlechtere von zwei Läufen.

| Was | Ziel | 50 % | 95 % | 99 % |
|---|---|---|---|---|
| Thread wechseln, mit dem Weg zum Daemon und zurück | 50 ms | 14,0 ms | 15,6 ms | 15,9 ms |
| Tastendruck, Gespräch mit 120 Einträgen | 16 ms | 9,6 ms | 11,6 ms | 11,7 ms |
| Tastendruck, Gespräch mit 1200 Einträgen | 16 ms | 7,1 ms | 8,9 ms | 9,3 ms |
| Ein Bild, während acht Threads je 100 Wörter pro Sekunde schreiben | 16 ms | 10,6 ms | 11,4 ms | 11,9 ms |
| Scrollen in Änderungen mit 200 Zeilen | 16 ms | 6,4 ms | 9,6 ms | 9,8 ms |
| Scrollen in Änderungen mit 20.000 Zeilen | 16 ms | 8,8 ms | 13,2 ms | 13,7 ms |

| Was | Ziel | Wert |
|---|---|---|
| Daemon im Leerlauf, ohne Threads | 50 MB | 10 MB (RSS), 0 % CPU |

Die Zeiten entstehen ohne echtes Fenster. Sie enthalten Eingabe, Aufbau und Layout, aber weder GPU noch Bildschirm.

**Noch nicht gemessen:** Start der App, Speicher der App mit zehn Threads und die GPU-Last im Leerlauf. Dafür braucht es ein echtes Fenster und das Release-Profil. Auf der Zielhardware unter Windows und Linux fehlt alles.

## Wiederholen

Nichts anderes dabei laufen lassen:

```sh
cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' -- --ignored measures --nocapture
```
