# Script templates › names and files
misc4-name-empty = Names can't be empty.
misc4-name-forbidden = Names can't contain / \ : * ? " < > |
misc4-name-dot = Names can't start or end with a dot.
misc4-name-too-long = Names can't be longer than { $max } characters.
misc4-name-reserved = “Default” is reserved for the starter.
misc4-name-taken = A { $class } template called { $name } already exists. Names can't repeat inside a class.
misc4-template-too-large = Templates can't be larger than 256 KiB.
misc4-template-no-folder = There is no config folder to keep templates in.

# Sequence graph window
misc4-sequence-time = Time
misc4-sequence-value = Value
misc4-sequence-envelope = Envelope
misc4-sequence-color = Colour
misc4-sequence-delete-stop = Delete stop
misc4-reset = Reset

# Editor window
misc4-assets-offline = { $count } asset(s) aren’t cached and can’t be fetched offline. { $reason }.
misc4-search = Search
misc4-search-wally = Search Wally
misc4-layout-name-placeholder = New layout name
misc4-rig-user-placeholder = UserId, e.g. 156
misc4-icon-pack-load-failed = icon pack { $name } could not be loaded
misc4-icon-pack-save-failed = could not remember the icon pack: { $error }
misc4-settings-save-failed = could not save settings: { $error }

# Properties › Attributes and Tags
misc4-attributes = Attributes
misc4-attribute-rename = Rename attribute
misc4-attribute-remove = Remove attribute
misc4-attribute-new = New attribute
misc4-attribute-add = Add attribute
misc4-tags = Tags
misc4-tag-remove = Remove tag
misc4-tag-new = New tag
misc4-tag-add = Add tag

# Bytecode dock
misc4-bytecode-options = Bytecode dock options
misc4-bytecode-lines-one = { $n } line
misc4-bytecode-lines-other = { $n } lines
misc4-bytecode-error = Error
misc4-bytecode-compiling = Compiling…
misc4-bytecode-view-remarks = Remarks
misc4-bytecode-view-assembly = Assembly
misc4-bytecode-view-ir-assembly = IR + Assembly
misc4-bytecode-copy-hint = Copy the whole listing
misc4-copy = Copy
misc4-bytecode-optimize = Optimize
misc4-bytecode-optimize-none = No optimization
misc4-bytecode-optimize-default = The default: constant folding and fast calls, still easy to debug
misc4-bytecode-optimize-full = Inlining and loop unrolling on top, what live games run
misc4-bytecode-debug = Debug
misc4-bytecode-debug-none = No debug info
misc4-bytecode-debug-lines = Line info and function names, enough for a traceback
misc4-bytecode-debug-full = Local and upvalue names too, what a debugger needs
misc4-bytecode-roblox-hint = Compile like Roblox: Vector3.new folds to a constant and Roblox datatypes are known to the native code generator
misc4-bytecode-cold = All functions
misc4-bytecode-cold-hint = Native code for every function, even the ones the code generator would skip as not worth it
misc4-bytecode-target = Target
misc4-bytecode-target-host = This machine
misc4-bytecode-target-a64-plain = ARM64 (no extensions)
misc4-bytecode-empty = Open a script to see what Luau compiles it to

# Title bar and document tabs
misc4-document-viewport = 3D View
misc4-document-scripts = Script Editor
misc4-document-ui-editor = UI Editor
misc4-document-animation = Animation Editor
misc4-window-minimize = Minimize
misc4-window-maximize = Maximize
misc4-close = Close
misc4-offline = Offline
misc4-documents = Documents
misc4-document-add = New place, open a file or reopen an editor
misc4-document-close = Close { $name }

# Close Place
misc4-new-failed = New: { $error }
misc4-open-failed = Open: { $error }
misc4-close-title-restart = Save changes to { $title } before restarting?
misc4-close-title-open = Save changes to { $title } before opening another place?
misc4-close-title = Save changes to { $title }?
misc4-close-body-restart = RbxNative restarts to apply beta features. Unsaved changes are lost if you don’t save them.
misc4-close-body-open = Your changes will be lost if you open another place without saving them.
misc4-close-body = Your changes will be lost if you close the place without saving them.
misc4-close-discard = Don’t Save
misc4-cancel = Cancel
misc4-save = Save

# Live co-editing
misc4-coedit-needs-relay = Live co-editing needs the hosted relay (the default) or a Worker; this place names an ntfy server, so edits are not shared.
misc4-coedit-gap = Co-editing: the relay no longer holds some edits made before you joined. Reopen the place from its latest save to be sure you have them.
misc4-coedit-note = Co-editing: { $note }
