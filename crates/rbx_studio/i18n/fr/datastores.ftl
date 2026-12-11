# Window
datastores-title = Magasins de données

# Field placeholders
datastores-store-search = Rechercher un magasin de données
datastores-key-prefix = Préfixe de clé
datastores-new-key = Nom de la nouvelle clé
datastores-users = UserIds, séparés par des virgules
datastores-ordered-name = Nom du magasin ordonné
datastores-min = Min
datastores-max = Max
datastores-key = Clé
datastores-whole-number = Nombre entier
datastores-map-name = Nom de la table triée
datastores-keys-after = Clés après…
datastores-seconds = Secondes
datastores-sort-key = Clé de tri (facultative)
datastores-queue-name = Nom de la file

# Standard data store writes
datastores-copied = Copié : { $what }.
datastores-earlier-time = date antérieure
datastores-not-a-write = Ce n’est pas une écriture dans un magasin de données.
datastores-nothing-edited = Aucune modification en cours.
datastores-pick-store = Choisissez d’abord un magasin de données.
datastores-pick-scope = Choisissez une portée où créer l’entrée.
datastores-saved-in = « { $key } » enregistré dans { $store }.
datastores-incremented-to = « { $key } » incrémenté jusqu’à { $value }.
datastores-rolled-back = « { $key } » restauré à une version précédente ({ $time }).
datastores-deleted-from = « { $key } » supprimé de { $store }.
datastores-changed = L’élément a changé depuis sa lecture.
datastores-increment-invalid = Saisissez un nombre entier différent de 0 comme incrément.

# Ordered and memory stores
datastores-expires-after = Expiration
datastores-items = Éléments
datastores-invisible-for = Durée d’invisibilité
datastores-value = Valeur
datastores-amount = Quantité
datastores-must-be-whole = { $label } : saisissez un nombre entier.
datastores-must-be-in-range = { $label } : saisissez un nombre entier de 1 à { $max }.
datastores-sort-key-long = La clé de tri est limitée à { $max } caractères.
datastores-value-too-big = La valeur est limitée à { $max } Ko.
datastores-enter-map = Saisissez le nom d’une table triée.
datastores-enter-queue = Saisissez le nom d’une file.
datastores-key-length = La clé doit contenir de 1 à { $max } caractères.
datastores-store-name-length = Le nom du magasin doit contenir de 1 à { $max } caractères.
datastores-priority-number = La priorité doit être un nombre.
datastores-value-whole = La valeur doit être un nombre entier.
datastores-amount-nonzero = La quantité doit être un nombre entier non nul.
datastores-created = « { $key } » créé.
datastores-saved = « { $key } » enregistré.
datastores-incremented-by = « { $key } » incrémenté de { $amount }.
datastores-deleted = « { $key } » supprimé.
datastores-queue-added = Élément ajouté à « { $queue } ».
datastores-read-one = { $n } élément lu.
datastores-read-other = { $n } éléments lus.
datastores-discarded-one = { $n } élément retiré.
datastores-discarded-other = { $n } éléments retirés.

# Open Cloud problems
datastores-not-found = Introuvable.
datastores-key-refused = Roblox a refusé la clé API Open Cloud (RBX_API_KEY, ou celle qu’une ancienne version a enregistrée).
datastores-missing-scope = La clé API n’a pas l’autorisation { $scope } ou n’a pas accès à cette expérience. Ajoutez-la sur le Creator Hub.
datastores-no-key = Aucune clé API Open Cloud : Roblox n’a pas encore de route connectée pour les magasins de données. Définissez RBX_API_KEY avec une clé avant de lancer RbxNative.
datastores-rate-limited = Roblox limite le débit des requêtes pour cette expérience ; patientez un instant puis réessayez.
datastores-changed-detail = L’élément a changé depuis sa lecture. { $message }

# Value tree and editors
datastores-tree-keys-one = { $n } clé
datastores-tree-keys-other = { $n } clés
datastores-tree-items-one = { $n } élément
datastores-tree-items-other = { $n } éléments
datastores-tree-value = valeur
datastores-size-bytes = { $size } o
datastores-size-kb = { $size } Ko
datastores-size-mb = { $size } Mo
datastores-json-error = Ligne { $line }, colonne { $column } : { $message }
datastores-not-user-id = « { $part } » n’est pas un UserId (un nombre entier).
datastores-attributes-object = Les attributs doivent être un objet JSON, par exemple { $example }.
