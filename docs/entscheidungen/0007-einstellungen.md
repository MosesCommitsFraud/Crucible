# 0007: Einstellungen

Stand 20.12.2026. Anlass: Die Einstellungen wachsen. Sie sollen sich lesen wie ein Nachschlagewerk: nach Art geordnet, jede Zeile erklärt sich, und was noch fehlt, sagt das.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Ordnung

**Entschieden:**

- Anbieter, Versionsverwaltung mit Issues und Umgebungen haben je eine eigene Seite.

**Abgeleitet:**

- Die Liste der Seiten ist nach Art geordnet, mit einem Wort über jeder Art:
  - Allgemein: Darstellung, Mitteilungen, Tastenkürzel. Diese Art steht zuerst und braucht kein Wort.
  - Agenten: Anbieter, Nutzung.
  - Code: Projekte, Versionsverwaltung, Speicher.
  - Verbindungen: Umgebungen.
- Die Seite der Agenten heißt „Anbieter“, weil sie unter „Agenten“ steht und die Programme und Konten zeigt, nicht die Arbeit.
- Die Suche über alle Seiten bleibt und kennt auch die neuen Zeilen.

## Zeilen

**Abgeleitet:**

- Jede Zeile hat einen Namen, bei Bedarf einen Satz darunter und rechts die Wahl.
- Weicht eine Wahl vom Üblichen ab, steht links neben ihr ein Pfeil, der sie zurücksetzt. Sonst steht dort nichts. So sieht man beim Überfliegen, was man je verstellt hat.

## Versionsverwaltung

**Abgeleitet:**

- Die Seite zeigt die Programme, über die Crucible arbeitet: Git und die GitHub CLI, je mit Version. Fehlt eines, steht das dort mit einem Knopf zur Anleitung des Herstellers. Crucible installiert nichts selbst.
- Der Daemon fragt die Programme nach ihrer Version, wenn die Seite geöffnet wird. Er fragt nicht nach Anmeldungen, weil das ins Netz ginge.
- Issues und Pull Requests liest Crucible noch nicht. Die Seite sagt das und was bis dahin geht.

## Umgebungen

**Abgeleitet:**

- „Dieser Rechner“ zeigt das System, den Zustand der Verbindung, die Version des Daemons, seit wann er läuft und was er gerade tut.
- „Weitere Rechner“ sagt, dass ein Server als Umgebung noch folgt.
- Die Seite hat unten links in der Leiste einen eigenen Knopf, neben Nutzung und Einstellungen.

## Offen

- Anbieter als Liste mit Einzelheiten daneben: Status, Einrichtung, Konto, Umgebungsvariablen, Modelle.
- Vorgaben für Commits und Pull Requests, Anbieter der Repositories, Issue-Tracker.
- Weitere Rechner mit Art der Verbindung und Zustand.
