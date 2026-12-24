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
- Befehle an den Daemon, etwa eine Nachricht, schickt das Fenster nach einem Abbruch noch einmal, und der Daemon führt jeden nur einmal aus. Alles andere, etwa Commit, Push oder Merge, wiederholt es nicht von selbst. Ist die Verbindung wieder da, sagt ein Hinweis, was davon nie hinausging und was vielleicht nicht ankam. Er bleibt, bis man ihn schließt. Das gilt auch für den Daemon auf diesem Rechner. Abgebrochene Abfragen nennt er nicht.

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
- Was im Ordner eines Threads dort liegt, holt das Fenster in Stücken von höchstens 512 KB, wenn es gezeigt oder kopiert werden soll. Der Daemon dort prüft bei jedem Stück, dass die Datei in dem Ordner liegt. Ändert sie sich dabei, beginnt es von vorn. Gezeigtes bleibt nur, solange der Thread offen ist.
- Einen Ordner dort sucht man im Fenster aus, weil der Dialog des Systems ihn nicht kennt.
- Einen Rechner zu entfernen trennt nur die Verbindung. Dort bleibt alles, wie es ist.

## Wecken, Herunterfahren, Auslastung

**Entschieden** (Plan 7.8): Wecken per Wake-on-LAN, Herunterfahren und Neustart, mit Warnung bei laufenden Agenten.

**Abgeleitet:**

- Jeder Daemon nennt seine Auslastung und die Adressen seiner Netzwerkkarten. Das Fenster merkt sie sich, damit es einen schlafenden Rechner wecken kann.
- Das Fenster schickt das Paket selbst, weil der Daemon dort schläft. Es erreicht nur Rechner im selben Netz.
- Herunterfahren fragt das System in dessen eigenen Worten, mit `sudo` nur ohne Passwort. Crucible fragt nie nach einem.

## Übergabe eines Threads

**Entschieden** (Plan 7.8): protokollierter Wechsel der Zuständigkeit, Schreibrecht immer nur auf einer Seite, Geheimnisse bleiben am Ursprung.

**Abgeleitet:**

- Das Fenster trägt den Thread. Kein Daemon spricht mit einem anderen. Jede Übergabe hat eine Kennung, die beide Seiten behalten.
- Vier Schritte: Die Quelle sperrt den ruhenden Thread und packt ihn. Das Ziel prüft die Prüfsumme und das Repository, packt aus und legt den Thread gesperrt an. Dann gibt die Quelle ihn ab und bleibt nur noch lesbar. Erst danach gibt das Ziel ihn frei.
- Bricht es dazwischen ab, bleiben beide Seiten gesperrt, bis das Fenster die Kennung auf beiden Seiten abgeglichen hat. Vor der Abgabe kann die Quelle den Thread zurücknehmen.
- Mit kommen: die Commits ab dem Stand, den der Server kennt (als `git bundle`), und alles nicht Committete als Patch. Was Git ignoriert, etwa `.env`, bleibt.
- Das Ziel braucht dasselbe Repository als Projekt. Die Adressen auf dem Server werden verglichen, SSH und HTTPS gelten als gleich.
- Die Anbietersitzung zieht nicht mit. Am Ziel beginnt eine neue. Der Agent dort bekommt mit der ersten Nachricht einmal, was gesagt wurde, so wie der Nutzer es bestätigt hat. Der alte Verlauf und die Checkpoints bleiben am Ursprung.
- Im Fenster: Ziel, Projekt und Konto wählen, dann zeigt eine Vorschau Branch, Commits und Dateien. Die Zusammenfassung für den Agenten dort lässt sich vor dem Übergeben kürzen. Der Thread zeigt dann „Geht auf … weiter“ und nimmt keine Nachricht mehr an. Eine abgebrochene Übergabe zeigt „Abschließen“, wenn beide Seiten zu sehen sind, und „Zurücknehmen“, solange die Quelle den Thread noch nicht abgegeben hat.

## Die Seite „Umgebungen“

- Karte und Liste zeigen dieses Fenster und jeden Rechner mit dem Weg dorthin. Verknüpfungen zwischen Rechnern gibt es nicht, weil kein Daemon einen anderen kennt.
- Name, Symbol und „ausgeschaltet“ gehören dem Fenster. Ausgeschaltet trennt es die Verbindung und zeigt nichts von dem Rechner. Dort läuft alles weiter.
- Beim Hinzufügen bietet das Fenster die Namen aus `~/.ssh/config` und `~/.ssh/known_hosts` an. Es fragt dafür keinen Rechner.
- „Fernzugriff“ hat keinen Schalter für das Netz, denn der Daemon öffnet keinen Port. Die Seite nennt die Adresse für SSH.
- Die Lastverteilung ist aus, bis du sie einschaltest. Sie gilt für Projekte, deren Repository auf dem Server dasselbe ist, und nur für Rechner, die verbunden sind und das gewählte Konto haben. Das Fenster fragt beim Öffnen eines Threads alle Rechner nach ihrer Auslastung und rechnet: Vorliebe mal Prozessoren mal freier Anteil der CPU mal freier Anteil des Speichers. Sobald du etwas am neuen Thread wählst, bleibt er, wo er ist.

## VMs

**Entschieden** (Plan 7.9): libvirt, Bildschirm über VNC durch SSH, Rechte für Agenten je Maschine und VM standardmäßig aus.

**Abgeleitet:**

- Der Daemon fragt `virsh` und braucht dafür keine Bibliothek. Ohne Angabe gilt `qemu:///system`, `LIBVIRT_DEFAULT_URI` ändert das. Ist `virsh` nicht da, zeigt das Fenster für diesen Rechner keine VMs.
- Starten, Herunterfahren, Neustart und Snapshot anlegen gehen sofort. Hart ausschalten, Zurücksetzen und einen Snapshot löschen erst nach einer Rückfrage, die sagt, was verloren geht.
- Snapshots heißen `crucible-1`, `crucible-2` und so weiter, die vorhandenen anderen Namen bleiben.
- Namen, die `virsh` für eine Option halten könnte, nimmt der Daemon nicht an.
- Den Bildschirm reicht der Daemon des Rechners Byte für Byte durch seine Verbindung zum Fenster, auf einem eigenen Kanal wie ein Terminal. So geht er durch dieselbe SSH-Verbindung, und kein Port muss offen sein. Das Fenster spricht VNC selbst: ohne Passwort, mit rohen und kopierten Rechtecken und einer Größe, die sich ändern darf.
- „Darauf arbeiten“ fügt eine laufende VM als eigenen Rechner hinzu, über den Rechner, auf dem sie läuft: `server,anna@192.168.122.5`, wie `ssh -J`. Dort kommt derselbe Daemon hin wie auf jeden Rechner, dann gibt es Git, Checkpoints und Terminals. Den Schlüssel der VM fragt der Rechner davor ab, der Nutzer vergleicht ihn wie sonst. Den Benutzernamen schreibt der Nutzer selbst, nur die VM kennt ihn.
- Der Bildschirm wird zuerst nur gezeigt. Zeiger und Tasten gehen erst an die VM, wenn der Nutzer „Steuerung übernehmen“ drückt, und das Bild hat dann einen farbigen Rand.

## Regeln eines Rechners

Was ein Daemon von selbst tut (weitermachen nach einem Limit, erledigen, wach bleiben), gilt je Rechner. Die Seite „Threads“ zeigt es für alle verbundenen Rechner oder für einen und ändert nur die Regel, die man anfasst. Womit neue Threads anfangen, bleibt eine Einstellung dieses Rechners und gilt für alle, die sein Fenster benutzt.

## Maschinen

Eine Maschine ist ein Server, den der Nutzer von einem seiner Rechner aus betreut. Anders als eine Umgebung braucht sie keinen Daemon.

- Der Daemon des Rechners, zu dem sie gehört, fragt sie mit dem `ssh` des Systems, mit Schlüssel und ohne Rückfragen. Er öffnet dafür keinen Port und installiert dort nichts.
- Gefragt wird alle vier Sekunden, solange jemand die Seite ansieht, sonst alle 30 Sekunden. Was nicht antwortet, wird alle zehn Sekunden versucht. Ohne Maschinen fragt er nie.
- Geweckt, gestartet und ausgeschaltet wird nur auf einen Klick. Vor dem Herunterfahren, Neustarten und harten Ausschalten fragt das Fenster und nennt die VMs, die mit ausgehen.
- Agenten sehen von einer Maschine nichts, bis der Nutzer es für diese Maschine erlaubt, einzeln für Sehen, Befehle, Ein- und Ausschalten sowie Maus und Tastatur. Der Daemon prüft das bei jedem Aufruf. Vor jedem Herunterfahren, Neustarten und harten Ausschalten durch einen Agenten fragt er im Thread nach, und ohne Antwort geschieht nichts.
- Hat der Nutzer im Fenster die Steuerung eines Bildschirms übernommen, werden Eingaben von Agenten dort abgelehnt.
- „Arbeiten auf“ schickt den Agenten eines Threads auf eine Maschine oder eine ihrer VMs. Der Agent läuft weiter auf dem Rechner des Daemons und bekommt mit jeder Nachricht gesagt, wo er arbeiten soll. Darf er dort nichts ausführen oder gibt es die Maschine nicht mehr, soll er es sagen und nicht hier weitermachen.
- Passwörter für VNC bleiben beim Daemon, in einer Datei, die nur der Nutzer lesen kann. Das Fenster erfährt nur, dass es eines gibt.
- Die VMs, die libvirt auf den Rechnern selbst verwaltet, stehen auf derselben Seite darunter.

## Offen

- Threads eines Rechners lesen, der nicht erreichbar ist, nachdem das Fenster neu gestartet wurde.
- Suche in Nachrichten und fremden Projekten auf anderen Rechnern.

- Pakete, die den Daemon für Linux mitbringen.
- Vorschlag des passenden Projekts am Ziel nach der Adresse des Repositorys, statt nur bei einem einzigen Projekt.
- VNC mit Passwort und sparsamere Kodierungen als rohe Pixel. Windows-Gäste mit Daemon, Rechte für Agenten je Maschine und VM (#28).
