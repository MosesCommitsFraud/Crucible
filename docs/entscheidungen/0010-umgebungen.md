# 0010: Andere Rechner

Stand 20.12.2026. Anlass: Projekte und Threads sollen auch auf einem anderen Rechner laufen, etwa einem Server, und im selben Fenster stehen.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Der Weg dorthin

**Entschieden** (Plan 7.8): über SSH, mit bestätigtem Hostschlüssel, unter dem eigenen Benutzer, ohne weiteren offenen Port.

**Abgeleitet:**

- Das `ssh` des Systems verbindet, mit den Einstellungen, Schlüsseln und Namen des Nutzers. Crucible bringt kein eigenes mit und fragt nie nach einem Passwort. Wer nur mit Passwort hineinkommt, richtet zuerst einen Schlüssel ein.
- Auf dem anderen Rechner läuft `crucibled relay`. Es startet den Daemon, falls keiner läuft, und reicht alles zwischen SSH und dessen Socket durch. Damit spricht das Fenster mit jedem Daemon dasselbe Protokoll, und der Daemon läuft weiter, wenn die Verbindung endet.
- Was eine Anmelde-Shell vorher ausgibt, wird bis zu einer Kennzeile übersprungen.
- Den Suchpfad für die Agenten nimmt `relay` aus der Anmelde-Shell des Nutzers, weil ein Befehl über SSH ihn nicht bekommt.
- Bricht die Verbindung ab, wird sie mit wachsendem Abstand neu versucht, höchstens alle 30 Sekunden.

## Der Schlüssel des Rechners

**Abgeleitet:**

- SSH darf einen unbekannten Schlüssel nie selbst annehmen. Crucible holt ihn, zeigt den Fingerabdruck, und erst nach der Bestätigung gilt genau dieser.
- Bestätigte Schlüssel stehen in einer eigenen Datei bei den Daten von Crucible. Die Datei des Nutzers wird gelesen, aber nicht geändert.
- Zeigt ein Rechner einen anderen Schlüssel als früher, verbindet Crucible nicht und bietet auch keinen Knopf an, der das übergeht.
- Führt der Weg über einen weiteren Rechner, kann nur `ssh` selbst den Schlüssel holen. Dann muss man sich einmal im Terminal verbinden.

## Der Daemon auf dem anderen Rechner

**Abgeleitet:**

- Vor dem Einrichten wird geprüft: System, Bauart, freier Platz, ob ein Daemon da ist, ob man als Root angemeldet ist und ob das System beim Abmelden alles beendet (`KillUserProcesses` ohne Lingering).
- Er kommt nach `~/.local/share/Crucible/bin`. Die neue Datei ersetzt die alte erst, wenn sie dort ihre Version nennen konnte.
- Crucible kann nur Programme hinlegen, die es dabei hat: für denselben Bautyp das eigene, für andere eine Datei wie `crucibled-linux-x86_64` neben dem Programm. Fehlt sie, sagt die Seite, dass man Crucible dort selbst installiert.

## Offen

- Pakete, die den Daemon für Linux mitbringen.
- Wecken, Herunterfahren und Übergabe eines Threads an einen anderen Rechner.
