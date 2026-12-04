# Script Templates window
templateswindow-title = Modèles de script
templateswindow-filter = Filtrer
templateswindow-output-error = Modèles de script : { $error }

# List
templateswindow-default-starter = Script de départ
templateswindow-skipped = Ignorés
templateswindow-new = Nouveau
templateswindow-open-folder = Ouvrir le dossier des modèles
templateswindow-import-files = Importer des fichiers .luau
templateswindow-import-files-dialog = Importer des fichiers .luau…
templateswindow-tag-yours = Perso
templateswindow-tag-built-in = Intégré

# Actions and notices
templateswindow-delete-failed = Impossible de supprimer : { $error }
templateswindow-copy-suffix = copie
templateswindow-duplicate-failed = Impossible de dupliquer : { $error }
templateswindow-name-taken = Un modèle { $class } nommé { $name } existe déjà.
templateswindow-import-prompt = Importer
templateswindow-no-file-picker = Impossible d’ouvrir un sélecteur de fichiers sur ce système.
templateswindow-import-stopped = Importation interrompue : { $error }
templateswindow-import-added-one = { $n } modèle importé
templateswindow-import-added-other = { $n } modèles importés
templateswindow-import-ignored-one = { $n } fichier non .luau ignoré
templateswindow-import-ignored-other = { $n } fichiers non .luau ignorés
templateswindow-import-refused = { $file } ignoré ({ $why })
templateswindow-refused-not-utf8 = texte non UTF-8
templateswindow-refused-too-large = plus de 256 Kio
templateswindow-refused-unreadable = lecture impossible

# Dialogs
templateswindow-no-templates = Aucun modèle
templateswindow-delete-heading = Supprimer « { $name } » ?
templateswindow-delete-template-body = Il disparaît aussitôt du menu Édition et du menu Script du ruban. Les scripts déjà créés à partir de lui, dans n’importe quel emplacement, ne changent pas.
templateswindow-delete-skipped-body = RbxNative n’utilise pas ce fichier comme modèle : aucun menu ne change.
templateswindow-delete-permanent = Cette action est irréversible.
templateswindow-cancel = Annuler
templateswindow-delete = Supprimer
templateswindow-new-template = Nouveau modèle
templateswindow-name = Nom
templateswindow-class = Classe
templateswindow-start-from = Partir de
templateswindow-start-empty = Vide
templateswindow-start-empty-sub = Un fichier vierge
templateswindow-start-starter = Le script de départ { $class } intégré
templateswindow-start-copy = Une copie d’un autre modèle
templateswindow-start-copy-sub = Choisissez-en un dans la liste
templateswindow-new-hint = S’ouvre dans l’éditeur, prêt à la saisie.
templateswindow-create = Créer

# Empty state
templateswindow-empty-title = Aucun modèle personnel pour l’instant
templateswindow-empty-body = Chaque nouveau script part d’un script de départ intégré. Ajoutez les vôtres pour obtenir en un clic un module d’IA ennemie, une porte animée ou un tremblement de caméra, depuis le menu Édition et la tuile Script du ruban.

# Editor pane
templateswindow-rename = Renommer
templateswindow-duplicate-as-new = Dupliquer en nouveau
templateswindow-reset = Rétablir l’original
templateswindow-duplicate = Dupliquer
templateswindow-built-in-path = Intégré · enregistré sous { $class }/Default.luau
templateswindow-move-failed = Impossible de déplacer vers { $class }.
templateswindow-too-large-lead = Limite de 256 Kio dépassée.
templateswindow-too-large-body = Votre dernière version enregistrée reste utilisée. Raccourcissez celle-ci pour l’enregistrer, ou placez plutôt les données dans un ModuleScript.
templateswindow-yours-lead = Votre version du script de départ.
templateswindow-yours-body = Chaque nouveau { $class } commence ainsi. « Rétablir l’original » supprime { $file } et restaure la version intégrée.
templateswindow-starter-lead = Script de départ intégré.
templateswindow-starter-body = Chaque nouveau { $class } commence ainsi. Modifiez-le et RbxNative enregistre votre version dans { $file }, qui remplace la version intégrée.

# Skipped file pane
templateswindow-not-used = Non utilisé comme modèle.
templateswindow-reason-too-large = Il pèse { $size } ; un modèle est limité à 256 Kio, pour qu’un fichier généré égaré n’arrive jamais dans la propriété Source d’un script.
templateswindow-reason-not-utf8 = Ce n’est pas du texte UTF-8, il ne peut donc pas être lu comme du code Luau. Réenregistrez-le en UTF-8 pour l’utiliser.
templateswindow-reason-unreadable = RbxNative n’a pas pu le lire. Vérifiez que le fichier vous appartient et qu’il est lisible.
templateswindow-where = Chemin
templateswindow-show-in-folder = Afficher dans le dossier
templateswindow-open-elsewhere = Ouvrir dans un autre éditeur
templateswindow-delete-file = Supprimer le fichier

# Status line and menu preview
templateswindow-size-bytes = { $n } o
templateswindow-size-kib = { $n } Kio
templateswindow-size-of-limit = { $size } sur { $max } Kio
templateswindow-status-built-in = Intégré, rien sur le disque
templateswindow-status-saved = Enregistré
templateswindow-status-saving = Enregistrement…
templateswindow-status-not-saved = Non enregistré
templateswindow-status-failed = Non enregistré : { $error }
templateswindow-shows-up-as = APPARAÎT AINSI
templateswindow-menu-model = Modèle › Insérer { $name } ({ $class })
templateswindow-menu-script = Script ▾ › { $name } ({ $class })
