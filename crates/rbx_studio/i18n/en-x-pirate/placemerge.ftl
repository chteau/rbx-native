# Conflict row labels
placemerge-target-attribute = Attribute { $name }
placemerge-target-source-hunk = Source hunk { $number }, arr
placemerge-target-removed-ours = Scuttled by us
placemerge-target-removed-theirs = Scuttled by them

# File › Merge Place…
placemerge-prompt-base = Merge Place: common base, arr
placemerge-prompt-theirs = Merge Place: their version, arr
placemerge-failed = Merge Place: { $error }
placemerge-merged-clean = Merged { $label } with nary a conflict.
placemerge-conflicts-one = { $n } squabble mergin’ { $label }
placemerge-conflicts-other = { $n } squabbles mergin’ { $label }
placemerge-delete-failed = Couldn’t scuttle { $path }: { $error }
placemerge-applied = Merge applied, arr.

# Merge sidecar errors
placemerge-sidecar-unreadable = can’t read { $path }: { $error }
placemerge-sidecar-not-json = { $path } be not valid JSON: { $error }
placemerge-sidecar-version = { $path }: unsupported merge sidecar version { $version }, arr
placemerge-sidecar-version-missing = (lost at sea)
placemerge-sidecar-field-missing = { $path }: missin’ "{ $field }"
placemerge-sidecar-not-base64 = { $path }: "{ $field }" be not base64: { $error }
