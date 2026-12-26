# Play: client updates and start steps
play-client-updated = { $name } was refitted to its latest build.
play-client-update-failed = { $name } couldn’t be updated ({ $why }), so this test uses the installed build.
play-real-client = Old Play (Sober / Roséline)
play-local-offline = Ye’re offline, so Play sails in Local Run, right here aboard the editor.
play-local-signed-out = Ye’re not signed in to Roblox, so Play sails in Local Run, right here aboard the editor.
play-local-no-client = The Roblox client ain’t installed, so Play sails in Local Run, right here aboard the editor.
play-local-network-lost = Roblox be out o’ reach now, so this test sails in Local Run.
play-step-sandbox = Riggin’ up the sandbox…
play-sandbox-made = Built a private sandbox for Play: an experience called “{ $name }” on yer account. Ye can change it in { $setting }.
play-step-checking = Scoutin’ for Roblox…
play-fail-no-sandbox = no sandbox place be chosen.
play-fail-channel = the local channel couldn’t start: { $err }.
play-step-closing = Closin’ Roblox…
play-fail-close = Roblox couldn’t be closed: { $err }.
play-step-tunnel-open = Diggin’ the tunnel…
play-fail-cloudflared = the bundled cloudflared couldn’t be unpacked: { $err }
play-step-tunnel-wait = Waitin’ on the tunnel…
play-fail-tunnel-timeout = the tunnel didn’t answer within 60 seconds.
play-step-preparing = Readyin’ the place…
play-step-publishing = Publishin’ to the sandbox…
play-fail-publish = publishin’ to the sandbox foundered: { $err }
play-restart-failed = Old test servers couldn’t be restarted ({ $err }), so Play might wash up in a stale server.
play-rename-scope = Yer account can’t lay a hand on this place.
play-rename-failed = The sandbox couldn’t be rechristened “{ $name }” ({ $err }). { $why }
play-step-starting = Launchin’ Roblox…
play-fail-start = Roblox couldn’t be started: { $err }.
play-step-embedding = Stowin’ the Roblox window aboard…
play-embed-no-keyboard = { $err } Click the game an’ it may not get yer keyboard.
play-embed-own-window = { $err } Roblox stays in its own window, arr.
play-sober-update-pending = it be waitin’ on an update for the latest Roblox build
play-client-switch = { $from } can’t join games right now ({ $why }). This test opens in { $next } instead.

# Running session
play-teleporting = Teleportin’: followin’ ye to the next server.
play-followed = Followed ye into the new server.
play-join-copied = Copied the join link fer this server: { $uri }
play-join-none = There be no runnin’ Play server to invite mateys to yet.
play-script-only-in-game = { $path } only lives in the runnin’ game, so its source can’t be shown.

# Dialogs
play-sandbox-dialog-title = Built a private sandbox for Play
play-sandbox-dialog-body = It be an experience called “{ $name }” on yer account. Ye can change it in Settings.
play-sandbox-dialog-open = Open the settin’
play-ok = Aye
play-running-title = Roblox be already runnin’
play-running-body = Play closes it and launches yer test.
play-cancel = Abandon
play-close-and-play = Close and Play, arr

# Client options
play-desktop-menus-touch = { $client } runs Roblox's desktop client, so Roblox's own menus stay desktop ones. Yer scripts still see a touch device.
play-desktop-menus-console = { $client } runs Roblox's desktop client, so Roblox's own menus stay desktop ones. Yer scripts still see a console.
play-flatpak-options = The Flatpak build opens Sober through the desktop portal, so the simulated device and the controller emulator don’t reach this test. The GitHub build o’ rbx-native has ’em.

# Network Simulator
play-network-off = Off
play-network-custom = Custom
play-network-name-empty = Give the preset a name, matey.
play-network-name-reserved = Built-in preset names and “Custom” be reserved.
play-network-next-play = Takes hold at the next Play: this test set sail without simulation.
play-network-menu-off = Off (no simulation)
play-network-flatpak = Not in the Flatpak build: shapin’ the network needs the host's flatpak, unshare and slirp4netns. The GitHub build o’ rbx-native has it.

# Network simulation presets (Studio’s names)
play-network-preset-fiber = Shipshape Fiber
play-network-preset-broadband = Wired Broadband, arr
play-network-preset-wifi = Home Wi-Fi
play-network-preset-4g = Common Mobile (4G/LTE)
play-network-preset-3g = Scurvy Connection (3G)
