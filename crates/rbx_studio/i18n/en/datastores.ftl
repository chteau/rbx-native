# Window
datastores-title = Data Stores

# Field placeholders
datastores-store-search = Search data stores
datastores-key-prefix = Key prefix
datastores-new-key = New key name
datastores-users = UserIds, comma separated
datastores-ordered-name = Ordered data store name
datastores-min = Min
datastores-max = Max
datastores-key = Key
datastores-whole-number = Whole number
datastores-map-name = Sorted map name
datastores-keys-after = Keys after…
datastores-seconds = Seconds
datastores-sort-key = Sort key (optional)
datastores-queue-name = Queue name

# Standard data store writes
datastores-copied = Copied { $what }.
datastores-earlier-time = an earlier time
datastores-not-a-write = That is not a data store write.
datastores-nothing-edited = Nothing is being edited.
datastores-pick-store = Pick a data store first.
datastores-pick-scope = Pick a scope to create the entry in.
datastores-saved-in = Saved “{ $key }” in { $store }.
datastores-incremented-to = Incremented “{ $key }” to { $value }.
datastores-rolled-back = Rolled “{ $key }” back to the version from { $time }.
datastores-deleted-from = Deleted “{ $key }” from { $store }.
datastores-changed = It changed since it was read.
datastores-increment-invalid = Enter a whole number other than 0 to increment by.

# Ordered and memory stores
datastores-expires-after = Expires after
datastores-items = Items
datastores-invisible-for = Invisible for
datastores-value = Value
datastores-amount = Amount
datastores-must-be-whole = { $label } must be a whole number.
datastores-must-be-in-range = { $label } must be a whole number from 1 to { $max }.
datastores-sort-key-long = The sort key can be at most { $max } characters.
datastores-value-too-big = The value can be at most { $max } KB.
datastores-enter-map = Enter the name of a sorted map.
datastores-enter-queue = Enter the name of a queue.
datastores-key-length = The key must be 1 to { $max } characters.
datastores-store-name-length = The store name must be 1 to { $max } characters.
datastores-priority-number = Priority must be a number.
datastores-value-whole = Value must be a whole number.
datastores-amount-nonzero = Amount must be a non-zero whole number.
datastores-created = Created “{ $key }”.
datastores-saved = Saved “{ $key }”.
datastores-incremented-by = Incremented “{ $key }” by { $amount }.
datastores-deleted = Deleted “{ $key }”.
datastores-queue-added = Added an item to “{ $queue }”.
datastores-read-one = Read { $n } item.
datastores-read-other = Read { $n } items.
datastores-discarded-one = Discarded { $n } item.
datastores-discarded-other = Discarded { $n } items.

# Open Cloud problems
datastores-not-found = Not found.
datastores-key-refused = Roblox refused the Open Cloud API key (RBX_API_KEY, or the one an older version stored).
datastores-missing-scope = The API key lacks the { $scope } permission, or access to this experience. Add it on the Creator Hub.
datastores-no-key = No Open Cloud API key: Roblox has no signed-in route for data stores yet. Set RBX_API_KEY to a key before starting RbxNative.
datastores-rate-limited = Roblox is rate limiting this experience; wait a moment and try again.
datastores-changed-detail = It changed since it was read. { $message }

# Value tree and editors
datastores-tree-keys-one = { $n } key
datastores-tree-keys-other = { $n } keys
datastores-tree-items-one = { $n } item
datastores-tree-items-other = { $n } items
datastores-tree-value = value
datastores-size-bytes = { $size } B
datastores-size-kb = { $size } KB
datastores-size-mb = { $size } MB
datastores-json-error = Line { $line }, column { $column }: { $message }
datastores-not-user-id = “{ $part }” isn’t a UserId (a whole number).
datastores-attributes-object = Attributes must be a JSON object, like { $example }.
