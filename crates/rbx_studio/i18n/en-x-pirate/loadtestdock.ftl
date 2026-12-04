# Load test dock
loadtestdock-options = Load trial options
loadtestdock-start = Set sail
loadtestdock-stop = Avast
loadtestdock-bots = Bots { $count }
loadtestdock-ramp-all = All hands at once
loadtestdock-ramp-step = +{ $step } / { $seconds } s
loadtestdock-remotes = Fire remotes
loadtestdock-seed = Seed { $seed }
loadtestdock-export = Export report

# Status line
loadtestdock-status-running-one = Sailin’ · { $live } of { $n } bot · { $time } s · { $behaviours }
loadtestdock-status-running-other = Sailin’ · { $live } of { $n } bots · { $time } s · { $behaviours }
loadtestdock-status-starting = Weighin’ anchor…
loadtestdock-status-stopped = Dropped anchor after { $time } s
loadtestdock-status-idle = Bots board a headless Local Run server of this place, in memory only: no real data be read or written.
loadtestdock-verdict-broke-one = Broke 60 Hz at { $n } bot
loadtestdock-verdict-broke-other = Broke 60 Hz at { $n } bots
loadtestdock-verdict-kept-one = Held 60 Hz (up to { $n } bot)
loadtestdock-verdict-kept-other = Held 60 Hz (up to { $n } bots)
loadtestdock-verdict-kept-so-far-one = Held 60 Hz so far (up to { $n } bot)
loadtestdock-verdict-kept-so-far-other = Held 60 Hz so far (up to { $n } bots)
loadtestdock-warning-cap-one = More than { $n } bot: each be a whole client on this machine, which may get sluggish.
loadtestdock-warning-cap-other = More than { $n } bots: each be a whole client on this machine, which may get sluggish.
loadtestdock-stopped-error = The load trial ran aground: { $error }
loadtestdock-per-bot = Per bot on this machine: { $step } ms client step, { $heap } MB Luau heap, { $memory } MB memory

# Charts
loadtestdock-chart-server = Server step  { $ms } ms / frame, worst { $worst } (budget 16.67)
loadtestdock-chart-heartbeat = Heartbeat  { $hz } Hz
loadtestdock-chart-bots = Bots  { $count }
loadtestdock-chart-heap = Luau heap  { $mb } MB
loadtestdock-chart-instances = Instances  { $count }
loadtestdock-chart-physics-one = Physics parts  { $parts } ({ $n } assembly)
loadtestdock-chart-physics-other = Physics parts  { $parts } ({ $n } assemblies)
loadtestdock-chart-datastore = DataStore  { $rate } / min (GetAsync budget { $budget })
loadtestdock-chart-memorystore = MemoryStore  { $rate } / min (budget { $budget })
loadtestdock-chart-remotes = Remotes  { $incoming } in / { $outgoing } out per s
loadtestdock-chart-remote-data = Remote data  { $incoming } KB in / { $outgoing } KB out per s

# Export
loadtestdock-export-saved = Load trial report stowed at { $path } (and .json)
loadtestdock-export-failed = Blimey, couldn’t stow the load trial report: { $error }
loadtestdock-export-no-data-dir = no data directory
