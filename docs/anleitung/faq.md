# Häufige Fragen

### Kostet Crucible etwas?

Nein. Du brauchst nur das Abo oder den API-Schlüssel für deinen Agenten.

### Warum zeigt die Nutzung Kosten, obwohl ich ein Abo habe?

Das ist eine Schätzung nach API-Preisen und keine Rechnung. [Mehr dazu](nutzung.md#kosten-und-tokens)

### Kann ich das Fenster schließen, während ein Agent arbeitet?

Ja. Die Agenten laufen im [Daemon](hintergrund.md) weiter. Geht der Rechner in den Ruhezustand, pausieren sie.

### Warum warnt Windows oder macOS beim ersten Start?

Die Pakete sind nicht mit einem Zertifikat der Systeme signiert. [Was zu tun ist](installieren.md#warnung-beim-ersten-start)

### Crucible findet meinen Agenten nicht.

Öffne ein neues Terminal und prüfe, ob der [Befehl](agenten.md) dort startet. Wenn ja, trag seinen Pfad unter Einstellungen › Anbieter ein.

### Es werden keine Pull Requests angezeigt.

Prüfe im Terminal `gh auth status` (oder `glab auth status`). Danach hilft Einstellungen › Versionskontrolle & Issues mit „Scannen“.

### Kann ich Threads aus Claude Code oder Codex übernehmen?

Ja. Auf der Willkommensseite importierst du Projekte mit ihren Threads.

### Ein Agent hat etwas kaputt gemacht. Wie komme ich zurück?

Setze die Dateien auf den [Stand vor deiner Nachricht](aenderungen.md#zu-einem-früheren-stand-zurück) zurück.

### Gibt es Crucible für das Handy oder im Browser?

Nein, nur als Desktop-App.

### Welche fremde Arbeit steckt in Crucible?

Das steht unter Einstellungen › Über › Open-Source-Lizenzen: alle Bibliotheken, Schriften, Icons und Bilder mit ihren Lizenztexten.

![Die Seite mit den Open-Source-Lizenzen und einer Suche darüber](../bilder/lizenzen.webp)

### Wo melde ich einen Fehler?

In den [Issues](https://github.com/MosesCommitsFraud/Crucible/issues). Kopiere die Version unter Einstellungen › Über und häng das Ende von `crucible logs` an. Entferne vorher, was privat ist.
