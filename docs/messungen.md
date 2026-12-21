# Messungen

Stand der Zielwerte aus [Abschnitt 12 des Plans](plan.md#12-qualität).

## 21.12.2026, Windows, Browser (S4)

Gleicher Rechner, Release-Profil. Edge 159 ohne Fenster, eine Seite von 800 × 600 Punkten, die bei jedem Druck die Farbe wechselt. Bilder als JPEG mit Qualität 80. Gemessen vom Senden des Drucks bis zum entpackten Bild, das ihn zeigt, je 40 Drucke in drei Läufen; hier der schlechteste.

| Pixeldichte | Bild | Druck bis Bild, 50 % | 95 % | Entpacken, 50 % |
|---|---|---|---|---|
| 1 | 800 × 600, 6 kB | 8,3 ms | 19,4 ms | 0,9 ms |
| 2 | 1600 × 1200, 19 kB | 15,7 ms | 24,1 ms | 2,9 ms |

## 20.12.2026, Windows

AMD Ryzen 7 9800X3D, 62 GB, Windows 11 (10.0.26200), Skalierung 125 %. Dev-Profil, eigene Crates mit `opt-level=3`, Abhängigkeiten mit 2. Jeweils der schlechtere von zwei Läufen.

| Was | Ziel | 50 % | 95 % | 99 % |
|---|---|---|---|---|
| Thread wechseln, mit dem Weg zum Daemon und zurück | 50 ms | 8,0 ms | 35,5 ms | 64,0 ms |
| Tastendruck, Gespräch mit 120 Einträgen | 16 ms | 1,2 ms | 1,8 ms | 4,6 ms |
| Tastendruck, Gespräch mit 1200 Einträgen | 16 ms | 3,5 ms | 16,5 ms | 102,2 ms |
| Ein Bild, während acht Threads je 100 Wörter pro Sekunde schreiben | 16 ms | 1,7 ms | 2,2 ms | 2,5 ms |
| Scrollen in Änderungen mit 200 Zeilen | 16 ms | 1,6 ms | 2,2 ms | 3,4 ms |
| Scrollen in Änderungen mit 20.000 Zeilen | 16 ms | 3,1 ms | 4,0 ms | 4,6 ms |

Zwei Werte liegen am Rand über dem Ziel:

- **Thread wechseln:** Die langsamen Wechsel sind die, bei denen der Daemon gleichzeitig für den vorigen Thread Git und die lauschenden Programme abfragt. Unter Windows startet ein Prozess langsamer als auf dem Mac. Seit [#331](https://github.com/MosesCommitsFraud/Crucible/pull/331) wartet das Gespräch nicht mehr darauf, vorher lag schon die Mitte bei 75 ms.
- **Tastendruck im langen Gespräch:** Die langsamen fallen in die ersten Sekunden, nachdem der Zug mit 1200 Einträgen geendet hat. Der Daemon läuft im Test im selben Prozess und arbeitet dann noch. Danach war von 300 Tastendrücken keiner über 8 ms.

Die Liste der Threads legt seit [#372](https://github.com/MosesCommitsFraud/Crucible/pull/372) nur die Zeilen in Sicht an und zeichnet nur sie. Seit dem PR zu [#320](https://github.com/MosesCommitsFraud/Crucible/issues/320) baut sie auch nur diese auf. Was mit der Zahl der Threads noch wächst, ist ihr Sortieren und Zählen. Ein Bild, nachdem sich der Zustand geändert hat, Mitte von 100, Abhängigkeiten wie im Release:

| Threads in der Liste | alle Zeilen | nur in Sicht angelegt | nur in Sicht gebaut |
|---|---|---|---|
| 7 | 0,6 ms | 0,6 ms | 0,7 ms |
| 107 | 1,7 ms | 1,6 ms | 1,5 ms |
| 407 | 4,9 ms | 2,9 ms | 1,6 ms |
| 1607 | 22,5 ms | 9,3 ms | 2,1 ms |

Die letzten beiden Spalten sind zweimal gemessen, auch die vorletzte einmal neu: 3,1 und 10,0 ms. Unterschiede um 0,1 ms sind Rauschen.

Ein Bild ohne Änderung braucht bei 1607 Threads 0,2 statt 1,5 ms.

Im Dev-Profil prüft Rune zusätzlich, das kostet hier etwa die Hälfte der Zeit.

Im echten Fenster, Release-Profil, mit eigenem Datenordner und eigenem Daemon, ohne Projekte und Threads. Das Fenster zeigt die Seite für den ersten Start:

| Was | Ziel | Wert |
|---|---|---|
| Kaltstart, bis das Fenster sichtbar ist, der Daemon startet dabei mit | 500 ms | 229 ms, ein Lauf |
| Warmstart, bis das Fenster sichtbar ist | 500 ms | 31, 32 und 35 ms |
| Leerlauf über 30 s, Prozessorzeit | keine dauernde Last | Fenster 16 ms, Daemon 0 ms |
| Leerlauf über 30 s, Anteil an der Grafikkarte | keine dauernde Last | 0 % in sechs Stichproben |
| Daemon im Leerlauf, ohne Threads | 50 MB | 23 MB Arbeitssatz, 5 MB privat |
| Fenster, ohne Threads | | 113 MB Arbeitssatz, 154 MB privat |

„Sichtbar“ heißt, dass Windows das Fenster zeigt. Wann das erste Bild darin fertig ist, misst das nicht. Die Grafikkarte ist über die Zähler von Windows je Prozess abgelesen.

Dasselbe mit einem Projekt und zehn Threads darin, jeder mit drei Turns aus Gedanken, Werkzeugen und Antworten. Das Fenster zeigt das Projekt mit seinen Threads, geöffnet ist keiner:

| Was | Ziel | Wert |
|---|---|---|
| Kaltstart, bis das Fenster sichtbar ist | 500 ms | 268 ms, ein Lauf |
| Warmstart, bis das Fenster sichtbar ist | 500 ms | 24, 47 und 30 ms |
| Leerlauf über 30 s, Prozessorzeit | keine dauernde Last | Fenster 16 ms, Daemon 0 ms |
| Leerlauf über 30 s, Anteil an der Grafikkarte | keine dauernde Last | 0 % in sechs Stichproben |
| App mit 10 Threads | unter 300 MB | Fenster 114 MB Arbeitssatz (152 MB privat), Daemon 16 MB (6 MB privat) |

Die zehn Threads kosten das Fenster also so gut wie nichts, solange keiner offen ist. Einen Thread zu öffnen lädt sein Gespräch dazu; das ist hier nicht gemessen, weil die Messung das Fenster nicht bedient.

**Noch nicht gemessen:** Speicher mit einem geöffneten, langen Gespräch. Start bis zum ersten fertigen Bild. Linux fehlt ganz, der Mac mit dem richtigen Schritt.

## 19.12.2026, Mac

Die Zeiten je Bild in diesem Abschnitt sind zu hoch. Das Testfenster meldete damals jedem Bild die ganze Zeit seit dem Start des Tests statt 1/60 s, und was ein Bild kostet, hängt an dieser Zeit ([#334](https://github.com/MosesCommitsFraud/Crucible/issues/334)). Die Ziele waren auch so erreicht. Neu gemessen ist auf dem Mac noch nicht.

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

**Auf dem Mac noch nicht gemessen:** Start der App, Speicher der App mit zehn Threads und die GPU-Last im Leerlauf. Dafür braucht es ein echtes Fenster und das Release-Profil.

## Wiederholen

Nichts anderes dabei laufen lassen:

```sh
cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' -- --ignored measures --nocapture
```

Mit Abhängigkeiten wie im Release, also ohne die zusätzlichen Prüfungen von Rune:

```sh
cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' --config 'profile.dev.package."*".opt-level=3' --config 'profile.dev.package."*".debug-assertions=false' -- --ignored measures --nocapture
```

Für das echte Fenster: `cargo build --release`, dann das Fenster mit `CRUCIBLE_DATA` auf einen leeren Ordner starten. So bekommt es einen eigenen Daemon und fasst die eigene Installation nicht an. Danach `crucible stop` mit derselben Variable.

Für die Messung mit zehn Threads füllt ein Test den Ordner vorher über den Daemon, mit dem Agenten, der nur nachspricht. Der Ordner des Projekts muss ein Git-Repository sein:

```sh
CRUCIBLE_FILL=<leerer Datenordner> CRUCIBLE_FILL_ROOT=<Ordner des Projekts> cargo test -p crucibled --test daemon fill_a_data_folder -- --ignored
```
