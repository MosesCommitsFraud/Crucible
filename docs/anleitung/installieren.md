# Installieren und erster Start

## Herunterladen

Die Pakete hängen an der [neuesten Version](https://github.com/MosesCommitsFraud/Crucible/releases/latest).

| System | Datei |
|---|---|
| Windows (x64) | `…-setup.exe`, oder das Archiv `.zip` ohne Installation |
| macOS (Apple Silicon) | `….app.zip` |
| Linux (x64) | `….AppImage`, `.deb` oder das Archiv `.tar.gz` |

Für andere Systeme kannst du Crucible [selbst bauen](../entwickeln.md#bauen).

## Warnung beim ersten Start

Die Pakete sind nicht mit einem Zertifikat von Microsoft oder Apple signiert. Deshalb warnen beide Systeme:

- **Windows:** Wähle „Weitere Informationen“ und dann „Trotzdem ausführen“.
- **macOS:** Gib die App unter Systemeinstellungen › Datenschutz & Sicherheit frei.

Ob eine Datei unverändert ist, zeigt der Vergleich mit `SHA256SUMS` aus derselben Version:

```powershell
Get-FileHash .\crucible-desktop-windows-x86_64-setup.exe
```

```sh
sha256sum crucible-desktop-linux-x86_64.AppImage
```

## Erster Start

![Die Willkommensseite mit gefundenen Agenten und der Suche nach Projekten](../bilder/willkommen.webp)

1. Crucible zeigt, welche [Agenten](agenten.md) es gefunden hat. Fehlt einer, richtest du ihn hier ein.
2. **Meine Projekte finden** liest auf Wunsch den Verlauf von Claude Code und Codex und schlägt die Ordner vor, in denen du gearbeitet hast.
3. **Starten** öffnet das Fenster. Mit dem Plus in der Projektleiste fügst du weitere Projekte hinzu.

Die Seite erreichst du später unter Einstellungen › Über.

Bevor ein Agent zum ersten Mal in einem Ordner arbeitet, fragt Crucible, ob du ihm vertraust. Der Agent liest und ändert dort Dateien und übernimmt Einstellungen, die darin liegen.

## Updates

Crucible sucht kurz nach dem Start und danach alle vier Stunden nach einer neuen Version. Es installiert nichts von selbst.

| Paket | Was beim Update passiert |
|---|---|
| Setup für Windows, AppImage | Crucible ersetzt sich auf Knopfdruck. Vor dem Neustart fragt es. |
| alle anderen | Crucible sagt Bescheid und öffnet die Seite der neuen Version. |

Agenten und Terminals laufen dabei weiter. Neue Versionen der Agenten zeigt Einstellungen › Anbieter.
