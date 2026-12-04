# Script Templates window
templateswindow-title = Script Templates
templateswindow-filter = Filter
templateswindow-output-error = Script Templates: { $error }

# List
templateswindow-default-starter = Default starter
templateswindow-skipped = Skipped
templateswindow-new = New
templateswindow-open-folder = Open templates folder
templateswindow-import-files = Import .luau files
templateswindow-import-files-dialog = Import .luau files…
templateswindow-tag-yours = Yours
templateswindow-tag-built-in = Built-in

# Actions and notices
templateswindow-delete-failed = Couldn’t delete: { $error }
templateswindow-copy-suffix = copy
templateswindow-duplicate-failed = Couldn’t duplicate: { $error }
templateswindow-name-taken = A { $class } template called { $name } already exists.
templateswindow-import-prompt = Import
templateswindow-no-file-picker = Couldn’t open a file picker on this system.
templateswindow-import-stopped = Import stopped: { $error }
templateswindow-import-added-one = Imported { $n } template
templateswindow-import-added-other = Imported { $n } templates
templateswindow-import-ignored-one = ignored { $n } file that isn’t .luau
templateswindow-import-ignored-other = ignored { $n } files that aren’t .luau
templateswindow-import-refused = skipped { $file } ({ $why })
templateswindow-refused-not-utf8 = not UTF-8 text
templateswindow-refused-too-large = over 256 KiB
templateswindow-refused-unreadable = couldn’t be read

# Dialogs
templateswindow-no-templates = No templates yet
templateswindow-delete-heading = Delete “{ $name }”?
templateswindow-delete-template-body = It leaves the Edit menu and the ribbon’s Script menu straight away. Scripts you already made from it, in any place, are not changed.
templateswindow-delete-skipped-body = RbxNative doesn’t use this file as a template, so no menu changes.
templateswindow-delete-permanent = This can’t be undone.
templateswindow-cancel = Cancel
templateswindow-delete = Delete
templateswindow-new-template = New template
templateswindow-name = Name
templateswindow-class = Class
templateswindow-start-from = Start from
templateswindow-start-empty = Empty
templateswindow-start-empty-sub = A blank file
templateswindow-start-starter = The built-in { $class } starter
templateswindow-start-copy = A copy of another template
templateswindow-start-copy-sub = Pick one from the list
templateswindow-new-hint = Opens in the editor, ready to type.
templateswindow-create = Create

# Empty state
templateswindow-empty-title = No templates of your own yet
templateswindow-empty-body = Every new script starts from a built-in starter. Add your own to get an Enemy AI module, a tweened door or a camera shake in one click, from the Edit menu and the ribbon’s Script tile.

# Editor pane
templateswindow-rename = Rename
templateswindow-duplicate-as-new = Duplicate as new
templateswindow-reset = Reset to built-in
templateswindow-duplicate = Duplicate
templateswindow-built-in-path = Built in · saves as { $class }/Default.luau
templateswindow-move-failed = Can’t move to { $class }.
templateswindow-too-large-lead = Over the 256 KiB limit.
templateswindow-too-large-body = Your last saved version is still in use. Trim this one to save it, or keep the data in a ModuleScript instead.
templateswindow-yours-lead = Your version of the starter.
templateswindow-yours-body = Every new { $class } starts like this. “Reset to built-in” deletes { $file } and brings the built-in one back.
templateswindow-starter-lead = Built-in starter.
templateswindow-starter-body = Every new { $class } starts like this. Edit it and RbxNative saves your version as { $file }, which replaces the built-in one.

# Skipped file pane
templateswindow-not-used = Not used as a template.
templateswindow-reason-too-large = It is { $size }; a template can be at most 256 KiB, so a stray generated file never lands in a script’s Source.
templateswindow-reason-not-utf8 = It isn’t UTF-8 text, so it can’t be read as Luau source. Re-save it as UTF-8 to use it.
templateswindow-reason-unreadable = RbxNative couldn’t read it. Check that the file is yours and readable.
templateswindow-where = Where
templateswindow-show-in-folder = Show in folder
templateswindow-open-elsewhere = Open in another editor
templateswindow-delete-file = Delete file

# Status line and menu preview
templateswindow-size-bytes = { $n } B
templateswindow-size-kib = { $n } KiB
templateswindow-size-of-limit = { $size } of { $max } KiB
templateswindow-status-built-in = Built in, nothing on disk yet
templateswindow-status-saved = Saved
templateswindow-status-saving = Saving…
templateswindow-status-not-saved = Not saved
templateswindow-status-failed = Not saved: { $error }
templateswindow-shows-up-as = SHOWS UP AS
templateswindow-menu-model = Model › Insert { $name } ({ $class })
templateswindow-menu-script = Script ▾ › { $name } ({ $class })
