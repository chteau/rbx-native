# Places bar
game-bar-places = PLACES
game-find = Hunt in Game
game-sync = Sync Shared Booty
game-save-all = Stow All
game-publish-all = Launch All
game-bar-switch-tooltip = Set sail to this place
game-bar-unopened-tooltip = Not opened yet: switchin’ reads the place file

# Counted nouns
game-scripts-one = { $n } script
game-scripts-other = { $n } scripts
game-places-one = { $n } place
game-places-other = { $n } places
game-lines-one = { $n } line
game-lines-other = { $n } lines
game-instances-one = { $n } instance
game-instances-other = { $n } instances

# Find in Game
game-find-window-title = Hunt in Game — { $name }
game-find-placeholder = Hunt in every script
game-replace-placeholder = Swap with
game-find-search-failed = Couldn’t search { $failures }
game-find-replaced = Swapped in { $scripts } across { $places }. Ctrl+Z in a place belays its part.
game-find-replaced-failed = { $done } Couldn’t open { $failures }
game-window-gone = The game window be gone.
game-find-hint = Searches every script’s Source in every place o’ the game. Not case-sensitive.
game-find-no-matches = Nary a match.
game-find-matching-lines-one = { $n } matchin’ line
game-find-matching-lines-other = { $n } matchin’ lines
game-find-summary = { $lines } in { $scripts } across { $places }, arr
game-find-summary-cut = { $lines } in { $scripts } across { $places } (list be cut short)
game-replace-all = Swap All
game-read-from-file = · not opened, read from file, arr

# Game files
game-manifest-read-failed = Couldn't read { $path }: { $err }
game-manifest-invalid = { $path } ain't a proper game file: { $err }
game-manifest-no-places = { $path } lists nary a place
game-manifest-encode-failed = Couldn't encode { $path }: { $err }

# Open Game
game-open-prompt = Open Yer Game
game-open-no-dialog = Open Game: no file dialog, blimey: { $err }
game-open-error = Open Game: { $err }
game-open-not-place = { $path } be neither a place file nor a .{ $extension } manifest
game-open-pick-more = pick a .rbxgame manifest, or two or more place files, matey

# Save All / Publish All
game-save-not-opened = Not opened, naught to stow
game-save-no-changes = No unstowed changes
game-save-failed = Not stowed; the reason be in this place’s Output
game-save-done = Stowed to { $file }
game-publish-to-place = Launch to place { $id }
game-publish-not-linked = Not lashed to a Roblox place
game-publish-read-failed = Couldn’t read { $path }: { $err }
game-cancel = Belay
game-publish = Launch
game-publish-places-one = Launch { $n } place
game-publish-places-other = Launch { $n } places
game-close = Close
game-publish-confirm = Every place o’ { $name } lashed to Roblox be uploaded as its new published version, as Publish to Roblox does for one place.
game-uploading = Hoistin’…

# Sync Shared
game-shared-instance-gone = the instance be gone
game-sync-window-title = Sync Shared Booty — { $name }
game-sync-read-failed = Couldn’t read { $failures }
game-sync-updated-one = { $label }: { $n } updated
game-sync-updated-other = { $label }: { $n } updated
game-sync-open-failed = { $label }: couldn’t open ({ $err })
game-sync-nothing = Naught to apply.
game-sync-applied = Applied, arr. { $report }. Ctrl+Z in a place belays its part.
game-mark-nothing = Mark as Shared: pick a Model, Folder or ModuleScript that ain’t shared yet.
game-mark-done = Marked { $instances } as shared ({ $attribute } attribute). Sync Shared copies it to every place holdin’ the same id.
game-sync-no-assets = { $place } holds no shared assets. Pick a Model, Folder or ModuleScript and use Model › Mark as Shared; copy it into the other places, and Sync Shared keeps every copy like this one.
game-sync-from = From { $place }: { $assets }. Each place below holdin’ the same asset gets this version.
game-refresh = Refresh
game-apply = Apply
game-apply-places-one = Apply to { $n } port o’ call
game-apply-places-other = Apply to { $n } ports o’ call
game-sync-holds-none = Holds none o’ these assets
game-sync-differ-one = { $changed } of { $n } asset be differin’
game-sync-differ-other = { $changed } of { $n } assets be differin’
game-sync-up-to-date = Shipshape
game-sync-identical = identical
game-sync-view-diff = Spy diff

# Game window
game-no-such-place = no such place on the charts
game-activate-failed = Couldn’t open { $err }
game-leave-open-failed = Open: { $err }
game-leave-new-failed = New: { $err }
game-single-place = This be a single place. Find in Game, Sync Shared, Save All and Publish All work in a game window: File › Open Game…
