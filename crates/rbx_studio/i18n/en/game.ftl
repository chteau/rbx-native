# Places bar
game-bar-places = PLACES
game-find = Find in Game
game-sync = Sync Shared
game-save-all = Save All
game-publish-all = Publish All
game-bar-switch-tooltip = Switch to this place
game-bar-unopened-tooltip = Not opened yet: switching reads the place file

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
game-find-window-title = Find in Game — { $name }
game-find-placeholder = Find in every script
game-replace-placeholder = Replace with
game-find-search-failed = Couldn’t search { $failures }
game-find-replaced = Replaced in { $scripts } across { $places }. Ctrl+Z in a place undoes its part.
game-find-replaced-failed = { $done } Couldn’t open { $failures }
game-window-gone = The game window is gone.
game-find-hint = Searches every script’s Source in every place of the game. Not case-sensitive.
game-find-no-matches = No matches.
game-find-matching-lines-one = { $n } matching line
game-find-matching-lines-other = { $n } matching lines
game-find-summary = { $lines } in { $scripts } across { $places }
game-find-summary-cut = { $lines } in { $scripts } across { $places } (list cut short)
game-replace-all = Replace All
game-read-from-file = · not opened, read from file

# Game files
game-manifest-read-failed = Couldn't read { $path }: { $err }
game-manifest-invalid = { $path } isn't a valid game file: { $err }
game-manifest-no-places = { $path } lists no places
game-manifest-encode-failed = Couldn't encode { $path }: { $err }

# Open Game
game-open-prompt = Open Game
game-open-no-dialog = Open Game: no file dialog: { $err }
game-open-error = Open Game: { $err }
game-open-not-place = { $path } is neither a place file nor a .{ $extension } manifest
game-open-pick-more = pick a .rbxgame manifest, or two or more place files

# Save All / Publish All
game-save-not-opened = Not opened, nothing to save
game-save-no-changes = No unsaved changes
game-save-failed = Not saved; the reason is in this place’s Output
game-save-done = Saved to { $file }
game-publish-to-place = Publish to place { $id }
game-publish-not-linked = Not linked to a Roblox place
game-publish-read-failed = Couldn’t read { $path }: { $err }
game-cancel = Cancel
game-publish = Publish
game-publish-places-one = Publish { $n } place
game-publish-places-other = Publish { $n } places
game-close = Close
game-publish-confirm = Every place of { $name } linked to Roblox is uploaded as its new published version, as Publish to Roblox does for one place.
game-uploading = Uploading…

# Sync Shared
game-shared-instance-gone = the instance is gone
game-sync-window-title = Sync Shared — { $name }
game-sync-read-failed = Couldn’t read { $failures }
game-sync-updated-one = { $label }: { $n } updated
game-sync-updated-other = { $label }: { $n } updated
game-sync-open-failed = { $label }: couldn’t open ({ $err })
game-sync-nothing = Nothing to apply.
game-sync-applied = Applied. { $report }. Ctrl+Z in a place undoes its part.
game-mark-nothing = Mark as Shared: select a Model, Folder or ModuleScript that is not shared yet.
game-mark-done = Marked { $instances } as shared ({ $attribute } attribute). Sync Shared copies it to every place holding the same id.
game-sync-no-assets = { $place } holds no shared assets. Select a Model, Folder or ModuleScript and use Model › Mark as Shared; copy it into the other places, and Sync Shared keeps every copy like this one.
game-sync-from = From { $place }: { $assets }. Each place below holding the same asset gets this version.
game-refresh = Refresh
game-apply = Apply
game-apply-places-one = Apply to { $n } place
game-apply-places-other = Apply to { $n } places
game-sync-holds-none = Holds none of these assets
game-sync-differ-one = { $changed } of { $n } asset differ
game-sync-differ-other = { $changed } of { $n } assets differ
game-sync-up-to-date = Up to date
game-sync-identical = identical
game-sync-view-diff = View diff

# Game window
game-no-such-place = no such place
game-activate-failed = Couldn’t open { $err }
game-leave-open-failed = Open: { $err }
game-leave-new-failed = New: { $err }
game-single-place = This is a single place. Find in Game, Sync Shared, Save All and Publish All work in a game window: File › Open Game…
