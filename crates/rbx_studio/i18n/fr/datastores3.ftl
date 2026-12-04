# Data stores › confirm dialog: shared phrases
datastores3-in-store = { $store } (portée { $scope })
datastores3-universe-unnamed = Univers { $id }
datastores3-of-named = { $name } (univers { $id })
datastores3-of-unnamed = l’univers { $id }
# Detail row labels
datastores3-label-experience = Expérience
datastores3-label-scope = Portée
datastores3-label-key = Clé
datastores3-label-store = Magasin de données
datastores3-label-ordered-store = Magasin ordonné
datastores3-label-map = Table triée
datastores3-label-queue = File d’attente
datastores3-label-value = Valeur
datastores3-label-expires = Expire après
# Detail row values
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-attributes-one = { $n } attribut
datastores3-attributes-other = { $n } attributs
datastores3-version-from = Version du { $when }
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, priorité { $priority }, expire après { $seconds } s
datastores3-read-value-one = { $n } élément, masqué pendant { $seconds } s
datastores3-read-value-other = { $n } éléments, masqués pendant { $seconds } s
# Buttons
datastores3-create = Créer
datastores3-save = Enregistrer
datastores3-delete = Supprimer
datastores3-increment = Incrémenter
datastores3-rollback = Restaurer
datastores3-add = Ajouter
datastores3-read = Lire
datastores3-discard = Éliminer
# Titles
datastores3-create-title = Créer « { $key } » ?
datastores3-save-title = Enregistrer « { $key } » ?
datastores3-delete-title = Supprimer « { $key } » ?
datastores3-increment-title = Incrémenter « { $key } » de { $amount } ?
datastores3-rollback-title = Restaurer « { $key } » ?
datastores3-add-title = Ajouter un élément à « { $queue } » ?
datastores3-read-title-one = Lire { $n } élément de « { $queue } » ?
datastores3-read-title-other = Lire { $n } éléments de « { $queue } » ?
datastores3-discard-title-one = Éliminer { $n } élément de la file ?
datastores3-discard-title-other = Éliminer { $n } éléments de la file ?
# Bodies
datastores3-create-entry-body = Ajoute « { $key } » à { $store } de { $of }.
datastores3-save-entry-body = Écrase « { $key } » dans { $store } de { $of }.
datastores3-delete-entry-body = Retire « { $key } » de { $store } de { $of }. Roblox conserve ses versions pendant 30 jours.
datastores3-increment-body = Ajoute { $amount } à « { $key } » dans { $store } de { $of }.
datastores3-rollback-body = Dans { $store } de { $of }. La valeur, les UserIds et les attributs du { $when } sont écrits comme nouvelle version ; rien n’est perdu.
datastores3-save-ordered-body = Définit « { $key } » sur { $value } dans { $store } de { $of }.
datastores3-delete-ordered-body = Retire « { $key } » de { $store } de { $of }.
datastores3-save-map-body = Écrit « { $key } » dans la table triée « { $map } » de { $of }.
datastores3-delete-map-body = Retire « { $key } » de la table triée « { $map } » de { $of }.
datastores3-add-body = Ajoute un élément à la fin de la file d’attente « { $queue } » de { $of }.
datastores3-read-body = La lecture masque les éléments aux serveurs de jeu pendant { $seconds } secondes dans { $of }. Si vous ne les éliminez pas, ils réapparaissent à la fin de ce délai.
datastores3-discard-body = Retire définitivement de la file d’attente « { $queue } » de { $of } les éléments que vous venez de lire.
