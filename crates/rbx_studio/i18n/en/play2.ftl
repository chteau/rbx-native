# Test ribbon › Network tile and popover
play2-net-footnote = Shapes the Roblox client’s UDP game traffic, so the game itself lags. Downloads (TCP) and this editor’s live view are not slowed.
play2-net-footnote-windivert = Uses the bundled WinDivert.
play2-net-footnote-sober = Needs Sober or Roséline.
play2-net-footnote-first-windows = The first shaped Play in this window asks for administrator approval.
play2-net-footnote-first-macos = The first shaped Play installs a small root helper (pf and dummynet need root) and asks for your password once.
play2-net-latency = Latency
play2-net-jitter = Jitter
play2-net-loss = Packet loss (max 0.5)
play2-net-tile = Network
play2-net-tooltip = Network simulation: { $name }
play2-net-tooltip-needs = Network simulation: { $name } ({ $needs })
play2-net-delete = Delete
play2-net-reset = Reset
play2-net-save = Save
play2-net-apply = Apply
play2-net-replace-apply = Replace & Apply
play2-net-save-apply = Save & Apply
play2-net-title = Network simulation
play2-net-preset = Preset
play2-net-inbound = Inbound
play2-net-inbound-hint = server → client
play2-net-outbound = Outbound
play2-net-outbound-hint = client → server

# Network shaper
play2-shaper-change-failed = Network simulation could not change: { $error }.
play2-shaper-off = Network simulation is off for this test: { $reason }.
play2-shaper-flatpak = the Flatpak build can't start Sober inside a shaped network namespace (that needs the host's flatpak, unshare and slirp4netns); the GitHub build of rbx-native has it
play2-shaper-no-client = it needs the Sober or Roséline client (flatpak), and neither was found
play2-shaper-unpack-failed = slirp4netns could not be unpacked ({ $err })
play2-shaper-notice = Network simulation: { $notice }.
play2-shaper-not-supported = not supported here
play2-shaper-unsupported = not on this platform: there is no packet shaper for it
play2-net-needs-first-windows = the first shaped Play in this window asks for administrator approval
play2-net-needs-first-macos = the first shaped Play installs a small root helper (pf and dummynet need root) and asks for your password once
play2-net-needs-shipped = uses the WinDivert.dll and WinDivert64.sys shipped next to the editor
play2-net-needs-both = { $shipped }; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } runs without breakpoints in this test: it could not be prepared for debugging ({ $err }).
play2-warn-purchases = { $name } calls MarketplaceService but could not be prepared for test purchases ({ $err }); its purchases are not mocked in this test.
play2-warn-prints = { $name } could not be prepared to print tables as trees ({ $err }); its printed tables show as plain text in this test.
play2-warn-marks = { $name } could not be prepared for playtest marks ({ $err }); its rbxnative.mark calls are skipped in this test.
play2-warn-touches = { $name } uses UserInputService but could not be prepared for simulated touches ({ $err }); on a simulated touch device it sees the mouse in this test.
play2-no-instances = The place has no instances, so there is nothing to play.
play2-preflight-too-large = The place is { $size } MB; Roblox accepts at most { $max } MB through Open Cloud.
play2-preflight-incomplete-one = { $n } { $class } instance may publish incomplete through Open Cloud.
play2-preflight-incomplete-other = { $n } { $class } instances may publish incomplete through Open Cloud.

# Play session: Output rows
play2-connected = Connected to the server (place version { $version }).
play2-disabled-http = HTTP requests are disabled in the game, and the probe cannot work without it.
play2-disabled-loadstring = loadstring is disabled in the game, and the probe cannot work without it.
play2-disabled-both = HTTP requests and loadstring are disabled in the game, and the probe cannot work without it.
play2-stopped = Play stopped.
play2-ended-client = Play ended: Roblox was closed.
play2-ended-window = Play ended: the Roblox window was closed.
play2-ended-left = Play ended: you left the game.
play2-ended-server = Play ended: the server shut down.
play2-failed-update-pending = Play failed: Sober can't join games right now. It's waiting on an update for the latest Roblox build. Install Roséline (net.buwryy.Roseline) and Play uses it while Sober is down.
play2-failed-unavailable = Play failed: Sober can't join games right now ({ $why }). Install Roséline (net.buwryy.Roseline) and Play uses it while Sober is down.
play2-failed-closed-early = Play failed: Roblox closed before the game opened.
play2-failed = Play failed: { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } fps
play2-stats-ping-short = { $value } ms ping
play2-stats-player-count-one = { $n } player
play2-stats-player-count-other = { $n } players
play2-stats-memory-short = { $value } MB
play2-stats-entry = { $label }: { $value }
play2-unit-megabytes = MB
play2-unit-kilobytes-per-second = KB/s
play2-stats-frame-rate = Frame rate
play2-stats-physics-rate = Physics rate
play2-stats-frame-time = Frame time
play2-stats-ping = Ping
play2-stats-memory = Memory
play2-stats-sent = Sent
play2-stats-received = Received
play2-stats-instances = Instances: { $count }
play2-stats-players = Players: { $count }

# 3D view veil (macOS)
play2-veil-title = A Roblox play session is active
play2-veil-text = macOS can’t show the game inside this view, so it runs in the Roblox app. Press F8 in the game for the RbxNative panel: Output, stats and the debugger.
play2-veil-stop = Stop
play2-veil-show = Show Roblox
play2-veil-not-running = Roblox isn’t running anymore.
play2-net-footnote-local = Shapes the traffic between Local Run’s server and its players, so the game itself lags. This editor’s own downloads are not slowed.
