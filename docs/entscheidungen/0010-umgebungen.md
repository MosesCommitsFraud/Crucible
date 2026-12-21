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

## Im Fenster

**Entschieden** (Plan 7.8): Projekte und Threads des anderen Rechners stehen in derselben Seitenleiste, mit dem Symbol eines Rechners.

**Abgeleitet:**

- Das Fenster spricht mit jedem Daemon einzeln und setzt alles zu einer Liste zusammen. Kein Daemon weiß etwas von einem anderen.
- Projekte, Threads und Terminals haben überall eindeutige Kennungen. Daran erkennt das Fenster, welcher Daemon gemeint ist.
- Anbieter, Konten und Modelle sind die des Rechners, auf dem gearbeitet wird. Die Seiten „Anbieter“, „Nutzung“ und „Speicher“ zeigen nur diesen Rechner.
- Was nur hier geht, wird dort nicht angeboten: Ordner und Dateien in anderen Programmen öffnen, der Papierkorb, lokale Ports. Bilder lassen sich anhängen, andere Dateien von hier nicht.
- Einen Ordner dort sucht man im Fenster aus, weil der Dialog des Systems ihn nicht kennt.
- Einen Rechner zu entfernen trennt nur die Verbindung. Dort bleibt alles, wie es ist.

## VMs

**Entschieden** (Plan 7.9): libvirt, Bildschirm über VNC durch SSH, Rechte für Agenten je Maschine und VM standardmäßig aus.

**Abgeleitet:**

- Der Daemon fragt `virsh` und braucht dafür keine Bibliothek. Ohne Angabe gilt `qemu:///system`, `LIBVIRT_DEFAULT_URI` ändert das. Ist `virsh` nicht da, zeigt das Fenster für diesen Rechner keine VMs.
- Starten, Herunterfahren, Neustart und Snapshot anlegen gehen sofort. Hart ausschalten, Zurücksetzen und einen Snapshot löschen erst nach einer Rückfrage, die sagt, was verloren geht.
- Snapshots heißen `crucible-1`, `crucible-2` und so weiter, die vorhandenen anderen Namen bleiben.
- Namen, die `virsh` für eine Option halten könnte, nimmt der Daemon nicht an.

## Offen

- Threads eines Rechners lesen, der nicht erreichbar ist, nachdem das Fenster neu gestartet wurde.
- Suche in Nachrichten und fremden Projekten auf anderen Rechnern.

- Pakete, die den Daemon für Linux mitbringen.
- Bildschirm einer VM über VNC durch SSH und „Steuerung übernehmen“. Befehle in der VM, Gast-Daemon für „Arbeiten auf“, Rechte für Agenten (#28).
- Wecken, Herunterfahren und Übergabe eines Threads an einen anderen Rechner.
