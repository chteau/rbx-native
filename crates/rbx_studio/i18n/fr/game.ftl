# Places bar
game-bar-places = EMPLACEMENTS
game-find = Rechercher dans le jeu
game-sync = Synchroniser les partagés
game-save-all = Tout enregistrer
game-publish-all = Tout publier
game-bar-switch-tooltip = Passer à cet emplacement.
game-bar-unopened-tooltip = Pas encore ouvert : y passer lit le fichier de l’emplacement.

# Counted nouns
game-scripts-one = { $n } script
game-scripts-other = { $n } scripts
game-places-one = { $n } emplacement
game-places-other = { $n } emplacements
game-lines-one = { $n } ligne
game-lines-other = { $n } lignes
game-instances-one = { $n } instance
game-instances-other = { $n } instances

# Find in Game
game-find-window-title = Rechercher dans le jeu — { $name }
game-find-placeholder = Rechercher dans tous les scripts
game-replace-placeholder = Remplacer par
game-find-search-failed = Recherche impossible dans { $failures }
game-find-replaced = Remplacement effectué dans { $scripts } sur { $places }. Ctrl+Z dans un emplacement annule sa partie.
game-find-replaced-failed = { $done } Impossible d’ouvrir { $failures }
game-window-gone = La fenêtre du jeu n’existe plus.
game-find-hint = Recherche dans la propriété Source de chaque script de tous les emplacements du jeu. Sans distinction de casse.
game-find-no-matches = Aucun résultat.
game-find-matching-lines-one = { $n } ligne trouvée
game-find-matching-lines-other = { $n } lignes trouvées
game-find-summary = { $lines } dans { $scripts } sur { $places }
game-find-summary-cut = { $lines } dans { $scripts } sur { $places } (liste tronquée)
game-replace-all = Tout remplacer
game-read-from-file = · non ouvert, lu depuis le fichier

# Game files
game-manifest-read-failed = Impossible de lire { $path } : { $err }
game-manifest-invalid = { $path } n’est pas un fichier de jeu valide : { $err }
game-manifest-no-places = { $path } ne liste aucun emplacement
game-manifest-encode-failed = Impossible d’encoder { $path } : { $err }

# Open Game
game-open-prompt = Ouvrir un jeu
game-open-no-dialog = Ouvrir un jeu : aucune boîte de dialogue de fichiers : { $err }
game-open-error = Ouvrir un jeu : { $err }
game-open-not-place = { $path } n’est ni un fichier d’emplacement ni un manifeste .{ $extension }
game-open-pick-more = choisissez un manifeste .rbxgame, ou au moins deux fichiers d’emplacement

# Save All / Publish All
game-save-not-opened = Non ouvert, rien à enregistrer
game-save-no-changes = Aucune modification non enregistrée
game-save-failed = Non enregistré ; la raison figure dans la Sortie de cet emplacement
game-save-done = Enregistré dans { $file }
game-publish-to-place = Publier sur l’emplacement { $id }
game-publish-not-linked = Non lié à un emplacement Roblox
game-publish-read-failed = Impossible de lire { $path } : { $err }
game-cancel = Annuler
game-publish = Publier
game-publish-places-one = Publier { $n } emplacement
game-publish-places-other = Publier { $n } emplacements
game-close = Fermer
game-publish-confirm = Chaque emplacement de { $name } lié à Roblox est envoyé comme nouvelle version publiée, comme le fait Publier sur Roblox pour un seul emplacement.
game-uploading = Envoi…

# Sync Shared
game-shared-instance-gone = l’instance n’existe plus
game-sync-window-title = Synchroniser les partagés — { $name }
game-sync-read-failed = Impossible de lire { $failures }
game-sync-updated-one = { $label } : { $n } mise à jour
game-sync-updated-other = { $label } : { $n } mises à jour
game-sync-open-failed = { $label } : ouverture impossible ({ $err })
game-sync-nothing = Rien à appliquer.
game-sync-applied = Appliqué. { $report }. Ctrl+Z dans un emplacement annule sa partie.
game-mark-nothing = Marquer comme partagé : sélectionnez un Model, Folder ou ModuleScript qui n’est pas encore partagé.
game-mark-done = { $instances } désormais en partage (attribut { $attribute }). Synchroniser les partagés copie vers chaque emplacement contenant le même identifiant.
game-sync-no-assets = { $place } ne contient aucune ressource partagée. Sélectionnez un Model, Folder ou ModuleScript et utilisez Modèle › Marquer comme partagé ; copiez-le dans les autres emplacements, et Synchroniser les partagés gardera chaque copie identique à celle-ci.
game-sync-from = Depuis { $place } : { $assets }. Chaque emplacement ci-dessous contenant la même ressource reçoit cette version.
game-refresh = Actualiser
game-apply = Appliquer
game-apply-places-one = Appliquer à { $n } emplacement
game-apply-places-other = Appliquer à { $n } emplacements
game-sync-holds-none = Ne contient aucune de ces ressources
game-sync-differ-one = { $changed } ressource sur { $n } diffère
game-sync-differ-other = { $changed } ressources sur { $n } diffèrent
game-sync-up-to-date = À jour
game-sync-identical = identique
game-sync-view-diff = Voir le diff

# Game window
game-no-such-place = emplacement introuvable
game-activate-failed = Impossible d’ouvrir { $err }
game-leave-open-failed = Ouvrir : { $err }
game-leave-new-failed = Nouveau : { $err }
game-single-place = Il s’agit d’un seul emplacement. Rechercher dans le jeu, Synchroniser les partagés, Tout enregistrer et Tout publier fonctionnent dans une fenêtre de jeu : Fichier › Ouvrir un jeu…
