# Sicherheit

Crucible startet Agenten, die auf deinem Rechner Befehle ausführen und Dateien ändern. Sicherheitslücken nehmen wir deshalb ernst.

## Eine Lücke melden

Bitte **nicht** als öffentliches Issue. Öffne im Repository den Tab [Security and quality](https://github.com/MosesCommitsFraud/Crucible/security) und wähle „Report a vulnerability“. Die Meldung sehen nur du und die Betreuer.

Fehlt der Knopf, öffne ein [Issue](https://github.com/MosesCommitsFraud/Crucible/issues/new), das nur um einen privaten Kontakt bittet und keine Einzelheiten nennt.

Hilfreich sind:

- die Version und das System (Einstellungen › Über, ein Druck auf die Version kopiert beides)
- die Schritte, mit denen sich das Problem zeigt
- was jemand damit anrichten könnte

Lass Zugangsdaten und private Inhalte aus Protokollen weg. Crucible ist ein kleines Projekt ohne feste Antwortzeiten und ohne Prämien. Veröffentliche die Lücke bitte erst, wenn es eine Version mit der Korrektur gibt.

## Welche Versionen Korrekturen bekommen

Nur die [neueste Version](https://github.com/MosesCommitsFraud/Crucible/releases/latest).

## Was als Lücke zählt

- Ein Agent umgeht die gewählten Rechte oder arbeitet in einem Ordner, dem du nicht vertraut hast.
- Ein anderer Benutzer des Rechners oder eine Webseite erreicht den Daemon.
- Zugangsdaten oder Geheimnisse landen in Protokollen, im Chat oder bei einem fremden Dienst.
- Ein Update lässt sich fälschen oder auf eine ältere Version zurückdrehen.
- Inhalte aus Issues, Pull Requests, Webseiten oder Dateien lösen ohne Klick eine Aktion aus.

Keine Lücke in Crucible:

- was ein Agent mit **Vollzugriff** tut. Er darf dann alles, was dein Benutzer darf.
- Fehler in den Programmen der Agenten selbst. Melde sie beim jeweiligen Anbieter.
- die Warnung von Windows und macOS beim ersten Start. Die Pakete sind [nicht mit einem Zertifikat der Systeme signiert](docs/anleitung/installieren.md#warnung-beim-ersten-start).

Wie Crucible mit Rechten, Daten und Updates umgeht, steht unter [Daten und Sicherheit](docs/anleitung/daten-und-sicherheit.md).
