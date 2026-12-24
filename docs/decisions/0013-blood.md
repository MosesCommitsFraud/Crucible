# 0013: Zwei Backends, Rust und Blood

**Entscheidung vom 23.12.2026:** Das Backend in Blood kommt auf `main` und steht dort neben dem in Rust. Es wird im eigenen Alltag benutzt, denn nur so zeigt sich, ob es taugt. Was es kann und wie man es baut, steht in [blood.md](../blood.md).

- **Das Backend in Rust bleibt.** Pakete, macOS, Linux, Updates und CI benutzen weiter nur dieses. Es ist der Rückweg und der Maßstab, an dem die Vergleiche das andere messen.
- **Jedes hat eigene Daten.** Threads des einen erscheinen im anderen nicht.
- **Beide sagen dasselbe.** Ändert sich etwas am Protokoll oder daran, was der Daemon tut, dann in beiden. Sonst stimmt die Fassung in Blood nicht mehr.
- **Bekannt und in Kauf genommen:** Blood ist vor 1.0, Windows gilt dort als experimentell, die Prüfung der Speichersicherheit hat Lücken. In ausgelieferte Pakete kommt es deshalb erst nach einer eigenen Entscheidung.

Entschieden wird danach, ob ein bis zwei Wochen Alltag ohne Datenverlust und Hänger vergehen, auch mit Codex, Freigaben und langen Läufen.

## Die Entscheidung davor

Was folgt, galt vom 22. bis zum 23.12.2026 und nennt die Gründe von damals.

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

Dazu kommt: Der Nutzungs-Scan, der als erster Versuch gedacht war, läuft schon in Rust. Die [Messungen](../measurements.md) zeigen keine Stelle, die eine andere Sprache schneller machen würde. Langsam sind dort vor allem gestartete Prozesse.

Aus demselben Grund kommt auch keine andere zweite Sprache dazu, etwa Zig.

## Wann wieder hinschauen

**Versuch in einem Dev-Build,** wenn beides zutrifft:

1. Es gibt ein offizielles Paket für Windows x64.
2. Es gibt eine abgegrenzte Rechenarbeit, an der sich Blood mit der Rust-Version vergleichen lässt.

**In einer ausgelieferten Version** erst nach einer eigenen Entscheidung, und nur wenn zusätzlich gilt:

1. Die bekannten Lücken bei der Speichersicherheit sind geschlossen.
2. Es gibt stabile Versionen, die bestehenden Code nicht mehr brechen.
3. Der Versuch zeigt einen messbaren Vorteil gegenüber Rust.
