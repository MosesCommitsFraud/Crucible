# Terminal, Dateien und Browser

Rechts neben dem Chat liegt ein Panel mit Tabs. `Strg+Alt+B` blendet es ein und aus, `Strg+T` öffnet einen neuen Tab.

## Terminal

![Ein Terminal unter dem Chat mit laufenden Tests](../bilder/terminal.webp)

`Strg+J` öffnet das Terminal unter dem Chat, im Ordner des Threads. `Strg+N` öffnet darin ein weiteres, `Strg+D` teilt es. Programme laufen weiter, wenn du das Fenster schließt.

## Dateien

![Dateibaum und eine geöffnete Datei](../bilder/dateien.webp)

| Kürzel | Wirkung |
|---|---|
| `Strg+E` | Dateien ein- und ausblenden |
| `Strg+P` | zu einer Datei springen |
| `Strg+Umschalt+F` | in allen Dateien suchen |
| `Strg+O` | den Ordner in deinem Editor öffnen |

Dateien lassen sich hier auch bearbeiten. Markdown, Bilder, PDFs, Tabellen, Notebooks und Videos haben eine Vorschau.

## Browser

![Eine lokale Webseite neben dem Chat](../bilder/browser.webp)

`Strg+Umschalt+J` öffnet den Browser. Er läuft dort, wo der Agent arbeitet. `localhost` meint also immer den richtigen Rechner. Jedes Projekt hat ein eigenes Profil, deine Anmeldungen mischen sich nicht.

Crucible nutzt ein installiertes Chrome, Chromium oder Edge. Fehlt eines, bietet der Tab an, eine eigene Kopie zu laden.

Agenten dürfen den Browser erst benutzen, wenn du es unter Einstellungen › Browser erlaubst. Sie arbeiten dann mit deinen Anmeldungen in diesem Projekt. **Steuerung übernehmen** hält sie an, solange du selbst klickst.

## Info-Karte

Oben rechts im Chat stehen Rechner, Branch, Änderungen, Aktionen, Kontext und Limits. Was sie zeigt, wählst du mit einem Rechtsklick.

## Befehlspalette

![Die Befehlspalette mit Aktionen und Kürzeln](../bilder/befehle.webp)

`Strg+K` findet Befehle, Projekte und Threads.

## MCP-Server und Werkzeuge

Unter Einstellungen › Werkzeuge trägst du MCP-Server ein, die jeder Agent bekommt. Server aus den Konfigurationen deiner Agenten kannst du übernehmen.

Dort legst du auch fest, was Agenten über Crucible selbst tun dürfen, etwa Threads starten oder Issues ändern. Heikle Gruppen sind aus, bis du sie einschaltest.
