# Data stores › confirm dialog: shared phrases
datastores3-in-store = { $store } (scope { $scope })
datastores3-universe-unnamed = Universe { $id }
datastores3-of-named = { $name } (universe { $id })
datastores3-of-unnamed = universe { $id }
# Detail row labels
datastores3-label-experience = Experience
datastores3-label-scope = Scope
datastores3-label-key = Key
datastores3-label-store = Data store, arr
datastores3-label-ordered-store = Ordered data store, arr
datastores3-label-map = Sorted map, arr
datastores3-label-queue = Queue
datastores3-label-value = Value
datastores3-label-expires = Rots after
# Detail row values
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-attributes-one = { $n } attribute
datastores3-attributes-other = { $n } attributes
datastores3-version-from = Version from { $when }, arr
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, priority { $priority }, rots after { $seconds } s
datastores3-read-value-one = { $n } item, hidden fer { $seconds } s
datastores3-read-value-other = { $n } items, hidden fer { $seconds } s
# Buttons
datastores3-create = Forge
datastores3-save = Stow
datastores3-delete = Scuttle
datastores3-increment = Bump up
datastores3-rollback = Roll back, arr
datastores3-add = Add
datastores3-read = Read
datastores3-discard = Toss
# Titles
datastores3-create-title = Forge “{ $key }”?
datastores3-save-title = Stow “{ $key }”?
datastores3-delete-title = Scuttle “{ $key }”?
datastores3-increment-title = Bump “{ $key }” by { $amount }?
datastores3-rollback-title = Roll back “{ $key }”, matey?
datastores3-add-title = Add an item to “{ $queue }”, matey?
datastores3-read-title-one = Read { $n } item from “{ $queue }”, matey?
datastores3-read-title-other = Read { $n } items from “{ $queue }”, matey?
datastores3-discard-title-one = Toss { $n } queue item overboard?
datastores3-discard-title-other = Toss { $n } queue items overboard?
# Bodies
datastores3-create-entry-body = Adds “{ $key }” to { $store } o’ { $of }.
datastores3-save-entry-body = Overwrites “{ $key }” in { $store } o’ { $of }.
datastores3-delete-entry-body = Scuttles “{ $key }” from { $store } o’ { $of }. Roblox keeps its versions for 30 days.
datastores3-increment-body = Adds { $amount } to “{ $key }” in { $store } o’ { $of }.
datastores3-rollback-body = In { $store } o’ { $of }. Its value, UserIds and attributes from { $when } be written as a new version; nothin’ be lost.
datastores3-save-ordered-body = Sets “{ $key }” to { $value } in { $store } o’ { $of }.
datastores3-delete-ordered-body = Scuttles “{ $key }” from { $store } o’ { $of }.
datastores3-save-map-body = Writes “{ $key }” in the sorted map “{ $map }” o’ { $of }.
datastores3-delete-map-body = Scuttles “{ $key }” from the sorted map “{ $map }” o’ { $of }.
datastores3-add-body = Tacks an item onto the queue “{ $queue }” o’ { $of }.
datastores3-read-body = Readin’ hides the items from game servers for { $seconds } seconds in { $of }. Unless ye toss ’em, they come back when that ends.
datastores3-discard-body = Sends the items ye just read from the queue “{ $queue }” o’ { $of } to Davy Jones for good.
