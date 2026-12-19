//! Every text of the interface, in each language. A missing one does not compile.

/// `n` things, with the singular where it belongs.
pub type Count = fn(usize) -> String;

macro_rules! texts {
    ($($name:ident: $de:literal, $en:literal;)* $(#counts $($count:ident: ($de1:literal, $den:literal), ($en1:literal, $enn:literal);)*)?) => {
        #[derive(Debug)]
        pub struct Texts {
            $(pub $name: &'static str,)*
            $($(pub $count: Count,)*)?
        }

        pub static GERMAN: Texts = Texts {
            $($name: $de,)*
            $($($count: |n| if n == 1 { $de1.into() } else { format!($den, n = n) },)*)?
        };

        pub static ENGLISH: Texts = Texts {
            $($name: $en,)*
            $($($count: |n| if n == 1 { $en1.into() } else { format!($enn, n = n) },)*)?
        };
    };
}

texts! {
    new_thread: "Neuer Thread", "New thread";
    add_project: "Projekt hinzufügen", "Add project";
    clone_project: "Repository klonen", "Clone a repository";
    create_project: "Neues Projekt", "New project";
    choose_folder: "Ordner auswählen", "Choose a folder";
    clone_address: "Adresse, zum Beispiel https://… oder git@…", "Address, such as https://… or git@…";
    project_name: "Name des Projekts", "Name of the project";
    made_in: "Wird angelegt in", "Will be made in";
    change: "Ändern", "Change";
    clone: "Klonen", "Clone";
    create: "Anlegen", "Create";
    stop_clone: "Klonen abbrechen", "Stop cloning";
    project_actions: "Projektaktionen", "Project actions";
    edit_actions: "Aktionen bearbeiten", "Edit actions";
    add_action: "Aktion hinzufügen", "Add an action";
    action_name: "Name", "Name";
    action_command: "Befehl", "Command";
    actions_detail: "Befehle für dieses Projekt, zum Beispiel Tests oder Start. Sie laufen in einem Terminal im Ordner des Threads. Die ersten neun startest du auch mit Alt und ihrer Nummer, auf dem Mac mit Ctrl.", "Commands for this project, such as tests or start. They run in a terminal in the thread's folder. The first nine also start with Alt and their number, or with Ctrl on a Mac.";
    worktree_setup: "Worktrees einrichten", "Set up worktrees";
    setup_detail: "Gilt für neue Worktrees dieses Projekts und steht in .crucible/worktree.json, also für alle, die daran arbeiten.", "Applies to new worktrees of this project. It is kept in .crucible/worktree.json, so it is there for everyone who works on it.";
    setup_after: "Nach dem Anlegen", "After it is made";
    setup_after_hint: "Ein Befehl im neuen Worktree. Die erste Nachricht wartet, bis er fertig ist.", "A command in the new worktree. The first message waits until it is done.";
    setup_copy: "Mitkopieren", "Copy along";
    setup_copy_hint: "Dateien, die Git ignoriert, eine je Zeile.", "Files that Git ignores, one per line.";
    setup_before_removal: "Vor dem Entfernen", "Before it is removed";
    setup_before_removal_hint: "Ein Befehl zum Aufräumen.", "A command that tidies up.";
    setup_found: "Das Projekt hat schon eine Einrichtung in {}.", "The project already has a setup in {}.";
    setup_take: "Übernehmen", "Use it";
    setup_ask: "Dieses Projekt will neue Worktrees einrichten", "This project wants to set up new worktrees";
    setup_changed: "Die Einrichtung neuer Worktrees hat sich geändert", "The setup of new worktrees has changed";
    setup_ask_detail: "Die Befehle laufen auf deinem Rechner, bevor der Agent beginnt. Ändern sie sich, wirst du wieder gefragt.", "The commands run on your computer before the agent starts. You are asked again if they change.";
    setup_allow: "Erlauben", "Allow";
    setup_without: "Ohne Einrichtung", "Without setup";
    setup_failed: "Die Einrichtung des Worktrees ist fehlgeschlagen. Der Agent hat noch nicht begonnen.", "The setup of the worktree failed. The agent has not started yet.";
    try_again: "Erneut versuchen", "Try again";
    go_on_without_setup: "Ohne Einrichtung weiterarbeiten", "Go on without the setup";
    open_folder: "Ordner öffnen", "Open the folder";
    distrust: "Vertrauen entziehen", "Stop trusting";
    remove_project: "Aus der Liste entfernen", "Remove from the list";
    projects: "Projekte", "Projects";
    settings: "Einstellungen", "Settings";
    toggle_sidebar: "Seitenleiste ein- oder ausblenden", "Show or hide the sidebar";
    no_threads: "Noch keine Threads", "No threads yet";
    search: "Suchen", "Search";
    palette: "Threads und Aktionen suchen", "Search threads and actions";
    threads: "Threads", "Threads";
    actions: "Aktionen", "Actions";
    in_threads: "In Gesprächen", "In conversations";
    nothing_found: "Nichts gefunden", "Nothing found";
    by_project: "Nach Projekt", "By project";
    by_status: "Nach Zustand", "By state";
    group_and_filter: "Gruppieren und filtern", "Group and filter";
    agent: "Agent", "Agent";
    all_projects: "Alle Projekte", "All projects";
    all_agents: "Alle Agenten", "All agents";
    only: "Nur", "Only";
    show_all: "Alle anzeigen", "Show all";
    needs_you: "Wartet auf dich", "Needs you";
    works: "Arbeitet", "Working";
    rests: "Ruht", "Idle";
    unread: "Fertig, noch nicht gelesen", "Done, not read yet";
    second_line: "Zweite Zeile je Thread", "Second line of each thread";
    nothing_below: "Aus", "Off";
    branch_below: "Branch", "Branch";
    last_step: "Letzter Schritt", "Last step";
    snoozed: "Zurückgestellt", "Snoozed";
    settled: "Erledigt", "Done";
    status_permission: "Freigabe", "Approval";
    status_question: "Frage", "Question";
    status_failed: "Fehler", "Error";
    now: "jetzt", "now";
    more: "Weitere Aktionen", "More actions";
    pin: "Anheften", "Pin";
    unpin: "Lösen", "Unpin";
    rename: "Umbenennen", "Rename";
    snooze_hour: "Eine Stunde zurückstellen", "Snooze for an hour";
    snooze_day: "Einen Tag zurückstellen", "Snooze for a day";
    snooze_week: "Eine Woche zurückstellen", "Snooze for a week";
    bring_back: "Zurückholen", "Bring back";
    settle: "Als erledigt ablegen", "Mark as done";
    archive: "Archivieren", "Archive";
    marked: "markiert", "selected";
    unmark: "Auswahl aufheben", "Clear the selection";
    archived: "Archiviert", "Archived";
    worktree_remove: "Worktree entfernen", "Remove worktree";
    worktree_removed: "Worktree entfernt, Branch behalten", "Worktree removed, branch kept";
    worktree_unsaved: "Nicht alles ist gesichert", "Not everything is saved";
    worktree_lost: "Mit dem Worktree ginge das hier verloren. Der Branch bleibt mit allen Commits darauf erhalten.", "This would be lost with the worktree. The branch stays, with all commits on it.";
    worktree_keep: "Behalten", "Keep";
    worktree_discard: "Trotzdem entfernen", "Remove anyway";
    cancel: "Abbrechen", "Cancel";
    restore: "Dateien auf den Stand vor dieser Nachricht zurücksetzen", "Bring the files back to before this message";
    restore_detail: "Das hier hat sich seitdem geändert und wird zurückgenommen, auch was du selbst geändert hast. Commits bleiben. Der Agent erfährt es mit deiner nächsten Nachricht.", "This has changed since then and will be undone, also what you changed yourself. Commits stay. The agent hears of it with your next message.";
    branch_off: "Mit dem Stand vor dieser Nachricht in einem eigenen Worktree weitermachen", "Go on from before this message in a worktree of its own";
    earlier_files: "Eigener Worktree mit den Dateien von damals", "Own worktree with the files from back then";
    current_files: "Doch mit den heutigen Dateien beginnen", "Start with the current files after all";
    keep_files: "Stand vor dieser Nachricht behalten", "Keep the files from before this message";
    forget_files: "Stand nicht länger behalten", "No longer keep these files";
    restore_nothing: "Seitdem hat sich nichts geändert.", "Nothing has changed since then.";
    restore_apart: "Eigene Repositories darin bleiben, wie sie sind:", "Repositories inside it stay as they are:";
    restore_yes: "Zurücksetzen", "Bring back";
    restored: "Dateien zurückgesetzt", "Files brought back";
    discard_section: "Diese Änderung verwerfen", "Discard this change";
    discard_file: "Änderungen an dieser Datei verwerfen", "Discard the changes to this file";
    discarded: "Änderungen verworfen", "Changes discarded";
    commit: "Committen", "Commit";
    commit_and_push: "Committen und pushen", "Commit and push";
    commit_message: "Nachricht zum Commit", "Commit message";
    commit_signed: "Dieser Commit nennt einen Agenten als Autor und wird nicht gepusht:", "This commit names an agent as an author and is not pushed:";
    push: "Pushen", "Push";
    uncommitted: "Nicht committet", "Not committed";
    storage: "Speicher", "Storage";
    builds_detail: "Build-Ordner von Cargo und installierte Pakete (node_modules) in deinen Projekten und Worktrees. Ohne sie dauert der nächste Build einmal länger. Pakete müssen vorher neu installiert werden.", "Build folders that Cargo made and installed packages (node_modules) in your projects and worktrees. Without them, the next build takes longer once. Packages have to be installed again first.";
    builds_lost: "Der Code bleibt. Der nächste Build in diesen Ordnern dauert einmal länger.", "The code stays. The next build in these folders takes longer once.";
    delete_builds: "Auswahl löschen", "Delete selection";
    delete: "Löschen", "Delete";
    measure: "Neu messen", "Measure again";
    measuring: "Build-Ordner und Pakete werden gesucht und gemessen. Das kann einige Minuten dauern.", "Looking for build folders and packages and measuring them. This can take a few minutes.";
    broken: "Crucible kann seine Daten nicht lesen", "Crucible cannot read its data";
    broken_why: "Die Datenbank mit deinen Threads ist beschädigt. Du kannst eine Sicherung zurückspielen. Was danach kam, fehlt dann im Verlauf. An deinen Projekten und Worktrees ändert das nichts, und die beschädigte Datei bleibt erhalten.", "The database with your threads is damaged. You can restore a backup. What came after it is then missing from the history. Your projects and worktrees stay as they are, and the damaged file is kept.";
    broken_newer: "Diese Daten sind von einer neueren Version", "This data is from a newer version";
    broken_newer_why: "Eine neuere Version von Crucible hat sie zuletzt benutzt. Installiere diese Version, dann geht es weiter. An den Daten wurde nichts verändert.", "A newer version of Crucible used it last. Install that version to go on. Nothing was changed in the data.";
    backup_age: "Sicherung, Alter:", "Backup, age:";
    backup_fresh: "Gerade erst gesichert", "Backed up just now";
    backup_restore: "Zurückspielen", "Restore";
    backup_none: "Es gibt keine brauchbare Sicherung.", "There is no usable backup.";
    start_empty: "Mit leeren Daten beginnen", "Start with empty data";
    start_empty_act: "Beginnen", "Start";
    start_empty_detail: "Projekte und Threads fehlen dann in Crucible. Ihre Ordner bleiben.", "Projects and threads are then missing from Crucible. Their folders stay.";
    by_size: "Nach Größe", "By size";
    by_use: "Zuletzt benutzt", "Last used";
    just_measured: "Gerade gemessen", "Measured just now";
    measured_before: "Gemessen vor", "Measured before";
    no_builds: "Keine Build-Ordner oder Pakete gefunden", "No build folders or packages found";
    because_no_thread: "Diesen Thread gibt es nicht mehr.", "This thread is gone.";
    because_no_project: "Dieses Projekt gibt es nicht mehr.", "This project is gone.";
    because_no_account: "Diesen Anbieter gibt es nicht mehr.", "This provider is gone.";
    because_known_project: "Dieser Ordner ist schon ein Projekt.", "This folder is already a project.";
    because_threads_left: "Archiviere zuerst die Threads des Projekts.", "Archive the project's threads first.";
    because_closed: "Diese Anfrage ist nicht mehr offen.", "This request is no longer open.";
    because_session_ended: "Die Sitzung, die gefragt hat, ist beendet.", "The session that asked has ended.";
    because_nothing_runs: "Es läuft gerade nichts.", "Nothing is running.";
    because_running: "In diesem Ordner arbeitet gerade ein Agent. Stoppe ihn zuerst.", "An agent is working in this folder. Stop it first.";
    because_untrusted: "Vertraue zuerst diesem Projekt.", "Trust this project first.";
    because_not_kept: "Dieser Stand der Dateien ist nicht gesichert.", "This state of the files was not kept.";
    because_no_worktree: "Dieser Thread hat keinen eigenen Worktree.", "This thread has no worktree of its own.";
    because_placing: "Gerade wird ein anderer Worktree angelegt oder entfernt. Versuch es gleich noch einmal.", "Another worktree is being made or removed. Try again in a moment.";
    because_no_folder: "Den Ordner dieses Threads gibt es nicht.", "This thread's folder does not exist.";
    because_stopping: "Der Hintergrunddienst wird gerade beendet.", "The background service is stopping.";
    because_merging: "Schließe zuerst den Merge in diesem Ordner ab oder brich ihn ab.", "Finish or abort the merge in this folder first.";
    because_credits_agent: "Die Nachricht nennt einen Agenten als Autor.", "The message names an agent as an author.";
    because_no_server: "Dieses Repository hat keinen Server zum Pushen.", "This repository has no server to push to.";
    because_no_branch: "Es ist kein Branch ausgecheckt.", "No branch is checked out.";
    because_folder_taken: "An dieser Stelle gibt es schon etwas.", "There is already something in this place.";
    because_stopped: "Abgebrochen.", "It was stopped.";
    because_no_parent: "Den Ordner, in dem es liegen soll, gibt es nicht.", "The folder it should be in does not exist.";
    because_account_used: "Archiviere zuerst die Threads dieses Kontos.", "Archive the threads of this account first.";
    because_no_action: "Diese Aktion gibt es im Projekt nicht mehr.", "The project does not have this action any more.";
    because_file_exists: "Eine Datei mit diesem Namen gibt es schon.", "There is already a file with this name.";
    because_no_file: "Diese Datei gibt es nicht mehr.", "This file does not exist any more.";
    because_moved: "Die Datei hat sich inzwischen geändert.", "The file has changed in the meantime.";
    because_working: "Dort arbeitet gerade ein Agent.", "An agent is working there.";
    because_building: "Dort läuft gerade ein Build.", "A build is running.";
    because_mounted: "Darin ist ein anderes Laufwerk eingehängt.", "Another drive is mounted in it.";
    because_tracked: "Darin liegen Dateien, die Git verfolgt.", "It contains files that Git tracks.";
    because_no_image: "Das ist kein Bild, das Agenten sehen können", "This is not an image that agents can see";
    because_too_large: "Dieses Bild ist zu groß", "This image is too large";
    because_no_terminal: "Dieses Terminal gibt es nicht mehr.", "This terminal no longer exists.";
    because_no_program: "Dieses Programm ist hier nicht installiert.", "This program is not installed here.";
    because_too_many_terminals: "Schließ zuerst ein Terminal.", "Close a terminal first.";
    because_unsaved: "Darin liegt etwas, das nirgends gesichert ist.", "Something in it is not saved anywhere.";
    because_open: "Dort ist noch ein Terminal offen.", "A terminal is still open there.";
    packages_changed: "Nach der Installation wurde hier etwas verändert.", "Something in here was changed after the installation.";
    still_free: "frei", "left";
    of_builds: "Build-Daten", "of builds";
    warnings: "Hinweise", "Warnings";
    warn_free: "Wenn weniger frei ist als", "When there is less space than";
    warn_builds: "Wenn ein Projekt mehr Build-Daten hat als", "When a project has more builds than";
    never: "Nie", "Never";
    tidying: "Aufräumen", "Tidying up";
    tidied: "Zuletzt von selbst aufgeräumt", "Tidied up recently";
    deleted: "Gelöscht", "Deleted";
    settle_after: "Threads ohne Aktivität erledigen nach", "Settle threads without activity after";
    settle_detail: "Angeheftete und zurückgestellte Threads bleiben.", "Pinned and snoozed threads stay.";
    clean_after: "Build-Ordner und Pakete erledigter Worktrees löschen nach", "Delete build folders and packages of settled worktrees after";
    clean_detail: "Nur, wenn alle Threads darin erledigt sind. Veränderte Pakete und Projektordner bleiben.", "Only once all threads in it are settled. Changed packages and project folders stay.";
    forget_after: "Gesicherte Stände der Dateien löschen nach", "Delete saved states of the files after";
    forget_detail: "Danach führt kein Weg mehr zu ihnen zurück.", "There is no way back to them after that.";
    about: "etwa", "about";
    oldest_state: "Alter des ältesten:", "age of the oldest:";
    leave_worktrees: "Auch den ganzen Worktree entfernen", "Also remove the whole worktree";
    leave_detail: "Nur, wenn nichts Ungesichertes darin liegt, auch keine ignorierten Dateien wie .env. Der Branch bleibt, und mit der nächsten Nachricht entsteht der Worktree neu.", "Only if nothing unsaved is in it, not even ignored files such as .env. The branch stays, and the next message makes the worktree again.";
    clean_project: "Build-Ordner und Pakete von selbst löschen", "Delete build folders and packages automatically";
    stays: "Bleibt", "Stays";
    worktrees: "Worktrees", "Worktrees";
    worktrees_detail: "Mit ihren Build-Ordnern. Beim Entfernen bleibt der Branch.", "With their build folders. Removing one keeps its branch.";
    own_data: "Daten von Crucible", "Crucible's own data";
    own_database: "Threads und Verlauf", "Threads and their history";
    own_backups: "Sicherungen davon", "Backups of these";
    own_attachments: "Bilder in Nachrichten", "Images in messages";
    own_folders: "Ordner der Threads ohne Projekt", "Folders of threads without a project";
    own_logs: "Protokolle", "Logs";
    left_over: "Übrig gebliebener Worktree", "Worktree that was left over";
    undo: "Rückgängig", "Undo";
    start: "Was steht an?", "What is next?";

    without_project: "Ohne Projekt", "No project";
    project: "Projekt", "Project";
    first_project: "Füge zuerst ein Projekt hinzu, in dem der Agent arbeiten darf.", "Add a project first, where the agent may work.";
    choose_project: "Wähle ein Projekt für den neuen Thread.", "Choose a project for the new thread.";
    trust: "Soll hier ein Agent arbeiten dürfen?", "May an agent work here?";
    trust_detail: "Er liest und ändert Dateien in diesem Ordner und übernimmt Einstellungen, die darin liegen. Vertraue nur Ordnern, deren Herkunft du kennst.", "It reads and changes files in this folder and uses the settings it finds there. Only trust folders whose origin you know.";
    trust_yes: "Ordner vertrauen", "Trust this folder";
    no_agent: "Es ist kein Agent bereit.", "No agent is ready.";

    start_new: "Neue Version starten", "Start the new version";
    starts_new: "Startet neu, sobald kein Agent arbeitet", "Restarts once no agent is working";
    start_new_why: "Im Hintergrund läuft noch die alte Version. Offene Terminals werden beim Neustart beendet.", "The old version still runs in the background. Open terminals end with the restart.";
    connecting: "Verbindung zum Daemon wird hergestellt", "Connecting to the daemon";
    disconnected: "Verbindung getrennt, neuer Versuch läuft", "Connection lost, trying again";

    thinking: "Denkt nach", "Thinking";
    thought: "Gedacht", "Thought";
    exploring: "Erkundet", "Exploring";
    running: "Führt aus", "Running";
    task: "Subagent", "Subagent";
    todo: "Aufgabenliste", "To-do list";
    web: "Web", "Web";
    changing: "Ändert", "Editing";
    failed: "Fehlgeschlagen", "Failed";
    worked: "Gearbeitet", "Worked";
    worked_for: "{} gearbeitet", "Worked for {}";
    cancelled: "Abgebrochen", "Cancelled";
    no_output: "Keine Ausgabe", "No output";
    on_its_own: "Von selbst weitergearbeitet", "Went on by itself";
    turn_failed: "Der Durchlauf ist fehlgeschlagen", "The turn failed";
    turn_stopped: "Gestoppt", "Stopped";
    turn_interrupted: "Der Durchlauf wurde unterbrochen", "The turn was interrupted";
    copy: "Kopieren", "Copy";

    message: "Nachricht an den Agenten", "Message to the agent";
    send: "Senden", "Send";
    attach: "Dateien anhängen", "Attach files";
    is_blind: "kann keine Bilder sehen", "cannot see images";
    queue: "Einreihen", "Queue";
    stop: "Stoppen", "Stop";
    queued: "Wartet", "Queued";
    send_now: "Jetzt senden", "Send now";
    edit: "Bearbeiten", "Edit";
    remove: "Entfernen", "Remove";

    instead: "Oder sag, was stattdessen passieren soll", "Or say what should happen instead";
    own_answer: "Oder antworte mit eigenen Worten", "Or answer in your own words";
    awaits_permission: "Wartet auf deine Freigabe", "Waits for your approval";
    awaits_answer: "Wartet auf deine Antwort", "Waits for your answer";
    one_of: "{} von {}", "{} of {}";
    viewed_of: "{} von {} angesehen", "{} of {} viewed";
    mark_viewed: "Als angesehen markieren", "Mark as viewed";
    mark_unviewed: "Nicht mehr als angesehen markieren", "Mark as not viewed";
    permission: "Darf der Agent das ausführen?", "May the agent do this?";
    allow: "Erlauben", "Allow";
    deny: "Ablehnen", "Deny";
    plan: "Vorgeschlagener Plan", "Proposed plan";
    accept_plan: "Plan annehmen", "Accept plan";
    reject_plan: "Weiter planen", "Keep planning";
    answer: "Antworten", "Answer";

    changes: "Änderungen", "Changes";
    changes_all: "Alle Änderungen", "All changes";
    changes_turn: "Letzter Turn", "Last turn";
    changes_uncommitted: "Nicht committet", "Not committed";
    commits: "Commits", "Commits";
    commit_gone: "Diesen Commit gibt es nicht mehr.", "This commit is gone.";
    hide_space: "Leerraum ausblenden", "Hide whitespace";
    go_to_file: "Zu einer Datei springen", "Go to a file";
    find_changes: "Änderungen durchsuchen", "Search the changes";
    previous_hit: "Vorheriger Treffer", "Previous match";
    next_hit: "Nächster Treffer", "Next match";
    changes_source: "Welche Änderungen", "Which changes";
    turn_not_kept: "Zu diesem Turn ist kein Anfangsstand gesichert.", "The state before this turn was not kept.";
    terminal: "Terminal", "Terminal";
    project_terminal: "Terminal für das ganze Projekt", "Terminal for the whole project";
    split_terminal: "Terminal darunter", "Terminal below";
    new_terminal: "Neues Terminal", "New terminal";
    toggle_terminal: "Terminal ein- oder ausblenden", "Show or hide the terminal";
    terminal_ended: "Das Programm hat sich gleich wieder beendet", "The program ended right away";
    to_the_agent: "In die Nachricht", "Add to the message";
    to_the_end: "Zum Ende", "To the end";
    toggle_changes: "Änderungen ein- oder ausblenden", "Show or hide the changes";
    files_tab: "Dateien", "Files";
    toggle_files: "Dateien ein- oder ausblenden", "Show or hide the files";
    files_loading: "Dateien werden gelesen", "Reading the files";
    files_cut: "Es gibt noch mehr. Gezeigt werden nur die ersten Dateien.", "There is more. Only the first files are shown.";
    find_contents: "Inhalte der Dateien durchsuchen", "Search in all files";
    found_cut: "Es gibt noch mehr Treffer. Genauere Wörter helfen.", "There are more hits. More precise words help.";
    new_file: "Neue Datei", "New file";
    to_trash: "In den Papierkorb", "Move to trash";
    find_in_terminal: "Im Terminal suchen", "Search in the terminal";
    find_in_file: "In der Datei suchen", "Search in the file";
    find_file: "Datei suchen", "Find a file";
    all_files: "Alle Dateien", "All files";
    open_file: "Datei öffnen", "Open the file";
    open_outside: "Im Bildprogramm öffnen", "Open in the image viewer";
    open_in: "Öffnen in …", "Open in …";
    usual_program: "Standardprogramm", "Default program";
    show_in_folder: "Im Ordner zeigen", "Show in its folder";
    file_loading: "Datei wird gelesen", "Reading the file";
    file_binary: "Diese Datei enthält keinen Text.", "This file contains no text.";
    file_large: "Diese Datei ist zu groß, um sie hier zu zeigen.", "This file is too large to show here.";
    save: "Speichern", "Save";
    take_theirs: "Neue Fassung laden", "Load the new version";
    keep_mine: "Meine behalten", "Keep mine";
    changes_loading: "Änderungen werden gelesen", "Reading the changes";
    no_changes: "Keine Änderungen", "No changes";
    without_git: "Ohne einen Git-Commit lassen sich Änderungen weder zeigen noch zurücknehmen", "Without a Git commit, changes can neither be shown nor taken back";
    no_repository: "Dieser Ordner liegt in keinem Git-Repository.", "This folder is in no Git repository.";
    changes_shared: "Währenddessen hat noch ein Agent in diesem Ordner gearbeitet. Seine Änderungen sind hier mit dabei.", "Another agent worked in this folder meanwhile. Its changes are in here too.";
    changes_cut: "Es gibt noch mehr. Gezeigt werden nur die ersten Dateien.", "There is more. Only the first files are shown.";
    side_by_side: "Nebeneinander", "Side by side";
    resize: "Breite ändern", "Change the width";
    close: "Schließen", "Close";
    no_newline: "Kein Zeilenumbruch am Ende", "No newline at the end";
    binary_file: "Keine Textdatei", "Not a text file";
    only_moved: "Nur verschoben", "Only moved";
    mode_changed: "Nur die Dateirechte sind anders", "Only the file mode changed";
    empty_file: "Leere Datei", "Empty file";
    file_added: "Neu", "New";
    file_deleted: "Gelöscht", "Deleted";
    file_renamed: "Umbenannt", "Renamed";

    back: "Zurück", "Back";
    appearance: "Darstellung", "Appearance";
    agents: "Agenten", "Agents";
    version_newer: "Neuer als die Version, mit der Crucible geprüft ist", "Newer than the version Crucible was checked with";
    version_older: "Älter als die Version, mit der Crucible geprüft ist", "Older than the version Crucible was checked with";
    agents_detail: "Die installierten Agenten und ihre Konten. Anmeldung und Modelle kommen von ihren eigenen Programmen.", "The installed agents and their accounts. Logins and models come from their own programs.";
    check_again: "Neu prüfen", "Check again";
    sign_in: "Anmelden", "Sign in";
    sign_in_detail: "Das Programm des Agenten macht die Anmeldung selbst. Crucible liest hier nicht mit.", "The agent's own program signs you in. Crucible does not read along here.";
    add_account: "Konto hinzufügen", "Add account";
    remove_account: "Konto entfernen", "Remove account";
    account_name: "Name des Kontos", "Name of the account";
    account_detail: "Das neue Konto hat eigene Einstellungen und Gespräche. Du meldest es danach auf dieser Seite an.", "The new account has settings and conversations of its own. Sign in to it on this page afterwards.";
    account_lost: "Der Ordner mit der Anmeldung, den Einstellungen und den Gesprächen dieses Kontos wird gelöscht. Archivierte Threads bleiben lesbar, lassen sich aber nicht fortsetzen.", "The folder with the login, the settings and the conversations of this account is deleted. Archived threads can still be read but not continued.";
    notices: "Mitteilungen", "Notifications";
    notice_done: "Ein Durchlauf ist fertig", "A turn is done";
    notices_ask: "Ein Agent fragt etwas oder braucht eine Freigabe", "An agent asks something or needs a permission";
    notices_failed: "Ein Durchlauf ist fehlgeschlagen oder wurde unterbrochen", "A turn failed or was interrupted";
    notice_question: "Der Agent hat eine Frage", "The agent has a question";
    notice_permission: "Der Agent braucht eine Freigabe", "The agent needs a permission";
    on: "An", "On";
    off: "Aus", "Off";
    shortcuts: "Tastenkürzel", "Shortcuts";
    find_beside: "In der Arbeitsfläche suchen", "Search beside the chat";
    save_file: "Datei speichern", "Save the file";
    larger: "Alles größer", "Make everything larger";
    smaller: "Alles kleiner", "Make everything smaller";
    normal_size: "Normale Größe", "Normal size";
    press_keys: "Tasten drücken …", "Press the keys …";
    no_keys: "Keins", "None";
    usual_keys: "Auf Standard zurücksetzen", "Back to the default";
    keys_detail: "Esc bricht ab, die Rücktaste entfernt das Kürzel.", "Esc cancels, Backspace removes the shortcut.";
    keys_refused: "Das geht nicht. Nimm Cmd oder Strg mit einer weiteren Taste, die nicht schon Text bearbeitet oder Projektaktionen startet.", "That does not work. Use Cmd or Ctrl with another key that does not already edit text or start project actions.";
    ready: "Bereit", "Ready";
    brightness: "Hell oder dunkel", "Light or dark";
    like_system: "System", "System";
    light: "Hell", "Light";
    dark: "Dunkel", "Dark";
    theme: "Theme", "Theme";
    monochrome: "Monochrom", "Monochrome";
    own_theme: "Eigenes Theme", "Own theme";
    new_theme: "Neues Theme", "New theme";
    import: "Importieren", "Import";
    export: "Exportieren", "Export";
    theme_name: "Name des Themes", "Name of the theme";
    theme_unreadable: "Diese Datei enthält kein Theme, das Crucible lesen kann.", "This file holds no theme that Crucible can read.";
    theme_lost: "Das Theme wird gelöscht. Exportiere es vorher, wenn du es behalten willst.", "The theme will be deleted. Export it first if you want to keep it.";
    editing_dark: "Das ist die dunkle Fassung. Die helle bearbeitest du, wenn oben „Hell“ gewählt ist.", "This is the dark version. To edit the light one, choose “Light” above.";
    editing_light: "Das ist die helle Fassung. Die dunkle bearbeitest du, wenn oben „Dunkel“ gewählt ist.", "This is the light version. To edit the dark one, choose “Dark” above.";
    low_contrast: "Schlecht lesbar,", "Hard to read,";
    color_square: "Sättigung und Helligkeit", "Saturation and brightness";
    color_hue: "Farbton", "Hue";
    color_code: "Farbcode", "Colour code";
    role_frame: "Rahmen", "Frame";
    role_card: "Karte", "Card";
    role_text: "Text", "Text";
    role_muted: "Nebentext", "Secondary text";
    role_frame_muted: "Nebentext im Rahmen", "Secondary text on the frame";
    role_line: "Linien", "Lines";
    role_primary: "Hauptaktion", "Main action";
    role_on_primary: "Schrift der Hauptaktion", "Text of the main action";
    size: "Größe", "Size";
    chat_width: "Breite des Chats", "Width of the chat";
    normal: "Normal", "Normal";
    wide: "Breit", "Wide";
    motion: "Bewegung", "Motion";
    motion_detail: "Ist im System weniger Bewegung eingestellt, gilt das immer.", "If the system is set to reduce motion, that always applies.";
    calm: "Ruhig", "Calm";
    lively: "Lebendig", "Lively";
    group_threads: "Threads gruppieren", "Group threads";

    comment: "Kommentieren", "Comment";
    comment_lines: "Diese Zeilen kommentieren", "Comment on these lines";
    comment_hint: "Was soll der Agent dazu wissen?", "What should the agent know about this?";
    send_comments: "An den Agenten senden", "Send to the agent";
    comments_lead: "Anmerkungen zu den Änderungen:", "Notes on the changes:";
    line: "Zeile", "line";
    lines: "Zeilen", "lines";
    before: "vorher", "before";
    discard: "Verwerfen", "Discard";

    info: "Infos zum Thread", "About this thread";
    in_background: "Im Hintergrund", "In the background";
    subagents: "Subagenten", "Subagents";
    context: "Kontext", "Context";
    of: "von", "of";
    decimal_point: ",", ".";
    todo_open: "Offen", "To do";
    todo_current: "In Arbeit", "In progress";
    todo_done: "Fertig", "Done";

    workplace: "Arbeitsort", "Where it works";
    project_folder: "Projektordner", "Project folder";
    own_worktree: "Eigener Worktree", "Own worktree";
    base_branch: "Branch, von dem der Worktree abzweigt", "Branch the worktree starts at";
    from_branch: "ab", "from";
    search_branch: "Branch suchen", "Search branches";
    no_branch: "ab dem aktuellen Commit", "from the current commit";
    mode: "Rechte", "Permissions";
    model: "Modell", "Model";
    also_this_model: "Auch an dieses Modell geben", "Give it to this model too";
    not_this_model: "Nicht an dieses Modell geben", "Do not give it to this model";
    each_model_apart: "Jedes Modell bekommt einen eigenen Thread mit Worktree, alle vom selben Stand aus.", "Each model gets a thread and a worktree of its own. All start from the same state.";
    search_models: "Modell suchen", "Search models";
    effort: "Aufwand", "Effort";
    effort_default: "Standard", "Default";
    effort_low: "Niedrig", "Low";
    effort_medium: "Mittel", "Medium";
    effort_high: "Hoch", "High";
    effort_xhigh: "Sehr hoch", "Very high";
    effort_max: "Maximal", "Maximum";
    read_only: "Nur lesen", "Read only";
    read_only_detail: "Sieht sich um und ändert nichts", "Looks around and changes nothing";
    supervised: "Überwacht", "Supervised";
    supervised_detail: "Fragt vor Befehlen und Änderungen", "Asks before commands and changes";
    accept_edits: "Änderungen erlaubt", "Edits allowed";
    accept_edits_detail: "Ändert Dateien, fragt vor Befehlen", "Changes files, asks before commands";
    automatic: "Automatisch", "Automatic";
    automatic_detail: "Der Agent fragt nur, was er für riskant hält", "The agent only asks what it finds risky";
    full_access: "Voller Zugriff", "Full access";
    full_access_detail: "Fragt nie, auch nicht vor Befehlen", "Never asks, not even before commands";
    not_offered: "Bietet dieser Agent nicht an", "This agent does not offer it";

    #counts
    comments: ("1 Kommentar", "{n} Kommentare"), ("1 comment", "{n} comments");
    unpushed: ("1 Commit nicht gepusht", "{n} Commits nicht gepusht"), ("1 commit not pushed", "{n} commits not pushed");
    days: ("1 Tag", "{n} Tage"), ("1 day", "{n} days");
    kept_states: ("1 davon bleibt", "{n} davon bleiben"), ("1 of them stays", "{n} of them stay");
    states: ("1 Stand gesichert", "{n} Stände gesichert"), ("1 state saved", "{n} states saved");
    files: ("1 Datei", "{n} Dateien"), ("1 file", "{n} files");
    unchanged_lines: ("1 unveränderte Zeile", "{n} unveränderte Zeilen"), ("1 unchanged line", "{n} unchanged lines");
    files_read: ("1 Datei gelesen", "{n} Dateien gelesen"), ("1 file read", "{n} files read");
    searches: ("1 Suche", "{n} Suchen"), ("1 search", "{n} searches");
    steps: ("1 Schritt", "{n} Schritte"), ("1 step", "{n} steps");
}

impl Texts {
    /// The texts for a language tag such as `de-AT`.
    pub fn of(locale: Option<&str>) -> &'static Self {
        let german = locale
            .is_some_and(|tag| tag.split(['-', '_']).next().is_some_and(|it| it.eq_ignore_ascii_case("de")));
        if german { &GERMAN } else { &ENGLISH }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_decides_and_counts_agree() {
        assert_eq!(Texts::of(Some("de-AT")).send, "Senden");
        assert_eq!(Texts::of(Some("den")).send, "Send");
        assert_eq!(Texts::of(None).send, "Send");
        assert_eq!((GERMAN.files_read)(1), "1 Datei gelesen");
        assert_eq!((GERMAN.files_read)(3), "3 Dateien gelesen");
    }
}
