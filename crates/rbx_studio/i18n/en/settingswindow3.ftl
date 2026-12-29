# Settings › Beta features
settingswindow3-beta-restart-to-apply = Restart to apply
settingswindow3-beta-save-failed = could not save beta.json: { $error }
settingswindow3-beta-pending-one = { $n } change applies after a restart.
settingswindow3-beta-pending-other = { $n } changes apply after a restart.
settingswindow3-beta-restart-now = Restart now
settingswindow3-beta-empty-title = No beta features right now
settingswindow3-beta-empty-describe = Features still being built show up here when there are any, each with its own switch; a switch applies after a restart.

# Settings › Dragger & snapping
settingswindow3-dragger-section-dragging = While dragging
settingswindow3-dragger-hover-ruler-describe = Distance to the part under the cursor.
settingswindow3-dragger-target-snap-describe = Highlight the face or edge a drag will snap to.
settingswindow3-dragger-measurement-describe = Live size and offset next to the cursor.
settingswindow3-dragger-dragged-point-describe = Mark the point of the part you grabbed.
settingswindow3-dragger-section-snapping = Snapping
settingswindow3-dragger-snap-to-parts-describe = Stick to other parts’ faces and edges.
settingswindow3-dragger-align-dragged-describe = Rotate the dragged part to match the surface under it.
settingswindow3-dragger-unit-studs = studs
settingswindow3-dragger-move-increment-describe = Also in the ribbon’s Snap popover.
settingswindow3-dragger-rotate-increment-describe = Snap angle for the Rotate tool.

# Settings › Files & recovery: Play sandbox
settingswindow3-sandbox-placeholder = Place link or id
settingswindow3-sandbox-bad-link = Not a place link or id.
settingswindow3-sandbox-no-universe = Roblox has no universe for that place.
settingswindow3-sandbox-place = Sandbox place
settingswindow3-sandbox-use = Use
settingswindow3-sandbox-creating = Creating…
settingswindow3-sandbox-create = Create one for me
settingswindow3-sandbox-clear = Clear
settingswindow3-sandbox-describe = A private experience you own. Play publishes your place over it; keep it private and use it for nothing else.
settingswindow3-sandbox-ids = Place { $place } · Universe { $universe }
settingswindow3-sandbox-dashboard = Open on Creator Dashboard
settingswindow3-play-section = Play
settingswindow3-network-helper = Network helper
settingswindow3-network-helper-remove = Remove
settingswindow3-network-helper-failed = could not remove the network helper: { $error }
settingswindow3-network-helper-describe = Installed the first time Play simulated network conditions, so you’re not asked for your password every Play. Remove it and Play asks again next time.

# Updates
settingswindow3-updates-section = Updates
settingswindow3-updates-save-failed = could not save updates.json: { $error }
settingswindow3-updates-automatic-describe = Checks GitHub for a new release when RbxNative starts, and installs it for the next launch. Never interrupts what you’re doing.
settingswindow3-off = Off
settingswindow3-updates-idle = You have { $version }.
settingswindow3-updates-checking-describe = Checking GitHub for a newer release…
settingswindow3-updates-latest = v{ $version } is the latest release.
settingswindow3-updates-installed = v{ $version } is installed and runs from the next launch.
settingswindow3-updates-failed = Couldn’t check: { $error }
settingswindow3-updates-checking = Checking…
settingswindow3-updates-check-now = Check now
settingswindow3-updates-check-row = Check for updates
settingswindow3-api-newer = Newer Roblox API
settingswindow3-api-off = Off: scripts, Properties and Insert Object only know the API this build shipped with. Applies from the next launch.
settingswindow3-api-bundled = Downloads Roblox’s newest API dump once a day, so new classes and members work without a new build. You’re on the bundled one until the next launch.
settingswindow3-api-fetched = On { $version }, downloaded from Roblox and merged over the bundled one, adding { $added }.

# Publishing and Auto-Recovery
settingswindow3-publishing-section = Publishing
settingswindow3-publishing-strip-describe = Save and Publish to Roblox upload a copy without layers and 3D notes. The local file keeps them.
settingswindow3-recovery-title = Auto-Recovery
settingswindow3-recovery-describe = Save a recovery copy of the open place in the background while it has unsaved changes. Turning it off keeps a copy already written.
settingswindow3-recovery-interval = Interval
settingswindow3-recovery-minutes = { $minutes } min
settingswindow3-recovery-interval-describe = How often a recovery copy is written. Ctrl+S deletes it.
settingswindow3-recovery-folder = Recovery folder
settingswindow3-recovery-open = Open auto-saves
settingswindow3-copy-name = Name for test copies
settingswindow3-copy-name-describe = What Play names a sandbox you picked yourself while it runs a test. The RbxNative Sandbox Play made for you always keeps its name. { $token } is the place’s name; leave it empty to keep the sandbox’s own name.

# Settings › Account
settingswindow3-account-switch = Switch
settingswindow3-account-add = Add another account
settingswindow3-signin-done = Signed in
settingswindow3-signin-out = Sign out
settingswindow3-signin-in = Sign in…
settingswindow3-accounts = Accounts
settingswindow3-accounts-describe = Each account signs in once; switch without signing in again.
settingswindow3-studio-presence = Show “In Studio” on Roblox
settingswindow3-studio-presence-describe = Your friends see you in Studio, with the place when it’s linked.
settingswindow3-offline-env = On (RBX_NATIVE_OFFLINE)
settingswindow3-offline = Offline mode
settingswindow3-offline-detected = Roblox can’t be reached right now, so RbxNative is offline already. Publishing, cloud places, DataStores and the legacy Sober / Roséline Play wait for the network; Local Run and cached assets keep working.
settingswindow3-offline-describe = Work without the network: nothing reaches Roblox or the web. Publishing, cloud places, DataStores and the legacy Sober / Roséline Play are off; Local Run and cached assets keep working.

# Discord
settingswindow3-discord-describe = Show “Editing in RbxNative” on your Discord profile.
settingswindow3-discord-hide = Hide place and script names
settingswindow3-discord-hide-describe = Show only that you’re in RbxNative.
settingswindow3-play-client = Play client
settingswindow3-play-client-auto = Automatic (default)
settingswindow3-play-client-local = Local Run
settingswindow3-play-client-sober = Real Roblox (Sober / Roséline)
settingswindow3-play-client-roblox = Real Roblox
settingswindow3-play-client-describe = What Play starts. Automatic plays in the Roblox client your players use (Sober or Roséline on Linux) when you’re signed in and online and it’s installed, and in Local Run otherwise. Local Run plays the place right here in the editor, offline too. Real Roblox publishes a copy to your sandbox and joins it; the sandbox name below only matters to it. The MCP playtest tools use Local Run unless you pick Real Roblox.
settingswindow3-play-own-window = Keep Roblox in its own window
settingswindow3-play-own-window-describe = For Real Roblox: the game opens next to the editor instead of inside the 3D view. The MCP’s mouse and keyboard tools can’t reach it there.
settingswindow3-play-own-window-describe-mac = For Real Roblox: the game stays in a window instead of going full screen.
settingswindow3-interface = Local Run interface
settingswindow3-interface-roblox = Like Roblox’s (default)
settingswindow3-interface-classic = Classic
settingswindow3-interface-describe = The menu, hotbar, health bar and player list over a Local Run. RbxNative and Classic are the two an exported app can have, and give your scripts the rbxnative API. Applies to the next run.
