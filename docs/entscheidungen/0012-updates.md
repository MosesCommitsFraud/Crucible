# 0012: Updates der App

Stand 22.12.2026. Anlass: Plan 7.11 und Schritt 9 in [portierung.md](../portierung.md). Bisher gab es keine Updates.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.
- **Offen** heißt: Das muss der Besitzer des Repositorys entscheiden oder tun.

## Was geprüft wird

**Entschieden** (Plan 7.11): signiertes Manifest mit Version, Kanal, Plattform und Hash. Der Vertrauensanker kommt mit dem Programm. Ältere Angebote werden abgelehnt.

**Abgeleitet:**

- Das Manifest `latest.json` ist mit Ed25519 signiert. Die Signatur gilt für Programm, Kanal, laufende Nummer, Version, System, Größe und SHA-256. Die Adresse der Datei gehört nicht dazu, denn der Hash entscheidet, was gilt.
- Die öffentlichen Schlüssel stehen in `apps/desktop/update-keys.txt`. Steht dort keiner, sucht dieser Build nicht nach Updates, und das Fenster zeigt keinen Knopf dafür. Dasselbe gilt für Builds von Entwicklern.
- Mehrere Schlüssel sind erlaubt. So lässt sich einer ersetzen: Eine Version bringt den neuen zusätzlich mit, spätere Manifeste sind mit dem neuen signiert, und eine spätere Version lässt den alten weg.
- Jedes Manifest trägt eine laufende Nummer. Crucible merkt sich die höchste je Kanal und lehnt jede kleinere ab, auch nach einem Neustart.
- Der Download wird beim Laden geprüft und noch einmal, direkt bevor er läuft. Passt er nicht, wird er gelöscht.
- Geladen wird nur über HTTPS, mit den Zertifikaten des Systems. Weiterleitungen auf etwas anderes werden abgelehnt.
- Das Prüfen, Laden und Verifizieren macht `rune-update`, der Teil von Rune für Updates.

## Wie es abläuft

**Abgeleitet:**

- Crucible sucht kurz nach dem Start und danach alle vier Stunden. Es lädt und installiert nichts von selbst, sondern erst auf Knopfdruck. Vor dem Neustart fragt es.
- Kanäle sind „Stable“ und „Vorschau“. Wer von der Vorschau zurückwechselt, bekommt erst wieder etwas, wenn Stable neuer ist als die Vorschau. Zurück auf eine ältere Version geht Crucible nie.
- Unter Windows ersetzt das Setup das Programm, wenn das Setup es installiert hat. Ein AppImage wird in einem Schritt durch das neue ersetzt.
- Das Setup ist ein eigenes kleines Programm (`apps/setup`), hinter dem das Paket hängt. `cargo xtask pakete` setzt es an die Stelle des Programms, das Rune davorstellt. Von Hand gestartet zeigt es ein Fenster, in dem während der Installation das Zeichen gegossen wird. Mit Argumenten arbeitet es ohne Fenster, und so ruft es auch das Update aus Crucible heraus auf.
- Ein `.deb` bleibt Sache des Paketmanagers. Ein `.deb`, ein entpacktes Archiv und die App für macOS sagen nur Bescheid und öffnen die Seite der Version.
- Agenten und Terminals laufen beim Update weiter. Der Daemon läuft bei einer Installation aus dem Setup deshalb aus einer Kopie bei den Daten, wie schon beim AppImage. Das neue Fenster ersetzt ihn, sobald er nichts mehr zu tun hat. Läuft doch einer aus dem Ordner des Programms, bricht das Update ab.
- Die Daemons verbundener Rechner aktualisiert Crucible wie bisher beim Verbinden. Einen eigenen Schritt dafür gibt es nicht.

## Wie eine Version veröffentlicht wird

**Entschieden** (23.12.2026): Es gibt Pakete für Windows, macOS und Linux, gebaut von GitHub Actions. 0.1.0 sucht schon nach Updates. Der geheime Schlüssel liegt als Geheimnis in GitHub Actions.

**Abgeleitet:**

- Eine Version steigt in `Cargo.toml`, und was neu ist, steht in `docs/versionen/<Version>.md`. Dann löst der Tag `v<Version>` auf `main` den Workflow `release.yml` aus.
- Er baut und probiert die Pakete mit `packages.yml` auf allen drei Systemen. Erst wenn alle drei gut sind, prüft er die Hashes, signiert `latest.json` und legt alles zusammen an ein GitHub-Release. Bis alle Dateien da sind, bleibt es ein Entwurf.
- Von Hand gestartet, baut und probiert er nur.
- Der Schlüssel heißt `CRUCIBLE_UPDATE_SEED` und gehört zur Umgebung `release`. Dort kommen nur Tags `v*` hinein. Der Job, der ihn bekommt, nutzt keinen Zwischenspeicher aus anderen Läufen, und was er dafür baut, sieht den Schlüssel nicht.
- `rune-update-sign keygen --out <Datei>` erzeugt einen neuen. Wer den geheimen Teil hat, kann jedem Crucible ein Programm unterschieben, deshalb kommt er nie ins Repository. Der Besitzer bewahrt eine Kopie auf: Geht er verloren, nimmt keine installierte Version mehr ein Update an.
- Die Adresse `releases/latest/download/latest.json` ist der Kanal Stable.

## Offen

1. **Kanal Vorschau.** Er ist ein Release mit dem Tag `preview`, als Vorabversion markiert, an dem nur `latest.json` hängt. Das veröffentlicht noch kein Workflow.
2. **Signaturen der Systeme.** Ohne ein Zertifikat für Windows warnt SmartScreen beim ersten Setup. Ohne Developer ID kann sich die App unter macOS nicht selbst ersetzen.
3. **Ablauf.** Plan 7.11 will Manifeste, die ablaufen. Das Format von `rune-update` kennt das nicht. Wer das Netz kontrolliert, kann ein Update deshalb zurückhalten, aber kein altes oder fremdes unterschieben.
4. **Sicherung und Probestart** des Daemons aus Plan 7.11 fehlen noch.
