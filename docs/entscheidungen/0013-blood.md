# 0013: Backend in Rust, Blood später

**Auf diesem Branch aufgehoben, 23.12.2026:** `crucible-blood` baut das Backend zum Ausprobieren in Blood. Wie, steht in [blood.md](../blood.md). Für `main` gilt weiter, was hier steht.

Stand 22.12.2026. Gehört zu [Plan, Abschnitt 5](../plan.md#5-blood) und [Issue 11](https://github.com/MosesCommitsFraud/Crucible/issues/11).

**Entscheidung:** Das Backend entsteht vollständig in Rust. Blood ist zurückgestellt, aber nicht gestrichen: Später sind Versuche in Dev-Builds vorgesehen. Was ausgeliefert wird und im Alltag läuft, muss sicher sein und enthält deshalb kein Blood.

**Für die Arbeit heißt das:** Nichts wartet auf Blood. Was dafür vorgesehen war, kann sofort in Rust gebaut werden.

## Warum

Grundlage sind Doku und Repository von Blood 0.0.19, der ersten öffentlichen Version vom 22.12.2026. Mit Blood gebaut oder gemessen wurde nichts.

| Frage | Stand |
|---|---|
| Lizenz | MIT |
| Linux x64 | fertiges Paket, braucht Clang ab Version 16 |
| Windows x64 | experimentell, kein fertiges Paket. Der erste Compiler muss auf einem anderen System erzeugt werden |
| Dateien, JSON, Pipes, Threads, SQLite | laut Doku vorhanden, SQLite als eigener Nachbau |
| Speichersicherheit | Die Prüfung hat laut Projekt bekannte Lücken und lässt manche unsicheren Programme durch |
| Kryptografie und TLS | ungeprüft, laut Projekt nicht für den Produktiveinsatz |
| Stabilität | keine Rückwärtskompatibilität vor 1.0 |
| Reproduzierbar bauen | Version lässt sich festlegen, die Builds des Compilers sind nicht bytegenau gleich |

Dazu kommt: Der Nutzungs-Scan, der als erster Versuch gedacht war, läuft schon in Rust. Die [Messungen](../messungen.md) zeigen keine Stelle, die eine andere Sprache schneller machen würde. Langsam sind dort vor allem gestartete Prozesse.

Aus demselben Grund kommt auch keine andere zweite Sprache dazu, etwa Zig.

## Wann wieder hinschauen

**Versuch in einem Dev-Build,** wenn beides zutrifft:

1. Es gibt ein offizielles Paket für Windows x64.
2. Es gibt eine abgegrenzte Rechenarbeit, an der sich Blood mit der Rust-Version vergleichen lässt.

**In einer ausgelieferten Version** erst nach einer eigenen Entscheidung, und nur wenn zusätzlich gilt:

1. Die bekannten Lücken bei der Speichersicherheit sind geschlossen.
2. Es gibt stabile Versionen, die bestehenden Code nicht mehr brechen.
3. Der Versuch zeigt einen messbaren Vorteil gegenüber Rust.

Grenze und Stufen dafür stehen in [Plan, Abschnitt 5](../plan.md#5-blood).
