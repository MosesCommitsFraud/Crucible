# Pull Requests und Issues

Crucible zeigt die Pull Requests und Issues aller Projekte. Die Wege dorthin stehen unten in der Projektleiste.

## Einrichten

Crucible nutzt die Kommandozeile deines Hosters und deren Anmeldung.

| Hoster | Programm | Anmelden |
|---|---|---|
| GitHub | [`gh`](https://cli.github.com/) | `gh auth login` |
| GitLab | [`glab`](https://gitlab.com/gitlab-org/cli) | `glab auth login` |
| Azure DevOps | [`az`](https://learn.microsoft.com/cli/azure/install-azure-cli) mit `az extension add --name azure-devops` | `az login` |

Ob alles gefunden wurde, zeigt Einstellungen › Versionskontrolle & Issues. Für GitHub kannst du dort statt `gh` auch ein Token hinterlegen.

## Die Liste

![Pull Requests, oben die Gruppe „Braucht dich“](../bilder/pull-requests.webp)

Zuoberst steht **Braucht dich** mit dem Grund in der Zeile: Konflikte, fehlgeschlagene Checks, ein angefragtes Review oder „Bereit zum Mergen“. Zeigst du auf die Zeile, erscheint der passende Knopf.

## Ein Pull Request

![Beschreibung, Reviewer, Checks und Verlauf eines Pull Requests](../bilder/pull-request.webp)

Ein Satz unter dem Titel sagt, wie es steht. Darunter liegen Zusammenfassung, Verlauf, Code und Checks. Du kannst Zeilen kommentieren, ein Review abgeben, den Branch auschecken und mergen.

Kam seit dem Laden ein Commit dazu, lehnt GitHub den Merge ab. So mergst du nie etwas, das du nicht gesehen hast.

## Review-Leitfaden

![Ein Leitfaden erklärt die Änderung in Halten](../bilder/leitfaden.webp)

Bei großen Änderungen kann ein Agent einen Rundgang schreiben. Er erklärt den Code in Lesereihenfolge und nennt die Stellen, die du entscheiden musst. Du schaltest ihn unter Einstellungen › Versionskontrolle & Issues ein. Er ist noch eine Beta und verbraucht Kontingent.

## Issues

![Ein Issue mit Beschreibung und Kommentaren](../bilder/issue.webp)

**Daran arbeiten** beginnt einen Thread mit dem Issue als Aufgabe.

## Posteingang

![Der Posteingang mit einer Review-Anfrage, einer Erwähnung und einem fehlgeschlagenen Check](../bilder/posteingang.webp)

Hier stehen deine Benachrichtigungen von GitHub. Du filterst sie nach Art oder Repository und erledigst sie einzeln oder alle zusammen.
