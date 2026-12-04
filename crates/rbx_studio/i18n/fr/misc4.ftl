# Script templates › names and files
misc4-name-empty = Le nom ne peut pas être vide.
misc4-name-forbidden = Les noms ne peuvent pas contenir / \ : * ? " < > |
misc4-name-dot = Les noms ne peuvent ni commencer ni finir par un point.
misc4-name-too-long = Les noms ne peuvent pas dépasser { $max } caractères.
misc4-name-reserved = « Default » est réservé au modèle de départ.
misc4-name-taken = Un modèle { $class } nommé { $name } existe déjà. Les noms doivent être uniques au sein d’une classe.
misc4-template-too-large = Les modèles ne peuvent pas dépasser 256 Kio.
misc4-template-no-folder = Aucun dossier de configuration pour conserver les modèles.

# Sequence graph window
misc4-sequence-time = Temps
misc4-sequence-value = Valeur
misc4-sequence-envelope = Enveloppe
misc4-sequence-color = Couleur
misc4-sequence-delete-stop = Supprimer le point
misc4-reset = Réinitialiser

# Editor window
misc4-assets-offline = { $count } ressource(s) absente(s) du cache, impossible(s) à récupérer hors ligne. { $reason }.
misc4-search = Rechercher
misc4-search-wally = Rechercher sur Wally
misc4-layout-name-placeholder = Nom de la disposition
misc4-rig-user-placeholder = UserId, ex. 156
misc4-icon-pack-load-failed = impossible de charger le pack d’icônes { $name }
misc4-icon-pack-save-failed = impossible de mémoriser le pack d’icônes : { $error }
misc4-settings-save-failed = impossible d’enregistrer les paramètres : { $error }

# Properties › Attributes and Tags
misc4-attributes = Attributs
misc4-attribute-rename = Renommer l’attribut
misc4-attribute-remove = Retirer l’attribut
misc4-attribute-new = Nouvel attribut
misc4-attribute-add = Ajouter un attribut
misc4-tags = Balises
misc4-tag-remove = Retirer la balise
misc4-tag-new = Nouvelle balise
misc4-tag-add = Ajouter une balise

# Bytecode dock
misc4-bytecode-options = Options du panneau Bytecode
misc4-bytecode-lines-one = { $n } ligne
misc4-bytecode-lines-other = { $n } lignes
misc4-bytecode-error = Erreur
misc4-bytecode-compiling = Compilation…
misc4-bytecode-view-remarks = Remarques
misc4-bytecode-view-assembly = Assembleur
misc4-bytecode-view-ir-assembly = IR + assembleur
misc4-bytecode-copy-hint = Copier tout le listing
misc4-copy = Copier
misc4-bytecode-optimize = Optimisation
misc4-bytecode-optimize-none = Aucune optimisation.
misc4-bytecode-optimize-default = Par défaut : repliement des constantes et appels rapides, encore facile à déboguer.
misc4-bytecode-optimize-full = Ajoute l’inlining et le déroulage de boucles, comme dans les jeux en ligne.
misc4-bytecode-debug = Débogage
misc4-bytecode-debug-none = Aucune information de débogage.
misc4-bytecode-debug-lines = Numéros de ligne et noms de fonctions, assez pour une trace d’appels.
misc4-bytecode-debug-full = Aussi les noms des variables locales et des upvalues, nécessaires à un débogueur.
misc4-bytecode-roblox-hint = Compiler comme Roblox : Vector3.new est replié en constante et le générateur de code natif connaît les types de données Roblox.
misc4-bytecode-cold = Toutes les fonctions
misc4-bytecode-cold-hint = Du code natif pour chaque fonction, même celles que le générateur de code ignorerait faute d’intérêt.
misc4-bytecode-target = Cible
misc4-bytecode-target-host = Cette machine
misc4-bytecode-target-a64-plain = ARM64 (sans extensions)
misc4-bytecode-empty = Ouvrez un script pour voir ce que Luau en compile

# Title bar and document tabs
misc4-document-viewport = Vue 3D
misc4-document-scripts = Éditeur de script
misc4-document-ui-editor = Éditeur d’IU
misc4-document-animation = Éditeur d’animation
misc4-window-minimize = Réduire
misc4-window-maximize = Agrandir
misc4-close = Fermer
misc4-offline = Hors ligne
misc4-documents = Documents
misc4-document-add = Créer un emplacement, ouvrir un fichier ou rouvrir un éditeur
misc4-document-close = Fermer { $name }

# Close Place
misc4-new-failed = Nouveau : { $error }
misc4-open-failed = Ouvrir : { $error }
misc4-close-title-restart = Enregistrer les modifications de { $title } avant de redémarrer ?
misc4-close-title-open = Enregistrer les modifications de { $title } avant d’ouvrir un autre emplacement ?
misc4-close-title = Enregistrer les modifications de { $title } ?
misc4-close-body-restart = RbxNative redémarre pour appliquer les fonctionnalités bêta. Les modifications non enregistrées seront perdues.
misc4-close-body-open = Vos modifications seront perdues si vous ouvrez un autre emplacement sans les enregistrer.
misc4-close-body = Vos modifications seront perdues si vous fermez l’emplacement sans les enregistrer.
misc4-close-discard = Ne pas enregistrer
misc4-cancel = Annuler
misc4-save = Enregistrer

# Live co-editing
misc4-coedit-needs-relay = La coédition en direct nécessite le relais hébergé (par défaut) ou un Worker ; cet emplacement désigne un serveur ntfy, les modifications ne sont donc pas partagées.
misc4-coedit-gap = Coédition : le relais ne conserve plus certaines modifications faites avant votre arrivée. Rouvrez l’emplacement depuis sa dernière sauvegarde pour être sûr de les avoir.
misc4-coedit-note = Coédition : { $note }
