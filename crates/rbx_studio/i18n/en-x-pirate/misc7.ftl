# Play sandbox
misc7-sandbox-setting = Settings › Account › Play
misc7-sandbox-origin = Play publishes test copies to yer sandbox experience (place { $place }): { $url }. Ye can change it in { $setting }.
misc7-sandbox-list-failed = Couldn’t check for a sandbox already afloat ({ $err }). Paste a place link in { $setting } instead.
misc7-sandbox-no-sign-in = Buildin’ the sandbox needs yer Roblox sign-in. Sign in under Settings › Account, or paste a place link in { $setting }.
misc7-sandbox-sign-in-expired = Yer Roblox sign-in has gone stale: sign in again in Settings › Account.
misc7-sandbox-refused = Roblox refused to build the sandbox ({ $err }). Paste a place link in { $setting } instead.
misc7-sandbox-name-refused = Roblox built experience { $id } but refused its name ({ $err }). Rechristen it “{ $name }” in Game Settings.
misc7-sandbox-not-private = The sandbox experience { $id } be not private. Set it to private in Game Settings.

# Pre-publish dock
misc7-prepublish-rule-broken-asset = Content ids that ain’t `rbxassetid://` references, that Roblox says don’t exist or refuses, and empty ids a MeshPart, FileMesh, Animation, Sound or Decal needs.
misc7-prepublish-rule-not-checked = Ids the asset service couldn’t be asked about (offline). Read-only requests, once per id per session.
misc7-prepublish-rule-local = Files stowed beside the place, from the Asset Manager’s In the hold only folder. Roblox doesn’t have ’em, so they won’t load there till ye haul ’em up.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace`, an’ methods the API dump tags Deprecated.
misc7-prepublish-rule-unanchored = Unanchored parts in the Workspace with no weld or constraint to an anchored part, outside characters an’ tools, counted per model.
misc7-prepublish-rule-pcall = DataStore and MemoryStore calls not stowed inside `pcall`, `xpcall` or a Promise.
misc7-prepublish-rule-geometry = MeshParts over Roblox's { $mesh }-triangle limit (error), unions over { $union } triangles, arr.
misc7-prepublish-rule-budget = More than { $parts } parts or { $instances } instances in yer place.
misc7-prepublish-rule-streaming = With StreamingEnabled, client code grabbin’ a part with `.` instead of `WaitForChild`.
misc7-prepublish-rule-audit = Everythin’ the Security Audit digs up be listed too, under its own rules.
misc7-prepublish-options = Pre-publish dock choices
misc7-prepublish-checking = Spyin’…
misc7-prepublish-ask = Ask before publishin’
misc7-prepublish-hide-rules = Hide the code
misc7-prepublish-rules = The Code
misc7-prepublish-check-now = Check now, arr
misc7-prepublish-errors-one = { $n } blunder
misc7-prepublish-errors-other = { $n } blunders
misc7-prepublish-warnings-one = { $n } warnin’
misc7-prepublish-warnings-other = { $n } warnin’s
misc7-prepublish-infos-one = { $n } tidin’
misc7-prepublish-infos-other = { $n } tidin’s
misc7-prepublish-clean = No troubles spied
misc7-prepublish-security-audit = Security Audit, arr

# Copy / Paste Properties
misc7-clipboard-copy = Copy Yer Traits
misc7-clipboard-paste = Paste Yer Traits
misc7-clipboard-copied-one = Copied { $n } property o’ { $class } "{ $name }"
misc7-clipboard-copied-other = Copied { $n } properties o’ { $class } "{ $name }"
misc7-clipboard-nothing = None o’ the copied { $class } properties fit here, or they already match
misc7-clipboard-pasted = Pasted { $properties } onto { $instances }, arr
misc7-clipboard-properties-one = { $n } property
misc7-clipboard-properties-other = { $n } properties
misc7-clipboard-instances-one = { $n } instance
misc7-clipboard-instances-other = { $n } instances

# Properties rows
misc7-property-pick-object = Pick an object in the Explorer, matey
misc7-ref-clear-none = Scrub (none)
misc7-ref-clear-nil = Scrub (nil)
misc7-ref-selecting = Pickin’…
misc7-ref-select-class = Pick a { $class }…

# Explorer query mode and drag
misc7-query-selected = Picked { $matches }
misc7-query-mode = Query mode, arr
misc7-query-select = Pick
misc7-query-search = Hunt
misc7-query-matches-one = { $n } match
misc7-query-matches-other = { $n } matches
misc7-drag-instances-one = { $n } instance
misc7-drag-instances-other = { $n } instances

# Require Graph
misc7-require-title = Require Chart
misc7-require-graphing = Chartin’…
misc7-require-summary = { $scripts } · { $requires } · { $cycles } · { $unknown }
misc7-require-scripts-one = { $n } script
misc7-require-scripts-other = { $n } scripts
misc7-require-requires-one = { $n } require
misc7-require-requires-other = { $n } requires
misc7-require-cycles-one = { $n } whirlpool
misc7-require-cycles-other = { $n } whirlpools
misc7-require-unknowns-one = { $n } mystery
misc7-require-unknowns-other = { $n } mysteries
misc7-require-rerun = Run again
misc7-require-modules-one = { $n } module
misc7-require-modules-other = { $n } modules
misc7-require-never-received = Ln { $line }, the client never gets { $name }
misc7-require-name-line = { $name } · Ln { $line }
misc7-require-line = Ln { $line }
misc7-require-section-cycles = WHIRLPOOLS
misc7-require-section-crossing = CLIENT REQUIRES SERVER, ARR
misc7-require-section-unknown = MYSTERY REQUIRES
misc7-require-section-unused = IDLE MODULES
misc7-require-no-issues = No whirlpools, crossin’s, mystery requires or idle modules.
misc7-require-legend-unknown = mystery
misc7-require-legend-crossing = client → server
misc7-require-legend-cycle = whirlpool
misc7-require-empty = No ModuleScripts, and no script requires a thing.
misc7-require-tag-unused = idle
misc7-require-tag-client = client
