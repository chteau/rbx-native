# Data stores › confirm dialog: shared phrases
datastores3-in-store = { $store } (scope { $scope })
datastores3-universe-unnamed = Universe { $id }
datastores3-of-named = { $name } (universe { $id })
datastores3-of-unnamed = universe { $id }
# Detail row labels
datastores3-label-experience = Experience
datastores3-label-scope = Scope
datastores3-label-key = Key
datastores3-label-store = Data store
datastores3-label-ordered-store = Ordered data store
datastores3-label-map = Sorted map
datastores3-label-queue = Queue
datastores3-label-value = Value
datastores3-label-expires = Expires after
# Detail row values
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-attributes-one = { $n } attribute
datastores3-attributes-other = { $n } attributes
datastores3-version-from = Version from { $when }
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, priority { $priority }, expires after { $seconds } s
datastores3-read-value-one = { $n } item, hidden for { $seconds } s
datastores3-read-value-other = { $n } items, hidden for { $seconds } s
# Buttons
datastores3-create = Create
datastores3-save = Save
datastores3-delete = Delete
datastores3-increment = Increment
datastores3-rollback = Roll back
datastores3-add = Add
datastores3-read = Read
datastores3-discard = Discard
# Titles
datastores3-create-title = Create “{ $key }”?
datastores3-save-title = Save “{ $key }”?
datastores3-delete-title = Delete “{ $key }”?
datastores3-increment-title = Increment “{ $key }” by { $amount }?
datastores3-rollback-title = Roll back “{ $key }”?
datastores3-add-title = Add an item to “{ $queue }”?
datastores3-read-title-one = Read { $n } item from “{ $queue }”?
datastores3-read-title-other = Read { $n } items from “{ $queue }”?
datastores3-discard-title-one = Discard { $n } queue item?
datastores3-discard-title-other = Discard { $n } queue items?
# Bodies
datastores3-create-entry-body = Adds “{ $key }” to { $store } of { $of }.
datastores3-save-entry-body = Overwrites “{ $key }” in { $store } of { $of }.
datastores3-delete-entry-body = Removes “{ $key }” from { $store } of { $of }. Roblox keeps its versions for 30 days.
datastores3-increment-body = Adds { $amount } to “{ $key }” in { $store } of { $of }.
datastores3-rollback-body = In { $store } of { $of }. Its value, UserIds and attributes from { $when } are written as a new version; nothing is lost.
datastores3-save-ordered-body = Sets “{ $key }” to { $value } in { $store } of { $of }.
datastores3-delete-ordered-body = Removes “{ $key }” from { $store } of { $of }.
datastores3-save-map-body = Writes “{ $key }” in the sorted map “{ $map }” of { $of }.
datastores3-delete-map-body = Removes “{ $key }” from the sorted map “{ $map }” of { $of }.
datastores3-add-body = Appends an item to the queue “{ $queue }” of { $of }.
datastores3-read-body = Reading hides the items from game servers for { $seconds } seconds in { $of }. Unless you discard them, they come back when that ends.
datastores3-discard-body = Permanently removes the items you just read from the queue “{ $queue }” of { $of }.
