# Entwickeln

## Bauen

Du brauchst [Rust über rustup](https://rustup.rs) und mindestens einen [Agenten](anleitung/agenten.md). Die passende Rust-Version wählt das Repository selbst. Unter Linux kommt `libasound2-dev` dazu.

```sh
git clone https://github.com/MosesCommitsFraud/Crucible.git
cd Crucible
cargo build
./target/debug/crucible-desktop
```

`cargo build` baut App, Daemon und Kommandozeile zusammen. Die App startet den Daemon, der im selben Ordner liegt. Der erste Build dauert mehrere Minuten.

Mit der Umgebungsvariable `CRUCIBLE_DATA` nutzt Crucible einen anderen Datenordner. So probierst du etwas aus, ohne deine eigenen Threads anzufassen.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `apps/` | das Fenster, der Daemon, die Kommandozeile und das Setup für Windows |
| `crates/` | Protokoll, Regeln, Speicher, Verbindung und die Adapter für die Agenten |
| `ui/` | Theme, gemeinsame Bausteine und die Ansichten, gebaut mit [Rune](https://github.com/anomalyco/rune) |
| `blood/` | die zweite Fassung des Daemons, siehe [Blood](blood.md) |
| `xtask/` | Prüfungen, Bilder und Pakete |
| `tools/` | Versionen der Werkzeuge und kleine Skripte |
| `design/` | Logo, Icons und frühere Entwürfe |

## Vor einem Pull Request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask deps verify
cargo xtask beitraege
```

Die CI baut und testet auf Windows, Linux und macOS. Die Tests verbrauchen kein Kontingent. Prüfungen mit einem echten Modell sind mit `ignored` markiert und starten nur von Hand.

Commits nennen keinen Agenten als Autor oder Mitautor. `cargo xtask beitraege` prüft das und findet auch Pfade aus deinem Benutzerordner.

## Wenn sich das Aussehen ändert

`cargo xtask bilder` zeichnet jede Szene des Fensters hell und dunkel auf eine Seite, `bilder/index.html` im Zielordner von Cargo. Mit einem Wort dahinter, etwa `cargo xtask bilder settings`, nur die passenden.

Die Bilder in der README und der Anleitung stammen aus denselben Szenen. So entstehen sie neu:

```sh
cargo build -p crucible-desktop
python tools/guide_pictures.py
```

Einzelne zeichnest du mit ihrem Namen, etwa `python tools/guide_pictures.py nutzung themes`. Das Skript braucht [Pillow](https://pypi.org/project/pillow/).

## Pakete

`cargo xtask pakete` baut ein Paket für das System, auf dem du es aufrufst: ein Setup für Windows, AppImage und `.deb` für Linux oder eine App für macOS. Wie eine Version veröffentlicht wird, steht in [0012](entscheidungen/0012-updates.md).

`cargo run -p crucible-setup` zeigt unter Windows das Fenster des Setups und spielt die Installation nur vor.

## Neue Abhängigkeiten und fremde Arbeit

`deny.toml` legt fest, welche Lizenzen Bibliotheken haben dürfen. Übernimmst du Code, Icons, Schriften oder Bilder, kommen Herkunft und Lizenz in [tools/licenses.toml](../tools/licenses.toml).

Beim Bauen sammelt `crates/licenses` daraus und aus den Bibliotheken in `Cargo.lock` alle Lizenztexte. Die App zeigt sie unter Einstellungen › Über › Open-Source-Lizenzen. Eine eigene Datei mit Hinweisen gibt es nicht. Bringt eine Bibliothek keinen Lizenztext mit, bricht der Bau ab und nennt sie. Dann kommt für ihr Repository ein `[[library]]` in dieselbe Datei. `cargo xtask deps verify` prüft das für alle drei Systeme.
