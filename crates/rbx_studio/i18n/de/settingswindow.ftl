# Fenster
settingswindow-title = Einstellungen
settingswindow-search-placeholder = Suchen
settingswindow-layout-name-placeholder = Layout benennen

# Über
settingswindow-about-dev-build = v{ $version } (Entwicklungs-Build)
settingswindow-about-version = Version
settingswindow-about-releases = Releases
settingswindow-about-source = Quellcode
settingswindow-about-repository = Repository
settingswindow-about-source-describe = Open Source unter der MIT-Lizenz, auf github.com/chteau/rbx-native.
settingswindow-about-licences = Lizenztexte
settingswindow-about-licences-describe = CREDITS.md und der Ordner licenses liegen neben dem Programm, ebenso THIRD-PARTY-LICENSES.html für die eingebauten Rust-Crates.
settingswindow-about-open-page = Seite öffnen

# KI-Assistenten
settingswindow-ai-server = Server
settingswindow-ai-connect = Client verbinden
settingswindow-ai-capabilities = Funktionen
settingswindow-ai-status-running = AKTIV
settingswindow-ai-listening = Lauscht auf 127.0.0.1:{ $port } für die stdio-Bridge · studio { $studio }
settingswindow-ai-status-failed = FEHLER
settingswindow-ai-failed-describe = Der Start ist fehlgeschlagen; die Ausgabe nennt den Grund.
settingswindow-ai-status-off = AUS
settingswindow-ai-off-describe = Einschalten, damit ein KI-Client den geöffneten Ort lesen und bearbeiten kann.
settingswindow-ai-mcp-server = MCP-Server
settingswindow-ai-clients-server-off = Keine, solange der Server aus ist.
settingswindow-ai-clients-none-yet = Noch keine. Ein Client verbindet sich beim ersten Tool-Aufruf.
settingswindow-ai-clients-none-last = Keine verbunden · letzter Aufruf { $ago }
settingswindow-ai-attached-last-one = { $n } verbunden · letzter Aufruf { $ago }
settingswindow-ai-attached-last-other = { $n } verbunden · letzter Aufruf { $ago }
settingswindow-ai-attached-one = { $n } verbunden
settingswindow-ai-attached-other = { $n } verbunden
settingswindow-ai-testing = Testet…
settingswindow-ai-test = Verbindung testen
settingswindow-ai-clients = Clients
settingswindow-ai-copied = Kopiert
settingswindow-ai-copy = Kopieren
settingswindow-ai-client = Client
settingswindow-ai-config-file = Konfigdatei
settingswindow-ai-add-desktop = Zu Claude Desktop hinzufügen
settingswindow-ai-age-seconds = vor { $n } s
settingswindow-ai-age-minutes = vor { $n } min
settingswindow-ai-age-hours = vor { $n } h

# Verbindungstest
settingswindow-ai-probe-error = Die Bridge hat nicht funktioniert: { $error }.
settingswindow-ai-editors-one = { $n } Editor
settingswindow-ai-editors-other = { $n } Editoren
settingswindow-ai-probe-ok-one = Die Bridge hat mit { $n } Tool geantwortet und { $editors } erreicht, diesen eingeschlossen. Ein wie unten eingerichteter Client wird funktionieren.
settingswindow-ai-probe-ok-other = Die Bridge hat mit { $n } Tools geantwortet und { $editors } erreicht, diesen eingeschlossen. Ein wie unten eingerichteter Client wird funktionieren.
settingswindow-ai-probe-missed-one = Die Bridge hat mit { $n } Tool geantwortet, aber diesen Editor nicht erreicht ({ $editors } gefunden). Läuft der MCP-Server hier?
settingswindow-ai-probe-missed-other = Die Bridge hat mit { $n } Tools geantwortet, aber diesen Editor nicht erreicht ({ $editors } gefunden). Läuft der MCP-Server hier?

# Installation in Claude Desktop
settingswindow-ai-kept-one = Ihr anderer Server wurde beibehalten.
settingswindow-ai-kept-other = Ihre { $n } anderen Server wurden beibehalten.
settingswindow-ai-backup = Die alte Datei wurde als { $file } gespeichert.
settingswindow-ai-reload = Beenden Sie Claude Desktop und öffnen Sie es erneut, um ihn zu laden.
settingswindow-ai-unchanged = { $name } ist dort bereits eingerichtet; nichts wurde geändert.
settingswindow-ai-added = { $name } hinzugefügt.
settingswindow-ai-updated = { $name } aktualisiert (ausgeführt wurde { $command }).
settingswindow-ai-something-else = etwas anderes

# Tool-Gruppen
settingswindow-ai-group-explore = Ort erkunden
settingswindow-ai-group-explore-describe = Den Baum durchsuchen, Eigenschaften jeder Instanz untersuchen, offene Editoren unterscheiden. Die UI auf Handy, Tablet, Desktop und TV prüfen.
settingswindow-ai-group-scripts = Skripte lesen und bearbeiten
settingswindow-ai-group-scripts-describe = Jedes Skript lesen, durchsuchen und mit grep prüfen. Jede Änderung ist ein eigener Rückgängig-Schritt.
settingswindow-ai-group-luau = Luau ausführen
settingswindow-ai-group-luau-describe = Code im bearbeiteten Ort oder im Client oder Server eines Spieltests ausführen.
settingswindow-ai-group-playtest = Spieltest
settingswindow-ai-group-playtest-describe = Spielen starten und stoppen, die Ausgabe lesen, den Viewport aufnehmen, den Charakter bewegen, tippen und klicken.
settingswindow-ai-group-assets = Assets
settingswindow-ai-group-assets-describe = Den Creator Store durchsuchen, Modelle einfügen, Modelldateien und kostenlose CC0-Kits importieren, Bilder hochladen und speichern, Sounds hochladen. Ein Rig als NPC einfügen.
settingswindow-ai-group-docs = Roblox-Doku und Anleitungen
settingswindow-ai-group-docs-describe = Seiten der creator-docs lesen sowie Anleitungen zu Skripting, Weltenbau, UI-Stil, Monetarisierung, Leistung und mehr.
settingswindow-ai-group-snapshots = Schnappschüsse
settingswindow-ai-group-snapshots-describe = Den Ort oder einen laufenden Local Run sichern, etwas ausprobieren und dorthin zurückkehren.
settingswindow-ai-group-helpers = Hilfsagenten und Speichern
settingswindow-ai-group-helpers-describe = Eine Aufgabe an einen Helfer mit dem Modell Ihres Clients übergeben (falls er Sampling unterstützt) und den Ort speichern.
settingswindow-ai-group-generation = KI-Generierung von Studio
settingswindow-ai-group-generation-describe = Aufgeführt, damit für Studio geschriebene Prompts weiter funktionieren. Roblox bietet dafür keine öffentliche API, daher erklärt jedes, warum es hier nicht laufen kann.
settingswindow-ai-tools-one = { $n } Tool
settingswindow-ai-tools-other = { $n } Tools
