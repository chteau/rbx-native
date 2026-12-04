# Load test dock
loadtestdock-options = Options du test de charge
loadtestdock-start = Démarrer
loadtestdock-stop = Arrêter
loadtestdock-bots = Bots : { $count }
loadtestdock-ramp-all = Tous d’un coup
loadtestdock-ramp-step = +{ $step } / { $seconds } s
loadtestdock-remotes = Déclencher les remotes
loadtestdock-seed = Graine { $seed }
loadtestdock-export = Exporter le rapport

# Status line
loadtestdock-status-running-one = En cours · { $live } sur { $n } bot · { $time } s · { $behaviours }
loadtestdock-status-running-other = En cours · { $live } sur { $n } bots · { $time } s · { $behaviours }
loadtestdock-status-starting = Démarrage…
loadtestdock-status-stopped = Arrêté après { $time } s
loadtestdock-status-idle = Des bots rejoignent un serveur Local Run sans affichage de cet emplacement, uniquement en mémoire : aucune donnée réelle n’est lue ni écrite.
loadtestdock-verdict-broke-one = 60 Hz perdus à { $n } bot
loadtestdock-verdict-broke-other = 60 Hz perdus à { $n } bots
loadtestdock-verdict-kept-one = 60 Hz maintenus (jusqu’à { $n } bot)
loadtestdock-verdict-kept-other = 60 Hz maintenus (jusqu’à { $n } bots)
loadtestdock-verdict-kept-so-far-one = 60 Hz maintenus pour l’instant (jusqu’à { $n } bot)
loadtestdock-verdict-kept-so-far-other = 60 Hz maintenus pour l’instant (jusqu’à { $n } bots)
loadtestdock-warning-cap-one = Plus de { $n } bot : chacun est un client complet sur cette machine, qui risque de ralentir.
loadtestdock-warning-cap-other = Plus de { $n } bots : chacun est un client complet sur cette machine, qui risque de ralentir.
loadtestdock-stopped-error = Le test de charge s’est arrêté : { $error }
loadtestdock-per-bot = Par bot sur cette machine : { $step } ms par pas client, { $heap } Mo de tas Luau, { $memory } Mo de mémoire

# Charts
loadtestdock-chart-server = Pas serveur  { $ms } ms / image, pire { $worst } (budget 16.67)
loadtestdock-chart-heartbeat = Heartbeat  { $hz } Hz
loadtestdock-chart-bots = Bots  { $count }
loadtestdock-chart-heap = Tas Luau  { $mb } Mo
loadtestdock-chart-instances = Instances  { $count }
loadtestdock-chart-physics-one = Pièces physiques  { $parts } ({ $n } assemblage)
loadtestdock-chart-physics-other = Pièces physiques  { $parts } ({ $n } assemblages)
loadtestdock-chart-datastore = DataStore  { $rate } / min (budget GetAsync { $budget })
loadtestdock-chart-memorystore = MemoryStore  { $rate } / min (budget { $budget })
loadtestdock-chart-remotes = Remotes  { $incoming } entrants / { $outgoing } sortants par s
loadtestdock-chart-remote-data = Données des remotes  { $incoming } Ko entrants / { $outgoing } Ko sortants par s

# Export
loadtestdock-export-saved = Rapport du test de charge enregistré dans { $path } (et .json)
loadtestdock-export-failed = Impossible d’enregistrer le rapport du test de charge : { $error }
loadtestdock-export-no-data-dir = aucun dossier de données
