# Conflict row labels
placemerge-target-attribute = Attribut { $name }
placemerge-target-source-hunk = Bloc de source { $number }
placemerge-target-removed-ours = Supprimé de notre côté
placemerge-target-removed-theirs = Supprimé de leur côté

# File › Merge Place…
placemerge-prompt-base = Fusion d’emplacements : base commune
placemerge-prompt-theirs = Fusion d’emplacements : leur version
placemerge-failed = Fusion d’emplacements : { $error }
placemerge-merged-clean = { $label } fusionné sans conflit.
placemerge-conflicts-one = { $n } conflit lors de la fusion de { $label }
placemerge-conflicts-other = { $n } conflits lors de la fusion de { $label }
placemerge-delete-failed = Impossible de supprimer { $path } : { $error }
placemerge-applied = Fusion appliquée.

# Merge sidecar errors
placemerge-sidecar-unreadable = lecture de { $path } impossible : { $error }
placemerge-sidecar-not-json = { $path } n’est pas un JSON valide : { $error }
placemerge-sidecar-version = { $path } : version { $version } du fichier de fusion non prise en charge
placemerge-sidecar-version-missing = (absente)
placemerge-sidecar-field-missing = { $path } : « { $field } » manquant
placemerge-sidecar-not-base64 = { $path } : « { $field } » n’est pas en base64 : { $error }
