//! Other words for what can be set, so that the search finds it by them too. They are those of T3 Code, in both
//! languages, see tools/licenses.toml.

use super::super::Page;

/// By the key of the line on its page.
const LINES: &[(&str, &str, &str)] = &[
    (
        "wanted/rows/notices",
        "notification sound alert completion input approval desktop",
        "benachrichtigung ton hinweis abschluss eingabe genehmigung desktop",
    ),
    (
        "wanted/rows/notices-inside",
        "notification toast popup completion input approval failure",
        "benachrichtigung toast popup abschluss eingabe genehmigung fehler",
    ),
    (
        "list/rows/folders/grouping",
        "beta folders project tree classic sidebar",
        "beta ordner projektbaum klassische seitenleiste",
    ),
    (
        "list/rows/folders/nested/inner/two-lines",
        "beta boring sidebar folder rows multiline branch pull request details",
        "beta schlichte seitenleiste ordner zeilen mehrzeilig branch pull request details",
    ),
    (
        "list/rows/joined",
        "combine matching repositories environments sidebar",
        "gleiche repositorys zusammenfassen umgebungen seitenleiste",
    ),
    (
        "list/rows/order",
        "sort projects sidebar manual created recent",
        "projekte sortieren seitenleiste manuell erstellt zuletzt",
    ),
    (
        "list/rows/working",
        "hide fold running monitoring threads inbox sidebar shelf",
        "ausblenden einklappen laufende überwachende threads posteingang seitenleiste in arbeit ablage",
    ),
    ("sure/rows/unpin", "ask before thread pinned section", "vorher fragen thread angeheftet bereich"),
    (
        "sure/rows/archive",
        "ask before thread second click inline action",
        "vorher fragen thread zweiter klick inline aktion",
    ),
    ("sure/rows/delete", "ask before thread chat history", "vorher fragen thread chatverlauf"),
    (
        "sure/rows/terminal",
        "ask before delete stop process shell console history",
        "vorher fragen beenden prozess stoppen shell konsole verlauf",
    ),
    (
        "sure/rows/quits",
        "confirmation desktop app exit direct hold double click press twice",
        "bestätigung desktop app beenden direkt halten doppelklick zweimal drücken",
    ),
    (
        "speech/rows/language",
        "locale translation english deutsch german español spanish français french português portuguese \
         brasil brazilian chinese 中文 japanese 日本語 korean 한국어 russian русский swedish svenska sprache idioma \
         langue 语言 言語 언어 язык",
        "locale translation english deutsch german español spanish français french português portuguese \
         brasil brazilian chinese 中文 japanese 日本語 korean 한국어 russian русский schwedisch swedish svenska \
         sprache idioma langue 语言 言語 언어 язык",
    ),
    (
        "speech/rows/hours",
        "timestamp clock locale system browser os 12 hour 24",
        "zeitstempel uhr gebietsschema system browser betriebssystem 12 stunden 24",
    ),
    (
        "upkeep/rows/every",
        "refresh availability versions auth state models background probes seconds off",
        "aktualisieren verfügbarkeit versionen anmeldestatus modelle hintergrund prüfungen sekunden aus",
    ),
    (
        "upkeep/rows/updates",
        "installed cli versions newer available codex claude cursor grok fx kiro opencode",
        "installierte cli versionen neuer verfügbar codex claude cursor grok fx kiro opencode",
    ),
    (
        "upkeep/rows/compact-idle",
        "claude context compaction idle cache tokens usage summary resume",
        "claude kontext komprimierung inaktiv cache tokens nutzung zusammenfassung fortsetzen",
    ),
    ("looks/scheme", "appearance light dark system mode", "darstellung hell dunkel system modus"),
    (
        "looks/cards",
        "appearance colors palette custom import",
        "darstellung farben palette benutzerdefiniert import",
    ),
    (
        "interface/rows/chat-width",
        "wide full width column layout messages composer monitor",
        "breit volle breite spalte layout nachrichten eingabefeld monitor",
    ),
    (
        "interface/rows/page-width",
        "wide full width inline page render chart dashboard artifact centered",
        "breit volle breite inline seite rendern diagramm dashboard artefakt zentriert",
    ),
    (
        "interface/rows/thread-details",
        "customize show hide panel card environment editor scripts branch pull request git changes servers \
         lineage usage limits 5 hour weekly quota tokens context window",
        "anpassen anzeigen ausblenden panel karte umgebung editor skripte branch pull request git änderungen \
         server automatisierungen herkunft nutzung limits 5 stunden wöchentlich kontingent tokens \
         kontextfenster",
    ),
    (
        "interface/rows/thread-rows",
        "customize layout sidebar thread row card line branch worktree environment machine project pull \
         request issues terminals agents hide move",
        "anpassen layout seitenleiste thread zeile karte branch worktree umgebung rechner projekt pull \
         request issues terminals agenten ausblenden verschieben",
    ),
    (
        "interface/rows/effort",
        "reasoning effort thinking bars graph word label level composer",
        "reasoning aufwand denken balken grafik wort bezeichnung stufe eingabefeld",
    ),
    (
        "interface/rows/math",
        "latex tex katex equations formulas markdown",
        "latex tex katex gleichungen formeln markdown",
    ),
    ("type/rows/font", "typography family size system sans", "typografie schriftart größe system sans"),
    (
        "type/rows/prompt-font",
        "typography family size composer input",
        "typografie schriftart größe eingabefeld eingabe",
    ),
    (
        "type/rows/code-font",
        "typography family size monospace code blocks diffs file previews",
        "typografie schriftart größe monospace codeblöcke diffs dateivorschauen",
    ),
    (
        "type/rows/terminal-font",
        "typography family size monospace output",
        "typografie schriftart größe monospace ausgabe",
    ),
    (
        "type/rows/wrap",
        "long lines code blocks diffs file previews",
        "lange zeilen codeblöcke diffs dateivorschauen umbruch",
    ),
    (
        "type/rows/more/apart",
        "typography advanced prompt code terminal font family size individually",
        "typografie erweitert prompt code terminal schriftart größe einzeln",
    ),
    (
        "type/rows/more/smoothing",
        "typography text grayscale anti aliasing macos thin",
        "typografie text graustufen kantenglättung macos dünn",
    ),
    (
        "composer/rows/rich-text",
        "composer rich text bold italic markdown styled wysiwyg",
        "eingabefeld rich text fett kursiv markdown formatiert wysiwyg",
    ),
    (
        "composer/rows/sends",
        "enter return command ctrl multiline prompt new line composer",
        "enter return befehl strg ctrl mehrzeilig prompt neue zeile eingabefeld",
    ),
    ("composer/rows/more/skills", "command menu dollar $ slash /", "befehlsmenü dollar $ slash /"),
    (
        "follow-ups/rows/follows",
        "queue steer running turn send default behavior composer",
        "warteschlange einreihen umlenken laufende runde senden standardverhalten eingabefeld",
    ),
    (
        "beside/rows/opens",
        "subagent side chat linked thread click right panel main view command ctrl middle",
        "subagent nebenchat verknüpfter thread klick rechte leiste seitenleiste hauptansicht befehl strg \
         mittelklick",
    ),
    (
        "activity/rows/calls",
        "hide tool calls commands edits searches work log activity quiet chat zen final answers only",
        "tool-aufrufe ausblenden befehle bearbeitungen suchen arbeitsprotokoll aktivität ruhiger chat zen nur \
         endgültige antworten",
    ),
    (
        "screen-reader/rows/aloud",
        "accessibility a11y screen reader nvda jaws voiceover orca narrator speech announce read aloud \
         messages activity steps",
        "barrierefreiheit a11y screenreader nvda jaws voiceover orca sprachausgabe ansagen vorlesen \
         nachrichten aktivität schritte",
    ),
    (
        "screen-reader/rows/title-says",
        "accessibility a11y screen reader nvda jaws voiceover orca narrator window title tab alt taskbar \
         thread status order working approval",
        "barrierefreiheit a11y screenreader nvda jaws voiceover orca sprachausgabe fenstertitel tab-titel alt \
         tab taskleiste thread status reihenfolge arbeitet genehmigung",
    ),
    (
        "diffs/rows/layout",
        "stacked split side by unified inline view",
        "untereinander nebeneinander geteilt vereinheitlicht inline ansicht",
    ),
    (
        "diffs/rows/space",
        "diff ignore spaces edits default",
        "diff leerzeichen ignorieren bearbeitungen standard",
    ),
    (
        "diffs/rows/folded",
        "collapsed expanded collapse expand files pull request pr code tab",
        "eingeklappt ausgeklappt einklappen ausklappen dateien pull request pr code tab",
    ),
    (
        "diffs/rows/colours",
        "red green blue orange additions deletions changes counts palette colorblind",
        "rot grün blau orange hinzufügungen löschungen änderungen anzahl palette farbenblind",
    ),
    (
        "diffs/rows/eager",
        "proactive automatically open diff pull request pr right panel agent completion",
        "proaktiv automatisch öffnen diff pull request pr rechter bereich agent abschluss",
    ),
    (
        "limits/rows/resume",
        "usage quota rate limit reset recover continue",
        "nutzung kontingent rate limit zurücksetzen wiederherstellen fortsetzen",
    ),
    (
        "limits/rows/put-off",
        "usage quota rate limit reset wake recover continue",
        "nutzung kontingent rate limit zurücksetzen aufwecken wiederherstellen fortsetzen",
    ),
    (
        "settling/rows/merged",
        "pull request merge closed automatically sidebar",
        "pull request merge geschlossen automatisch seitenleiste",
    ),
    (
        "settling/rows/idle",
        "sidebar inactivity days no activity automatically thread timeout",
        "seitenleiste inaktivität tage keine aktivität automatisch thread zeitlimit",
    ),
    (
        "background/rows/chores",
        "balanced performance battery saver advanced git fetch provider health refresh host power monitor \
         idle policy automatic remote branch background credentials security keys seconds off",
        "ausgewogen leistung akku sparen erweitert git fetch anbieter zustand aktualisieren host energie \
         überwachen inaktiv richtlinie automatisch remote branch hintergrund zugangsdaten \
         sicherheitsschlüssel sekunden aus",
    ),
    (
        "background/rows/carry-on",
        "resume running active interrupted work restart reboot machine crash desktop update automatically",
        "fortsetzen laufende aktive unterbrochene arbeit neustart rechner absturz desktop update automatisch",
    ),
    (
        "background/rows/awake",
        "caffeinate sleep prevent stay awake power laptop lid inhibit",
        "caffeinate ruhezustand verhindern wach bleiben energie laptop deckel inhibit",
    ),
    (
        "new-projects/rows/adds-in",
        "base directory folder browser path home",
        "basisverzeichnis ordner browser pfad home",
    ),
    (
        "new-projects/rows/by-host",
        "ghq clone destination host owner repository root layout",
        "ghq klonen ziel host besitzer repository wurzel layout",
    ),
    (
        "new-threads/rows/start-model",
        "new thread project provider reasoning effort",
        "neuer thread projekt anbieter reasoning aufwand",
    ),
    (
        "new-threads/rows/fallback",
        "fallback agent provider out of usage new threads",
        "ausweich agent anbieter nutzung aufgebraucht neue threads",
    ),
    (
        "new-threads/rows/mode",
        "new thread default runtime mode supervised approvals auto accept edits full access",
        "neuer thread standard laufzeitmodus beaufsichtigt genehmigungen änderungen automatisch annehmen \
         vollzugriff",
    ),
    (
        "new-threads/rows/start-apart",
        "default workspace mode draft local worktree",
        "standard arbeitsbereich modus entwurf lokal worktree",
    ),
    (
        "snooze/rows/snooze-options",
        "snooze presets times later tonight tomorrow next week remind",
        "zurückstellen vorlagen zeiten später heute abend morgen nächste woche erinnern",
    ),
    (
        "writing/rows/writer-model",
        "generated thread titles source control content default provider",
        "generierte thread-titel versionskontrolle inhalt standard anbieter",
    ),
    (
        "writing/rows/more/title-words",
        "generated thread titles prompt custom style naming rename regenerate",
        "generierte thread-titel prompt benutzerdefiniert stil benennung umbenennen neu generieren",
    ),
    (
        "writing/rows/more/pace",
        "output token paragraph buffered wait turn legacy",
        "ausgabe token absatz gepuffert warten turn runde legacy",
    ),
    (
        "access/rows/agents",
        "allow disable enable open drive preview tools sessions project override",
        "erlauben deaktivieren aktivieren öffnen steuern vorschau tools sitzungen projekt überschreiben",
    ),
    (
        "browsing/rows/open-links",
        "links default browser in-app external open",
        "links standardbrowser in-app-browser extern öffnen",
    ),
    (
        "browsing/rows/floats",
        "agent opens browser device simulator pop into view hide",
        "agent öffnet browser gerät simulator einblenden ausblenden",
    ),
    (
        "browsing/rows/engine",
        "address bar duckduckgo google bing brave kagi ecosia custom url",
        "adressleiste duckduckgo google bing brave kagi ecosia eigene url",
    ),
    (
        "browsing/rows/more/size",
        "preview size width height device desktop mobile rotate",
        "vorschau größe breite höhe gerät desktop mobil drehen",
    ),
    (
        "browsing/rows/more/new-zoom",
        "preview page scale tabs percent",
        "vorschau seite skalierung tabs prozent",
    ),
    (
        "browsing/rows/more/new-colors",
        "preview color scheme light dark system os",
        "vorschau farbschema hell dunkel system betriebssystem",
    ),
    (
        "creation/rows/place",
        "worktree location folder directory path drive external disk",
        "worktree speicherort ordner verzeichnis pfad laufwerk externe festplatte",
    ),
    (
        "creation/rows/remote",
        "new worktrees start remote origin latest fetched branch local",
        "neue worktrees starten remote origin neuester gefetchter branch lokal",
    ),
    (
        "creation/rows/more/submodules",
        "git submodule init recursive top-level none worktree",
        "git submodule init rekursiv oberste ebene keine worktree",
    ),
    (
        "clearing/rows/deleted",
        "Delete worktrees with deleted threads disk storage automatic archived old inactive merged settled \
         unchanged retention days project inherit off custom",
        "Worktrees gelöschter Threads löschen festplatte speicher automatisch gelöscht archivierte alt \
         inaktiv gemergt erledigt unverändert aufbewahrung tage projekt erben aus benutzerdefiniert",
    ),
    (
        "artifacts/rows/shots",
        "disk storage delete old browser artifacts screenshots captures rotated logs cleanup retention",
        "festplatte speicher löschen alte browser-artefakte bildschirmfotos aufnahmen rotierte logs \
         bereinigung aufbewahrung",
    ),
    (
        "artifacts/rows/logs",
        "disk storage delete old browser artifacts screenshots captures rotated logs cleanup retention",
        "festplatte speicher löschen alte browser-artefakte bildschirmfotos aufnahmen rotierte logs \
         bereinigung aufbewahrung",
    ),
    (
        "clear/rows/now",
        "storage cleanup run now results report removed kept failed",
        "speicher bereinigung jetzt ausführen ergebnisse bericht entfernt behalten fehlgeschlagen",
    ),
    (
        "branches/rows/naming",
        "static semantic prefix custom prompt instructions feat fix refactor chore",
        "statisch semantisch präfix eigener prompt anweisungen feat fix refactor chore",
    ),
    (
        "repos/rows/pull",
        "auto pull default branch current checkout fast forward upstream",
        "automatisch pullen standard-branch aktueller checkout fast forward upstream",
    ),
    (
        "repos/rows/way",
        "pull request merge squash rebase last selected",
        "pull request merge squash rebase zuletzt gewählt",
    ),
    (
        "commits/rows/style",
        "repository conventions conventional commits custom instructions commit messages change pr pull \
         request merge titles descriptions body style prompt write my own",
        "repository konventionen conventional commits eigene anweisungen commit-nachrichten änderung pr pull \
         request merge titel beschreibungen text stil prompt selbst schreiben",
    ),
    (
        "commits/rows/more/templates",
        "repository pr pull request merge change description structure",
        "repository pr pull request merge änderungsanfrage beschreibung struktur",
    ),
    (
        "commits/rows/more/forge-writer",
        "override generated commit change request pr titles descriptions branch bookmark",
        "überschreiben generiert commit änderungsanfrage pr titel beschreibungen branch bookmark",
    ),
    (
        "commits/rows/guides",
        "pull request pr guided review guide tour beta experimental",
        "pull request pr geführtes review leitfaden tour beta experimentell",
    ),
    (
        "commits/rows/guide-writer",
        "pull request pr guided review guide brief maintainer",
        "pull request pr geführtes review leitfaden kurzfassung maintainer",
    ),
    (
        "commits/rows/guide-words",
        "pull request pr guided review guide preferences taste prompt custom",
        "pull request pr geführtes review leitfaden vorlieben geschmack prompt eigener",
    ),
    (
        "servers/head/top/add",
        "tools mcp server add edit remove turn on off connector command url headers import servers claude \
         codex grok cursor kiro antigravity fx config",
        "tools werkzeuge mcp server hinzufügen bearbeiten entfernen einschalten ausschalten connector befehl \
         url header importieren claude codex grok cursor kiro antigravity fx konfiguration",
    ),
    (
        "environments/head/add",
        "add pair backend host code ssh config agent tunnel saved",
        "hinzufügen koppeln backend host code ssh konfiguration agent tunnel gespeichert",
    ),
    (
        "balance/rows/head",
        "automatic machine environment resources cpu memory capacity preference weight shared projects",
        "automatisch rechner umgebung ressourcen cpu speicher kapazität präferenz gewichtung gemeinsame \
         projekte",
    ),
    (
        "access/rows/network",
        "expose backend remote pairing local machine interfaces host restart",
        "backend freigeben remote kopplung lokaler rechner schnittstellen host neustart",
    ),
    (
        "secret-providers",
        "1password vault credentials api key new op cli account",
        "1password tresor zugangsdaten api-schlüssel neu op cli konto",
    ),
    (
        "generators",
        "model api key openai openrouter anthropic ollama lm studio custom endpoint base url thread titles \
         commit messages",
        "modell api api-schlüssel openai openrouter anthropic ollama lm studio eigener endpunkt basis-url \
         thread-titel commit-nachrichten",
    ),
    (
        "archive",
        "restore reopen deleted history projects",
        "wiederherstellen wieder öffnen gelöscht verlauf projekte",
    ),
    (
        "about/which/version",
        "about check for updates download install upgrade release",
        "info nach updates suchen herunterladen installieren upgrade version",
    ),
    (
        "app/rows/track",
        "release channel stable latest nightly prerelease",
        "release-kanal stabil latest nightly vorabversion",
    ),
    (
        "app/rows/welcome",
        "onboarding setup first run getting started agents import projects",
        "onboarding einrichtung erster start erste schritte agenten import projekte",
    ),
];

/// Of whole pages.
const PAGES: &[(Page, &str, &str)] = &[
    (
        Page::Voice,
        "voice input dictation dictate speech to text transcription transcribe microphone audio cohere model",
        "spracheingabe diktieren diktat sprache zu text transkription transkribieren mikrofon audio cohere modell",
    ),
    (
        Page::Agents,
        "ChatGPT account agents cli codex claude cursor grok fx kiro opencode antigravity google sign in out \
         install subscription instances authentication api key models configuration binary path config \
         directory codex_home shadow home endpoint arguments environment variables display name accent color \
         custom favorite hidden auto compact native sessions import resume",
        "ChatGPT-Konto agenten cli codex claude cursor grok fx kiro opencode antigravity google anmelden \
         abmelden installieren abonnement instanzen authentifizierung api-schlüssel modelle konfiguration \
         binärdatei pfad konfigurationsverzeichnis codex_home shadow home endpunkt argumente \
         umgebungsvariablen anzeigename akzentfarbe benutzerdefiniert favorit ausgeblendet automatisch \
         komprimieren native sitzungen import fortsetzen",
    ),
    (
        Page::Machines,
        "server home lab ssh wake on lan wol mac libvirt virsh vm virtual machine windows guest agents access \
         exec power screen rdp vnc sound audio clipboard copy paste scale resolution",
        "server heimserver homelab ssh wake on lan wol mac libvirt virsh vm virtuelle maschine windows gast \
         agents zugriff befehle einschalten bildschirm rdp vnc ton audio zwischenablage kopieren einfügen \
         vergrößerung auflösung",
    ),
    (
        Page::Shortcuts,
        "keyboard shortcuts hotkeys commands bindings json",
        "tastenkürzel hotkeys befehle tastenzuweisungen json",
    ),
    (
        Page::Projects,
        "Pin Pinned projects come first in project pickers. name icon emoji image checkout remove delete \
         commands scripts setup run dev server worktree import tracked folders multi repo workspace \
         code-workspace rescan add folder",
        "Anheften Angeheftete Projekte stehen in der Projektauswahl oben. name symbol emoji bild checkout \
         entfernen löschen befehle skripte setup ausführen dev-server worktree import verfolgte ordner multi \
         repo arbeitsbereich code-workspace neu scannen hinzufügen",
    ),
    (
        Page::Environments,
        "add pair backend host code ssh config agent tunnel saved",
        "hinzufügen koppeln backend host code ssh konfiguration agent tunnel gespeichert",
    ),
    (
        Page::Mcp,
        "tools mcp server add edit remove turn on off connector command url headers import servers claude \
         codex grok cursor kiro antigravity fx config",
        "tools werkzeuge mcp server hinzufügen bearbeiten entfernen einschalten ausschalten connector befehl \
         url header importieren claude codex grok cursor kiro antigravity fx konfiguration",
    ),
    (
        Page::Archive,
        "restore reopen deleted history projects",
        "wiederherstellen wieder öffnen gelöscht verlauf projekte",
    ),
];

pub(super) fn of_line(line: &str) -> [&'static str; 2] {
    LINES.iter().find(|it| it.0 == line).map(|it| [it.1, it.2]).unwrap_or_default()
}

pub(super) fn of_page(page: Page) -> [&'static str; 2] {
    PAGES.iter().find(|it| it.0 == page).map(|it| [it.1, it.2]).unwrap_or_default()
}
