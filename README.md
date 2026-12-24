<p align="center">
  <img src="design/final/icons/crucible-256.png" width="88" height="88" alt="Zeichen von Crucible">
</p>

<h1 align="center">Crucible</h1>

<p align="center">Eine Desktop-App für alle deine Coding-Agenten.</p>

<p align="center">
  <a href="https://github.com/MosesCommitsFraud/Crucible/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/README.md">Dokumentation</a> ·
  <a href="docs/anleitung/faq.md">Häufige Fragen</a> ·
  <a href="https://github.com/MosesCommitsFraud/Crucible/issues">Issues</a>
</p>

<p align="center">
  <img src="docs/bilder/crucible.webp" width="100%" alt="Crucible mit mehreren Threads: Ein Agent arbeitet an einem dunklen Modus, darüber stehen seine Aufgaben und Subagenten">
</p>

Crucible steuert die Agenten, die auf deinem Rechner installiert sind, und zeigt sie in einem Fenster. Mehrere arbeiten gleichzeitig, jeder auf Wunsch in seinem eigenen Worktree. Du siehst, wer fertig ist und wer dich braucht.

Es läuft mit Claude Code, Codex, OpenCode, fx, Grok Build, Kiro, Antigravity, Muse Code und Pi auf Windows, macOS und Linux.

> [!NOTE]
> Crucible ist jung und ändert sich schnell. Was als Nächstes kommt, steht in den [Issues](https://github.com/MosesCommitsFraud/Crucible/issues).

## Was du bekommst

- **Deine Abos.** Crucible verkauft keine Tokens. Es nutzt die Agenten, bei denen du schon angemeldet bist, auch mit mehreren Konten.
- **Agenten arbeiten weiter.** Sie laufen in einem Daemon. Du kannst das Fenster schließen und später nachsehen.
- **Der ganze Weg an einem Ort.** Issue, Agent, Diff, Commit, Pull Request, Checks und Merge, ohne die App zu wechseln.
- **Nichts geht verloren.** Vor jeder Runde sichert Crucible den Stand der Dateien. Du kannst jederzeit dorthin zurück.
- **Schnell.** Das Fenster ist nativ in Rust gebaut, ohne Browser-Engine. Wie schnell es ist, steht in den [Messungen](docs/messungen.md).
- **Offen.** Der Quelltext steht unter der [MIT-Lizenz](LICENSE).

### Änderungen prüfen

Sieh dir an, was eine Runde oder der ganze Branch geändert hat, und schreib Kommentare direkt an die Zeilen. Der Agent bekommt sie mit deiner nächsten Nachricht. [Mehr dazu](docs/anleitung/aenderungen.md)

![Änderungen eines Branches, alt und neu nebeneinander](docs/bilder/aenderungen.webp)

### Pull Requests und Issues

Alle Projekte stehen in einer Liste. Ganz oben steht, was dich braucht: ein fehlgeschlagener Check, ein offenes Review oder ein Pull Request, der sich mergen lässt. [Mehr dazu](docs/anleitung/pull-requests.md)

![Ein Pull Request mit Beschreibung, Checks, Verlauf und dem Knopf zum Mergen](docs/bilder/pull-request.webp)

### Limits und Kosten

Wie viel von deinen Limits übrig ist, wann sie neu beginnen und was die Arbeit nach API-Preisen gekostet hätte. [Mehr dazu](docs/anleitung/nutzung.md)

![Limits, Kosten und Verlauf der letzten 30 Tage](docs/bilder/nutzung.webp)

### Dein Aussehen

Ein helles und ein dunkles Theme, dazu zwölf aus Glas über einem gerasterten Bild. Eigene Themes gehen auch. [Mehr dazu](docs/anleitung/aussehen.md)

![Dasselbe Fenster in vier Themes: Alpenglow, Aurora, Ember und Cloudbreaker](docs/bilder/themes.webp)

Dazu kommen [Terminal, Dateien und ein Browser](docs/anleitung/werkzeuge.md) neben dem Chat, [Diktieren](docs/anleitung/chat.md#diktieren) auf dem eigenen Rechner und die [Arbeit auf anderen Rechnern](docs/anleitung/umgebungen.md) über SSH.

## Installieren

| System | Datei aus der [neuesten Version](https://github.com/MosesCommitsFraud/Crucible/releases/latest) |
|---|---|
| Windows (x64) | `…-setup.exe`, oder das Archiv `.zip` ohne Installation |
| macOS (Apple Silicon) | `….app.zip` |
| Linux (x64) | `….AppImage`, `.deb` oder das Archiv `.tar.gz` |

Windows und macOS warnen beim ersten Start, weil die Pakete nicht mit einem Zertifikat der Systeme signiert sind. [Was dann zu tun ist](docs/anleitung/installieren.md#warnung-beim-ersten-start)

Du brauchst mindestens einen Agenten, der installiert und angemeldet ist. Claude Code richtest du zum Beispiel so ein:

```sh
# macOS und Linux
curl -fsSL https://claude.ai/install.sh | bash
```

```powershell
# Windows
irm https://claude.ai/install.ps1 | iex
```

Starte danach einmal `claude` im Terminal und melde dich an. [Agenten einrichten](docs/anleitung/agenten.md) beschreibt es für alle anderen.

## Dokumentation

- [Installieren und erster Start](docs/anleitung/installieren.md)
- [Projekte und Threads](docs/anleitung/threads.md)
- [Chat, Rechte und Subagenten](docs/anleitung/chat.md)
- [Daten und Sicherheit](docs/anleitung/daten-und-sicherheit.md)
- [Tastenkürzel](docs/anleitung/tastenkuerzel.md)
- [Häufige Fragen](docs/anleitung/faq.md)

[Alle Seiten](docs/README.md)

## Mitarbeiten

Fehler und Wünsche gehören in die [Issues](https://github.com/MosesCommitsFraud/Crucible/issues). Wie du Crucible selbst baust und was vor einem Pull Request laufen muss, steht unter [Entwickeln](docs/entwickeln.md). Sicherheitslücken meldest du bitte [nicht öffentlich](SECURITY.md).

## Lizenz

Crucible steht unter der [MIT-Lizenz](LICENSE). Auf wessen Arbeit es aufbaut und woher Schriften, Icons und Bilder kommen, steht in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Die Namen und Logos der Agenten gehören ihren Inhabern. Crucible gehört zu keinem von ihnen.
