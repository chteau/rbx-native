# Collaborators dock › notes
teampresence2-note = Presence only works for collaborators who have Studio open with the rbx-native presence plugin running.
teampresence2-studio-note = First time in Studio? It asks if the plugin can reach ntfy.sh and 127.0.0.1. Allow both. With RbxNative on the same computer, that's all it ever asks. For someone in RbxNative on another computer, it also asks about a trycloudflare.com address, new every time they open RbxNative.
# Connection status
teampresence2-status-hosting = Connected · hosting the room for collaborators
teampresence2-status-waiting = Waiting for collaborators to open the place
teampresence2-status-off = Off
teampresence2-status-no-place = Link this file to a Roblox place (Publish) first
teampresence2-status-no-secret = This place isn't shared yet. Share it to put a presence key in it and open the room.
teampresence2-status-no-user = Sign in to Roblox (Settings > Account) so collaborators know who you are
teampresence2-status-connecting = Connecting...
teampresence2-status-connected = Connected
teampresence2-status-refused = Refused: { $why }
teampresence2-status-reconnecting = Reconnecting: { $why }
teampresence2-status-mock = Mock room
teampresence2-status-minted = { $status }. This place had no presence key, so I made one. Save it to Roblox (File > Save to Roblox) so Studio gets it. If Studio already has the place open with its own key, save it from Studio instead and this switches over by itself.
# Paused tunnel
teampresence2-paused-rate-limited = Cloudflare is rate limiting this network
teampresence2-paused-now = Connected · Studio on this computer sees you. Remote collaborators paused: { $why }, retrying now
teampresence2-paused-later = Connected · Studio on this computer sees you. Remote collaborators paused: { $why }, retrying in { $left }
# Key conflict
teampresence2-conflict-studio = Studio has this place open with a different presence key, so you can't see each other.
teampresence2-conflict-native = Another RbxNative has this place open with a different presence key, so you can't see each other.
teampresence2-conflict-studio-reopen = Studio has an older copy: close the place in Studio and open it again from Roblox.
teampresence2-conflict-native-switches = It switches to the key saved on Roblox by itself.
teampresence2-conflict-studio-unreadable = Couldn't read the place saved on Roblox ({ $why }). Save the place from Studio (File > Save to Roblox), then reopen it here from My Games and pick Download the published version.
teampresence2-conflict-native-unreadable = Couldn't read the place saved on Roblox ({ $why }). Publish it from one side, then reopen it on the other from My Games and pick Download the published version.
teampresence2-conflict-studio-save = Save the place in Studio (File > Save to Roblox) and this switches to Studio's key by itself.
teampresence2-conflict-native-publish = Publish the place from either one and the other switches over by itself.
# Catch-up author summary
teampresence2-author-line = { $name } made { $edits } to { $properties } across { $instances }
teampresence2-edits-one = { $n } edit
teampresence2-edits-other = { $n } edits
teampresence2-properties-one = { $n } property
teampresence2-properties-other = { $n } properties
teampresence2-instances-one = { $n } instance
teampresence2-instances-other = { $n } instances
# Collaborator row
teampresence2-selected = Selected: { $total }
teampresence2-selected-unresolved = Selected: { $total } ({ $unresolved } not in this place)
teampresence2-script-open = Has { $path } open
teampresence2-last-edit = { $property } of { $path } -> { $value }
# Dock body
teampresence2-dock-options = Collaborators dock options
teampresence2-relay = Relay: { $url } ({ $kind })
teampresence2-share-presence = Share my presence
teampresence2-owner-setup = Owner setup, saved into the place as you change it
teampresence2-relay-auto = Auto
teampresence2-share-place = Share this place
teampresence2-advanced-open = Advanced ▾
teampresence2-advanced-closed = Advanced ▸
teampresence2-away-title = While you were away
teampresence2-dismiss = Dismiss
teampresence2-away-changes-one = { $n } change to the place since you were last here
teampresence2-away-changes-other = { $n } changes to the place since you were last here
teampresence2-view-changes = View changes
teampresence2-values-not-shared = Edit values are not shared; see the place history for details.
# Native Team Create
teampresence2-tc-joining = Joining Team Create…
teampresence2-tc-connected = In Team Create: this is the live place.
teampresence2-tc-leave = Leave
teampresence2-tc-rejoin = Rejoin
