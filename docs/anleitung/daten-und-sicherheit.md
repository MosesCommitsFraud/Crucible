# Daten und Sicherheit

## Was auf deinem Rechner bleibt

Gespräche, Einstellungen und Dateistände liegen im [Datenordner](hintergrund.md#wo-die-daten-liegen). Crucible hat keinen eigenen Server, kein Konto und keine Telemetrie.

## Was den Rechner verlässt

| Wohin | Was | Wann |
|---|---|---|
| Anbieter deines Agenten | dein Gespräch und was der Agent liest | während er arbeitet, über sein eigenes Programm |
| GitHub, GitLab, Azure DevOps | Abfragen und deine Aktionen | wenn du mit Pull Requests und Issues arbeitest |
| GitHub | Abfrage nach einer neuen Version | kurz nach dem Start und alle vier Stunden |
| GitHub | Abfrage einer öffentlichen Preisliste, ohne Angaben über dich | wenn für ein Modell der Preis fehlt |
| Hersteller der Agenten | Abfrage nach neuen Versionen ihrer Programme | wenn die Prüfung eingeschaltet ist |
| Hugging Face und npm | Download zum Diktieren | beim ersten Mal, nach einem Druck auf das Mikrofon |
| Google | Download von Chrome for Testing | nur wenn kein Browser da ist und du ihn lädst |
| Open VSX | deine Suche nach Themes | nur wenn du suchst |

Dazu kommt, was du selbst einrichtest, etwa MCP-Server oder andere Rechner.

## Was Agenten dürfen

- In einem neuen Ordner arbeitet ein Agent erst, wenn du dem Ordner vertraust. Das kannst du in den Einstellungen des Projekts zurücknehmen.
- Die [Rechte](chat.md#rechte) gelten je Thread. Mit **Vollzugriff** kann ein Agent alles, was dein Benutzer kann. Crucible kann ihn dann nicht zurückhalten.
- Befehle, die ein Repository für neue Worktrees mitbringt, laufen erst nach deiner Genehmigung. Ändern sie sich, fragt Crucible neu.
- Der Browser, das Ändern von Issues und Pull Requests, VMs und lokale Modelle sind für Agenten aus, bis du sie einschaltest.

## Geheimnisse

Schreib Passwörter und Schlüssel nicht in den Chat. `/secret` übergibt sie außerhalb des Verlaufs. Sie liegen in privaten Dateien, die die Befehle dieses Agenten 24 Stunden lang lesen können.

## Verbindungen

- Der Daemon ist nur für deinen Benutzer erreichbar, über eine Pipe oder einen Socket. Er öffnet keinen Port.
- Andere Rechner erreicht Crucible nur über SSH. Einen unbekannten Schlüssel nimmt es nie ohne deine Bestätigung an.

## Updates

Das Verzeichnis der Versionen ist signiert. Crucible prüft Signatur, Größe und Hash, lehnt ältere Versionen ab und installiert erst auf Knopfdruck.

Eine Sicherheitslücke gefunden? So [meldest du sie](../../SECURITY.md).
