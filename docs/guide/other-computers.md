# Andere Rechner

Threads können auf einem anderen Rechner laufen, etwa einem Server. Sie stehen trotzdem im selben Fenster.

![Drei Rechner und die Verteilung neuer Threads](../images/environments.webp)

## Einen Rechner hinzufügen

Du brauchst einen SSH-Zugang mit Schlüssel. Crucible nutzt das `ssh` deines Systems mit deinen Einstellungen und fragt nie nach einem Passwort.

1. Öffne Einstellungen › Umgebungen und wähle **Umgebung hinzufügen**.
2. Gib die Adresse ein, zum Beispiel `anna@server`.
3. Kennt Crucible den Rechner noch nicht, zeigt es seinen Fingerabdruck. Vergleiche ihn und bestätige.
4. Crucible prüft den Rechner und richtet dort den Daemon ein.

Hat der andere Rechner ein anderes System oder einen anderen Prozessor, installierst du Crucible dort selbst. Die Seite sagt es dir.

Anbieter, Konten und Modelle sind die des anderen Rechners. Melde deine Agenten also auch dort an.

## Was dort anders ist

- Die Agenten arbeiten weiter, wenn die Verbindung abbricht. Crucible verbindet sich von selbst neu.
- Nach einem Abbruch sagt ein Hinweis, welche Aktionen vielleicht nicht ankamen, etwa ein Commit oder Push.
- Crucible öffnet keinen Port. Alles läuft über SSH.
- Zeigt ein Rechner plötzlich einen anderen Schlüssel, verbindet Crucible nicht.

Entfernst du einen Rechner, endet nur die Verbindung. Dort bleibt alles, wie es ist.

## Lastverteilung

Gibt es ein Projekt auf mehreren Rechnern, kann Crucible neue Threads dort starten, wo am meisten frei ist. Für jeden Rechner legst du fest, ob er bevorzugt wird oder nur auf deine Wahl hin arbeitet.

## Maschinen und VMs

![Ein Server mit Auslastung und seinen virtuellen Maschinen](../images/machines.webp)

Unter Einstellungen › Maschinen siehst du Auslastung und Zustand deiner Server. Du kannst sie per Wake-on-LAN aufwecken, herunterfahren und ihre virtuellen Maschinen starten. Agenten haben darauf keinen Zugriff, bis du ihn für jede Maschine erlaubst.
