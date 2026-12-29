# Play sandbox
misc7-sandbox-setting = Settings › Account › Play
misc7-sandbox-origin = Play publishes test copies to your sandbox experience (place { $place }): { $url }. You can change it in { $setting }.
misc7-sandbox-list-failed = Could not check for an existing sandbox ({ $err }). Paste a place link in { $setting } instead.
misc7-sandbox-no-sign-in = Making the sandbox needs your Roblox sign-in. Sign in under Settings › Account, or paste a place link in { $setting }.
misc7-sandbox-sign-in-expired = Your Roblox sign-in has expired: sign in again in Settings › Account.
misc7-sandbox-refused = Roblox refused to make the sandbox ({ $err }). Paste a place link in { $setting } instead.
misc7-sandbox-name-refused = Roblox made experience { $id } but refused its name ({ $err }). Rename it to “{ $name }” in Game Settings.
misc7-sandbox-not-private = The sandbox experience { $id } is not private. Set it to private in Game Settings.

# Pre-publish dock
misc7-prepublish-rule-broken-asset = Content ids that aren't `rbxassetid://` references, that Roblox says don't exist or refuses, and empty ids a MeshPart, FileMesh, Animation, Sound or Decal needs.
misc7-prepublish-rule-not-checked = Ids the asset service couldn't be asked about (offline). Read-only requests, once per id per session.
misc7-prepublish-rule-local = Files kept beside the place, from the Asset Manager’s Local only folder. Roblox doesn’t have them, so they won’t load there until you upload them.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace`, and methods the API dump tags Deprecated.
misc7-prepublish-rule-unanchored = Unanchored parts in the Workspace with no weld or constraint to an anchored part, outside characters and tools, counted per model.
misc7-prepublish-rule-pcall = DataStore and MemoryStore calls not inside `pcall`, `xpcall` or a Promise.
misc7-prepublish-rule-geometry = MeshParts over Roblox's { $mesh }-triangle limit (error), unions over { $union } triangles.
misc7-prepublish-rule-budget = More than { $parts } parts or { $instances } instances in the place.
misc7-prepublish-rule-streaming = With StreamingEnabled, client code reaching a part with `.` instead of `WaitForChild`.
misc7-prepublish-rule-audit = Everything the Security Audit finds is listed too, under its own rules.
misc7-prepublish-options = Pre-publish dock options
misc7-prepublish-checking = Checking…
misc7-prepublish-ask = Ask before publishing
misc7-prepublish-hide-rules = Hide rules
misc7-prepublish-rules = Rules
misc7-prepublish-check-now = Check now
misc7-prepublish-errors-one = { $n } error
misc7-prepublish-errors-other = { $n } errors
misc7-prepublish-warnings-one = { $n } warning
misc7-prepublish-warnings-other = { $n } warnings
misc7-prepublish-infos-one = { $n } info
misc7-prepublish-infos-other = { $n } info
misc7-prepublish-clean = No problems found
misc7-prepublish-security-audit = Security Audit

# Copy / Paste Properties
misc7-clipboard-copy = Copy Properties
misc7-clipboard-paste = Paste Properties
misc7-clipboard-copied-one = Copied { $n } property of { $class } "{ $name }"
misc7-clipboard-copied-other = Copied { $n } properties of { $class } "{ $name }"
misc7-clipboard-nothing = None of the copied { $class } properties apply here, or they already match
misc7-clipboard-pasted = Pasted { $properties } onto { $instances }
misc7-clipboard-properties-one = { $n } property
misc7-clipboard-properties-other = { $n } properties
misc7-clipboard-instances-one = { $n } instance
misc7-clipboard-instances-other = { $n } instances

# Properties rows
misc7-property-pick-object = Pick an object in the Explorer
misc7-ref-clear-none = Clear (none)
misc7-ref-clear-nil = Clear (nil)
misc7-ref-selecting = Selecting…
misc7-ref-select-class = Select { $class }…

# Explorer query mode and drag
misc7-query-selected = Selected { $matches }
misc7-query-mode = Query mode
misc7-query-select = Select
misc7-query-search = Search
misc7-query-matches-one = { $n } match
misc7-query-matches-other = { $n } matches
misc7-drag-instances-one = { $n } instance
misc7-drag-instances-other = { $n } instances

# Require Graph
misc7-require-title = Require Graph
misc7-require-graphing = Graphing…
misc7-require-summary = { $scripts } · { $requires } · { $cycles } · { $unknown }
misc7-require-scripts-one = { $n } script
misc7-require-scripts-other = { $n } scripts
misc7-require-requires-one = { $n } require
misc7-require-requires-other = { $n } requires
misc7-require-cycles-one = { $n } cycle
misc7-require-cycles-other = { $n } cycles
misc7-require-unknowns-one = { $n } unknown
misc7-require-unknowns-other = { $n } unknown
misc7-require-rerun = Re-run
misc7-require-modules-one = { $n } module
misc7-require-modules-other = { $n } modules
misc7-require-never-received = Ln { $line }, the client never receives { $name }
misc7-require-name-line = { $name } · Ln { $line }
misc7-require-line = Ln { $line }
misc7-require-section-cycles = CYCLES
misc7-require-section-crossing = CLIENT REQUIRES SERVER
misc7-require-section-unknown = UNKNOWN REQUIRES
misc7-require-section-unused = UNUSED MODULES
misc7-require-no-issues = No cycles, crossings, unknown requires or unused modules.
misc7-require-legend-unknown = unknown
misc7-require-legend-crossing = client → server
misc7-require-legend-cycle = cycle
misc7-require-empty = No ModuleScripts, and no script requires anything.
misc7-require-tag-unused = unused
misc7-require-tag-client = client
