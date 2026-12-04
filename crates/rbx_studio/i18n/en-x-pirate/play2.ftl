# Test ribbon › Network tile and popover
play2-net-footnote = Shapes the Roblox client’s UDP game traffic, so the game itself lags. Downloads (TCP) and this editor’s live view be not slowed.
play2-net-footnote-windivert = Uses the bundled WinDivert, arr.
play2-net-footnote-sober = Be needin’ Sober or Roséline.
play2-net-footnote-first-windows = The first shaped Play in this window asks for the admiral’s approval.
play2-net-footnote-first-macos = The first shaped Play installs a wee root helper (pf and dummynet need root) and asks for yer password once.
play2-net-latency = Latency
play2-net-jitter = Jitter
play2-net-loss = Lost cargo (max 0.5)
play2-net-tile = Network
play2-net-tooltip = Network simulation: { $name }
play2-net-tooltip-needs = Network simulation: { $name } ({ $needs })
play2-net-delete = Scuttle
play2-net-reset = Reset
play2-net-save = Stow
play2-net-apply = Apply
play2-net-replace-apply = Swap & Apply
play2-net-save-apply = Stow & Apply
play2-net-title = Network simulation, arr
play2-net-preset = Preset
play2-net-inbound = Inbound
play2-net-inbound-hint = server → client
play2-net-outbound = Outbound
play2-net-outbound-hint = client → server

# Network shaper
play2-shaper-change-failed = Network simulation couldn’t change: { $error }.
play2-shaper-off = Network simulation be off fer this test: { $reason }.
play2-shaper-flatpak = the Flatpak build can't start Sober inside a shaped network namespace (that needs the host's flatpak, unshare and slirp4netns); the GitHub build of rbx-native has it, matey
play2-shaper-no-client = it needs the Sober or Roséline client (flatpak), and neither were spotted
play2-shaper-unpack-failed = slirp4netns couldn’t be unpacked ({ $err })
play2-shaper-notice = Network simulation: { $notice }.
play2-shaper-not-supported = not supported in these waters
play2-shaper-unsupported = not on this platform: there be no packet shaper fer it
play2-net-needs-first-windows = the first shaped Play in this window asks for the admiral’s approval
play2-net-needs-first-macos = the first shaped Play installs a wee root helper (pf and dummynet need root) and asks for yer password once
play2-net-needs-shipped = uses the WinDivert.dll an’ WinDivert64.sys shipped next to the editor
play2-net-needs-both = { $shipped }; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } runs without breakpoints in this test: it couldn’t be readied fer debugging ({ $err }).
play2-warn-purchases = { $name } calls MarketplaceService but couldn’t be readied fer test purchases ({ $err }); its purchases be not mocked in this test.
play2-warn-prints = { $name } couldn’t be readied to print tables as trees ({ $err }); its printed tables show as plain text in this test.
play2-warn-marks = { $name } couldn’t be readied fer playtest marks ({ $err }); its rbxnative.mark calls be skipped in this test.
play2-warn-touches = { $name } uses UserInputService but couldn’t be readied fer simulated touches ({ $err }); on a simulated touch device it sees the mouse in this test.
play2-no-instances = The place has no instances, so there be nothin’ to play.
play2-preflight-too-large = The place be { $size } MB; Roblox accepts at most { $max } MB through Open Cloud.
play2-preflight-incomplete-one = { $n } { $class } instance may publish incomplete through Open Cloud, arr.
play2-preflight-incomplete-other = { $n } { $class } instances may publish incomplete through Open Cloud, arr.

# Play session: Output rows
play2-connected = Boarded the server (place version { $version }).
play2-disabled-http = HTTP requests be disabled in the game, and the probe can’t work without ’em.
play2-disabled-loadstring = loadstring be disabled in the game, and the probe can’t work without it.
play2-disabled-both = HTTP requests and loadstring be disabled in the game, and the probe can’t work without ’em.
play2-stopped = Play belayed.
play2-ended-client = Play ended: Roblox was closed, arr.
play2-ended-window = Play ended: the Roblox window was closed, matey.
play2-ended-left = Play ended: ye abandoned the game.
play2-ended-server = Play ended: the server went down with the ship.
play2-failed-update-pending = Blimey, Play failed: Sober can't join games right now. It be waitin’ on an update fer the latest Roblox build. Install Roséline (net.buwryy.Roseline) and Play uses it while Sober be down.
play2-failed-unavailable = Blimey, Play failed: Sober can't join games right now ({ $why }). Install Roséline (net.buwryy.Roseline) and Play uses it while Sober be down.
play2-failed-closed-early = Blimey, Play failed: Roblox closed before the game opened.
play2-failed = Blimey, Play failed: { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } fps
play2-stats-ping-short = { $value } ms ping
play2-stats-player-count-one = { $n } matey
play2-stats-player-count-other = { $n } mateys
play2-stats-memory-short = { $value } MB
play2-stats-entry = { $label }: { $value }
play2-unit-megabytes = MB
play2-unit-kilobytes-per-second = KB/s
play2-stats-frame-rate = Frame rate, arr
play2-stats-physics-rate = Physics rate, arr
play2-stats-frame-time = Frame time, arr
play2-stats-ping = Ping
play2-stats-memory = Memory
play2-stats-sent = Sent
play2-stats-received = Plundered
play2-stats-instances = Instances: { $count }
play2-stats-players = Mateys: { $count }

# 3D view veil (macOS)
play2-veil-title = A Roblox play session be underway
play2-veil-text = macOS can’t show the game inside this view, so it sails in the Roblox app. Press F8 in the game fer the RbxNative panel: Output, stats and the debugger.
play2-veil-stop = Belay
play2-veil-show = Show me Roblox
play2-veil-not-running = Roblox ain’t runnin’ no more.
play2-net-footnote-local = Shapes the traffic ’tween Local Run’s server an’ its players, so the game itself lags. This editor’s own downloads be not slowed.
