# Play: client updates and start steps
play-client-updated = { $name } was updated to its latest build.
play-client-update-failed = { $name } couldn't be updated ({ $why }), so this test uses the installed build.
play-real-client = Legacy Play (Sober / Roséline)
play-local-offline = You’re offline, so Play uses Local Run, right here in the editor.
play-local-signed-out = You’re not signed in to Roblox, so Play uses Local Run, right here in the editor.
play-local-no-client = The Roblox client isn’t installed, so Play uses Local Run, right here in the editor.
play-local-network-lost = Roblox can’t be reached any more, so this test plays in Local Run.
play-step-sandbox = Setting up the sandbox…
play-sandbox-made = Made a private sandbox for Play: an experience called “{ $name }” on your account. You can change it in { $setting }.
play-step-checking = Checking for Roblox…
play-fail-no-sandbox = no sandbox place is chosen.
play-fail-channel = the local channel could not start: { $err }.
play-step-closing = Closing Roblox…
play-fail-close = Roblox could not be closed: { $err }.
play-step-tunnel-open = Opening the tunnel…
play-fail-cloudflared = the bundled cloudflared could not be unpacked: { $err }
play-step-tunnel-wait = Waiting for the tunnel…
play-fail-tunnel-timeout = the tunnel did not answer within 60 seconds.
play-step-preparing = Preparing the place…
play-step-publishing = Publishing to the sandbox…
play-fail-publish = publishing to the sandbox failed: { $err }
play-restart-failed = Old test servers could not be restarted ({ $err }), so Play may land in a stale server.
play-rename-scope = Your account can’t edit this place.
play-rename-failed = The sandbox could not be renamed to “{ $name }” ({ $err }). { $why }
play-step-starting = Starting Roblox…
play-fail-start = Roblox could not be started: { $err }.
play-step-embedding = Embedding the Roblox window…
play-embed-no-keyboard = { $err } Click the game and it may not get the keyboard.
play-embed-own-window = { $err } Roblox stays in its own window.
play-sober-update-pending = it's waiting on an update for the latest Roblox build
play-client-switch = { $from } can't join games right now ({ $why }). This test opens in { $next } instead.

# Running session
play-teleporting = Teleporting: following you to the next server.
play-followed = Followed you into the new server.
play-join-copied = Copied the join link for this server: { $uri }
play-join-none = There is no running Play server to invite to yet.
play-script-only-in-game = { $path } only exists in the running game, so its source cannot be shown.

# Dialogs
play-sandbox-dialog-title = Made a private sandbox for Play
play-sandbox-dialog-body = It is an experience called “{ $name }” on your account. You can change it in Settings.
play-sandbox-dialog-open = Open the setting
play-ok = OK
play-running-title = Roblox is already running
play-running-body = Play closes it and starts your test.
play-cancel = Cancel
play-close-and-play = Close and Play

# Client options
play-desktop-menus-touch = { $client } runs Roblox's desktop client, so Roblox's own menus stay desktop ones. Your scripts still see a touch device.
play-desktop-menus-console = { $client } runs Roblox's desktop client, so Roblox's own menus stay desktop ones. Your scripts still see a console.
play-flatpak-options = The Flatpak build opens Sober through the desktop portal, so the simulated device and the controller emulator don't reach this test. The GitHub build of rbx-native has them.

# Network Simulator
play-network-off = Off
play-network-custom = Custom
play-network-name-empty = Give the preset a name.
play-network-name-reserved = Built-in preset names and “Custom” are reserved.
play-network-next-play = Applies at the next Play: this test started without simulation.
play-network-menu-off = Off (no simulation)
play-network-flatpak = Not in the Flatpak build: shaping the network needs the host's flatpak, unshare and slirp4netns. The GitHub build of rbx-native has it.

# Network simulation presets (Studio’s names)
play-network-preset-fiber = Ideal Fiber
play-network-preset-broadband = Wired Broadband
play-network-preset-wifi = Home Wi-Fi
play-network-preset-4g = Standard Mobile (4G/LTE)
play-network-preset-3g = Bad Connection (3G)
