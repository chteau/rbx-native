# Load test dock
loadtestdock-options = Lasttest-Optionen
loadtestdock-start = Starten
loadtestdock-stop = Stoppen
loadtestdock-bots = Bots { $count }
loadtestdock-ramp-all = Alle zugleich
loadtestdock-ramp-step = +{ $step } / { $seconds } s
loadtestdock-remotes = Remotes feuern
loadtestdock-seed = Seed { $seed }
loadtestdock-export = Bericht exportieren

# Status line
loadtestdock-status-running-one = Läuft · { $live } von { $n } Bot · { $time } s · { $behaviours }
loadtestdock-status-running-other = Läuft · { $live } von { $n } Bots · { $time } s · { $behaviours }
loadtestdock-status-starting = Wird gestartet…
loadtestdock-status-stopped = Nach { $time } s gestoppt
loadtestdock-status-idle = Bots treten einem Headless-Server von Local Run für diesen Ort bei, nur im Arbeitsspeicher: Es werden keine echten Daten gelesen oder geschrieben.
loadtestdock-verdict-broke-one = 60 Hz gerissen bei { $n } Bot
loadtestdock-verdict-broke-other = 60 Hz gerissen bei { $n } Bots
loadtestdock-verdict-kept-one = 60 Hz gehalten (bis { $n } Bot)
loadtestdock-verdict-kept-other = 60 Hz gehalten (bis { $n } Bots)
loadtestdock-verdict-kept-so-far-one = Bisher 60 Hz gehalten (bis { $n } Bot)
loadtestdock-verdict-kept-so-far-other = Bisher 60 Hz gehalten (bis { $n } Bots)
loadtestdock-warning-cap-one = Mehr als { $n } Bot: Jeder ist ein vollständiger Client auf diesem Rechner, der dadurch träge werden kann.
loadtestdock-warning-cap-other = Mehr als { $n } Bots: Jeder ist ein vollständiger Client auf diesem Rechner, der dadurch träge werden kann.
loadtestdock-stopped-error = Der Lasttest wurde gestoppt: { $error }
loadtestdock-per-bot = Pro Bot auf diesem Rechner: { $step } ms Client-Schritt, { $heap } MB Luau-Heap, { $memory } MB Speicher

# Charts
loadtestdock-chart-server = Server-Schritt  { $ms } ms / Frame, max. { $worst } (Budget 16.67)
loadtestdock-chart-heartbeat = Heartbeat  { $hz } Hz
loadtestdock-chart-bots = Bots  { $count }
loadtestdock-chart-heap = Luau-Heap  { $mb } MB
loadtestdock-chart-instances = Instanzen  { $count }
loadtestdock-chart-physics-one = Physik-Teile  { $parts } ({ $n } Assembly)
loadtestdock-chart-physics-other = Physik-Teile  { $parts } ({ $n } Assemblies)
loadtestdock-chart-datastore = DataStore  { $rate } / min (GetAsync-Budget { $budget })
loadtestdock-chart-memorystore = MemoryStore  { $rate } / min (Budget { $budget })
loadtestdock-chart-remotes = Remotes  { $incoming } ein / { $outgoing } aus pro s
loadtestdock-chart-remote-data = Remote-Daten  { $incoming } KB ein / { $outgoing } KB aus pro s

# Export
loadtestdock-export-saved = Lasttest-Bericht gespeichert unter { $path } (und .json)
loadtestdock-export-failed = Der Lasttest-Bericht konnte nicht gespeichert werden: { $error }
loadtestdock-export-no-data-dir = kein Datenverzeichnis
