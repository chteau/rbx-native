# Recording file errors
playtests-file-truncated = fichier tronqué
playtests-file-bad-utf8 = texte UTF-8 non valide
playtests-file-bad-magic = ce n’est pas un enregistrement (signature non valide)
playtests-file-newer-version = la version { $version } de l’enregistrement est trop récente pour être prise en charge
playtests-file-unknown-tag = type d’événement inconnu : { $tag }

# Bug report
playtests-report-more-one = …et { $n } autre
playtests-report-more-other = …et { $n } autres
playtests-report-player = joueur { $user }
playtests-report-title = Test de jeu : { $name }
playtests-players-one = { $n } joueur
playtests-players-other = { $n } joueurs
playtests-deaths-one = { $n } mort
playtests-deaths-other = { $n } morts
playtests-report-errors = Erreurs et avertissements
playtests-report-error = Erreur : { $message }
playtests-report-warning = Avertissement : { $message }
playtests-deaths = Morts
playtests-report-markers = Repères

# Repro files
playtests-size-bytes = { $size } o
playtests-size-kilobytes = { $size } Ko
playtests-size-megabytes = { $size } Mo
playtests-repro-no-entry = il ne contient pas de { $name }
playtests-repro-entry-too-big = son fichier { $name } est trop volumineux pour être lu
playtests-repro-entry-damaged = son fichier { $name } est endommagé ({ $error })
playtests-repro-not-zip = ce n’est pas un fichier repro (pas une archive zip)
playtests-repro-no-manifest = ce n’est pas un fichier repro (repro.json absent)
playtests-repro-manifest-unreadable = son fichier repro.json est illisible ({ $error })
playtests-repro-other-format = ce n’est pas un fichier repro (repro.json indique un autre format)
playtests-repro-newer = il a été créé avec une version plus récente de RbxNative ({ $editor }, format repro { $format }) ; celle-ci, { $running }, lit jusqu’au format { $supported }. Mettez RbxNative à jour pour l’ouvrir
playtests-repro-unknown-version = version inconnue
playtests-repro-manifest-incomplete = son fichier repro.json est incomplet ({ $error })
playtests-repro-unknown-kind = il contient un enregistrement { $kind }, que ce RbxNative ({ $running }) ne peut pas relire
playtests-repro-recording-unreadable = son enregistrement est illisible : { $error }
playtests-repro-place-damaged = son emplacement est endommagé (il ne correspond pas à l’empreinte avec laquelle il a été enregistré)
playtests-repro-made-newer = Créé avec RbxNative { $made }, plus récent que celui-ci ({ $running }) : tout ce qu’il a enregistré et que cette version ne connaît pas est absent de la relecture.
playtests-repro-made-other = Créé avec RbxNative { $made } ; ceci est la version { $running }.
playtests-repro-local-differs = Ce repro n’inclut pas son emplacement : il est donc rejoué sur votre copie de l’emplacement { $id } ({ $path }), qui n’est pas le même fichier que celui enregistré. Elle a été enregistrée depuis, ou dans un autre format ; des décalages sont donc possibles.
playtests-repro-missing-place = Ce repro n’inclut pas son emplacement, et l’emplacement { $id } n’est pas sur cet ordinateur : il est donc rejoué sur une Baseplate vide. Ouvrez d’abord { $name } depuis l’Accueil pour le rejouer sur le véritable emplacement.
playtests-repro-missing-own-place = Ce repro n’inclut pas son emplacement, et celui-ci n’est pas sur cet ordinateur : il est donc rejoué sur une Baseplate vide. Ouvrez d’abord { $name } depuis l’Accueil pour le rejouer sur le véritable emplacement.

# Session
playtests-no-config-folder = aucun dossier de configuration où le conserver
playtests-recorded = Enregistrement de { $duration } avec { $players } et { $deaths } ; rejouez-le dans le panneau Tests de jeu.
playtests-save-failed = Impossible d’enregistrer le test de jeu : { $error }
playtests-rename-failed = Impossible de renommer l’enregistrement : { $error }
playtests-delete-failed = Impossible de supprimer l’enregistrement : { $error }

# Dock
playtests-empty = Aucun enregistrement pour cet emplacement. Chaque session Jouer enregistre ici la position, la caméra, les morts, les messages et les erreurs de chaque joueur, à rejouer dans la vue 3D. Les scripts du jeu peuvent aussi marquer des moments, avec une garde pour qu’un jeu publié les ignore : { $code }
playtests-off = Désactivé
playtests-heat-presence = Présence
playtests-heat-stuck = Blocages
playtests-options = Options du panneau Tests de jeu
playtests-pause = Pause
playtests-play = Jouer
playtests-speed = Vitesse
playtests-heat = Chaleur
playtests-record = Capture
playtests-delete = Supprimer
playtests-unreadable = Impossible de lire { $file } : { $error }
playtests-rename = Renommer
playtests-export = Exporter un repro…
playtests-export-hint = Enregistrer { $name } dans un seul fichier .rbxrepro à joindre à un rapport de bug.
playtests-copy-report = Copier le rapport de bug
playtests-copy-report-hint = Copier un résumé Markdown : durée, joueurs, morts, erreurs, repères.
playtests-more = Plus
