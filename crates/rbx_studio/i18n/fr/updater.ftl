# Why this copy doesn't update itself
updater-blocked-dev-build = Une version de développement ne se met pas à jour toute seule.
updater-blocked-flatpak = Installé depuis Flathub, qui se charge des mises à jour.
updater-blocked-read-only = { $dir } n’est pas accessible en écriture : la mise à jour revient à l’outil qui y a installé RbxNative.
updater-blocked-read-only-unknown = Le dossier d’installation n’est pas accessible en écriture : la mise à jour revient à l’outil qui y a installé RbxNative.
updater-blocked-platform = Aucune version publiée n’existe pour cette plateforme.
# Check and download errors
updater-error-no-config = aucun dossier de configuration
updater-error-not-release = il ne s’agit pas d’une version publiée
updater-error-no-platform = aucune version publiée pour cette plateforme
updater-error-checksum = { $name } ne correspond pas à sa somme de contrôle signée
updater-error-too-big = taille supérieure à { $size } Mio
# Install errors
updater-error-replace = impossible de remplacer l’installation : { $error }
updater-error-no-bundle = le paquet ne contient aucun bundle .app
updater-error-no-exe = le paquet ne contient pas { $name }
updater-error-appimage-whole = une AppImage se remplace en entier, sans être décompressée
updater-error-unpack = impossible de décompresser la mise à jour : { $error }
updater-error-archive-type = ni un .zip ni un .tar.gz
# Release errors
updater-error-release-unreadable = version publiée illisible : { $error }
updater-error-no-asset = la version { $tag } ne contient pas { $name }
updater-error-tag = l’étiquette de version { $tag } n’est pas un numéro de version : { $error }
# Signature errors
updater-error-public-key = clé publique non valide : { $error }
updater-error-signature-unreadable = signature illisible : { $error }
updater-error-unsigned = SHA256SUMS n’est pas signé avec la clé de publication de RbxNative
updater-error-no-sum = SHA256SUMS n’indique aucune somme de contrôle pour { $name }
# Toast after an update
updater-toast-title = Mise à jour vers la v{ $version }
updater-toast-notes = Nouveautés
updater-toast-dismiss = Ignorer
