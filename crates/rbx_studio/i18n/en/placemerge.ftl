# Conflict row labels
placemerge-target-attribute = Attribute { $name }
placemerge-target-source-hunk = Source hunk { $number }
placemerge-target-removed-ours = Removed by us
placemerge-target-removed-theirs = Removed by them

# File › Merge Place…
placemerge-prompt-base = Merge Place: common base
placemerge-prompt-theirs = Merge Place: their version
placemerge-failed = Merge Place: { $error }
placemerge-merged-clean = Merged { $label } with no conflicts.
placemerge-conflicts-one = { $n } conflict merging { $label }
placemerge-conflicts-other = { $n } conflicts merging { $label }
placemerge-delete-failed = Could not delete { $path }: { $error }
placemerge-applied = Merge applied.

# Merge sidecar errors
placemerge-sidecar-unreadable = cannot read { $path }: { $error }
placemerge-sidecar-not-json = { $path } is not valid JSON: { $error }
placemerge-sidecar-version = { $path }: unsupported merge sidecar version { $version }
placemerge-sidecar-version-missing = (missing)
placemerge-sidecar-field-missing = { $path }: missing "{ $field }"
placemerge-sidecar-not-base64 = { $path }: "{ $field }" is not base64: { $error }
