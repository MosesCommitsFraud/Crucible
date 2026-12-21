# 0011: Der Browser

Stand 21.12.2026. Anlass: Plan 7.7, ein Browser, den der Nutzer und die Agenten gemeinsam bedienen.

- **Entschieden** heißt: ausdrücklich gewünscht.
- **Abgeleitet** heißt: daraus gefolgert. Darf ohne neue Grundsatzfrage angepasst werden.

## Gestreamt, nicht eingebettet

**Entschieden** (Plan 7.7): Der Daemon startet Chromium ohne Fenster und steuert es über CDP. Das Fenster zeigt die Bilder und schickt Maus und Tastatur zurück.

**Abgeleitet** aus Spike S4 ([Messungen](../messungen.md)): Vom Druck bis zum entpackten Bild vergehen lokal 8 ms in der Mitte und 24 ms bei 95 %, auch bei doppelter Pixeldichte. Das ist schnell genug, also gibt es keine eingebettete Engine für den lokalen Fall. Ein Weg für diesen Rechner, für Server und für Agenten.

## Wo er läuft

**Abgeleitet:**

- Jedes Projekt hat einen Browser im Daemon des Rechners, auf dem seine Threads arbeiten. `localhost` meint deshalb immer den Rechner des Agenten, auch auf einem Server.
- Jeder Browser hat sein eigenes Profil bei den Daten von Crucible, je Projekt. Anmeldungen bleiben bis zum nächsten Mal, mischen sich aber nicht zwischen Projekten.
- Crucible nimmt ein installiertes Chromium, Chrome oder Edge, oder das aus `CRUCIBLE_CHROMIUM`. Ist keins da, steht das im Tab.
- Der Browser startet beim ersten Öffnen und läuft weiter, solange der Daemon läuft.

## Im Fenster

**Abgeleitet:**

- Ein Tab „Browser“ neben Änderungen, Dateien und Kontext. Oben Zurück, Vor, Neu laden, die Adresse und ein neuer Tab. Hat der Browser mehrere Tabs, stehen sie darunter.
- Die Seite bekommt genau die Größe ihres Platzes und die Pixeldichte des Fensters, höchstens 2. Das Bild steht oben links in Punkten der Seite, so ist ein Punkt im Bild derselbe Punkt in der Seite.
- Eine Adresse ohne Schema wird für `localhost`, `127.0.0.1` und `*.localhost` zu `http://`, sonst zu `https://`.
- Ein Druck auf die Seite gibt ihr die Tastatur. Text geht als Text hinein, andere Tasten mit ihren Namen im Web, Kürzel mit ihren Modifikatoren. Das Rad scrollt die Seite.
- Bilder kommen als JPEG mit Qualität 80, wie in S4 gemessen.

## Offen

- Agenten: öffnen, Seitenstruktur lesen, klicken, tippen, warten, Skript, Bildschirmfoto. Dazu „Steuerung übernehmen“, solange ein Agent bedient.
- Temporäre Profile für selbstständige Agenten, Anmeldungen nur nach Freigabe teilen.
- Zoom, Gerätegrößen, hell und dunkel, Konsole und Netzwerkfehler.
- Chromium beim ersten Öffnen laden, wenn keins installiert ist.
- Erkannte lokale Ports öffnen sich im Browser der Arbeitsfläche.
- Den Browser nach einer Weile ohne Tab beenden.
