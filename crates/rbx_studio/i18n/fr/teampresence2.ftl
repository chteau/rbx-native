# Collaborators dock › notes
teampresence2-note = La présence ne fonctionne que pour les collaborateurs qui ont Studio ouvert avec le plugin de présence rbx-native en cours d’exécution.
teampresence2-studio-note = Première fois dans Studio ? Il demande si le plugin peut accéder à ntfy.sh et à 127.0.0.1. Autorisez les deux. Avec RbxNative sur le même ordinateur, il ne demandera rien d’autre. Pour une personne utilisant RbxNative sur un autre ordinateur, il demande aussi l’accès à une adresse trycloudflare.com, différente à chaque ouverture de RbxNative.
# Connection status
teampresence2-status-hosting = Connecté · héberge le salon pour les collaborateurs
teampresence2-status-waiting = En attente que des collaborateurs ouvrent l’emplacement
teampresence2-status-off = Désactivé
teampresence2-status-no-place = Liez d’abord ce fichier à un emplacement Roblox (Publier)
teampresence2-status-no-secret = Cet emplacement n’est pas encore partagé. Partagez-le pour y placer une clé de présence et ouvrir le salon.
teampresence2-status-no-user = Connectez-vous à Roblox (Paramètres > Compte) pour que les collaborateurs sachent qui vous êtes
teampresence2-status-connecting = Connexion...
teampresence2-status-connected = Connecté
teampresence2-status-refused = Refusé : { $why }
teampresence2-status-reconnecting = Reconnexion : { $why }
teampresence2-status-mock = Salon simulé
teampresence2-status-minted = { $status }. Cet emplacement n’avait pas de clé de présence, une clé a donc été créée. Enregistrez-le sur Roblox (Fichier > Enregistrer sur Roblox) pour que Studio la reçoive. Si Studio a déjà l’emplacement ouvert avec sa propre clé, enregistrez-le plutôt depuis Studio et le changement se fera tout seul.
# Paused tunnel
teampresence2-paused-rate-limited = Cloudflare limite le débit de ce réseau
teampresence2-paused-now = Connecté · Studio sur cet ordinateur vous voit. Collaborateurs distants en pause : { $why }, nouvelle tentative en cours
teampresence2-paused-later = Connecté · Studio sur cet ordinateur vous voit. Collaborateurs distants en pause : { $why }, nouvelle tentative dans { $left }
# Key conflict
teampresence2-conflict-studio = Studio a cet emplacement ouvert avec une clé de présence différente, vous ne pouvez donc pas vous voir.
teampresence2-conflict-native = Un autre RbxNative a cet emplacement ouvert avec une clé de présence différente, vous ne pouvez donc pas vous voir.
teampresence2-conflict-studio-reopen = Studio a une copie plus ancienne : fermez l’emplacement dans Studio et rouvrez-le depuis Roblox.
teampresence2-conflict-native-switches = Il passera de lui-même à la clé enregistrée sur Roblox.
teampresence2-conflict-studio-unreadable = Impossible de lire l’emplacement enregistré sur Roblox ({ $why }). Enregistrez l’emplacement depuis Studio (Fichier > Enregistrer sur Roblox), puis rouvrez-le ici depuis Mes jeux et choisissez Télécharger la version publiée.
teampresence2-conflict-native-unreadable = Impossible de lire l’emplacement enregistré sur Roblox ({ $why }). Publiez-le d’un côté, puis rouvrez-le de l’autre depuis Mes jeux et choisissez Télécharger la version publiée.
teampresence2-conflict-studio-save = Enregistrez l’emplacement dans Studio (Fichier > Enregistrer sur Roblox) et le passage à la clé de Studio se fera tout seul.
teampresence2-conflict-native-publish = Publiez l’emplacement depuis l’un des deux et l’autre changera de clé tout seul.
# Catch-up author summary
teampresence2-author-line = { $name } a fait { $edits } sur { $properties } dans { $instances }
teampresence2-edits-one = { $n } modification
teampresence2-edits-other = { $n } modifications
teampresence2-properties-one = { $n } propriété
teampresence2-properties-other = { $n } propriétés
teampresence2-instances-one = { $n } instance
teampresence2-instances-other = { $n } instances
# Collaborator row
teampresence2-selected = Sélection : { $total }
teampresence2-selected-unresolved = Sélection : { $total } (dont { $unresolved } hors de cet emplacement)
teampresence2-script-open = A ouvert { $path }
teampresence2-last-edit = { $property } de { $path } -> { $value }
# Dock body
teampresence2-dock-options = Options du panneau Collaborateurs
teampresence2-relay = Relais : { $url } ({ $kind })
teampresence2-share-presence = Partager ma présence
teampresence2-owner-setup = Configuration du propriétaire, enregistrée dans l’emplacement à chaque modification
teampresence2-relay-auto = Auto
teampresence2-share-place = Partager cet emplacement
teampresence2-advanced-open = Avancé ▾
teampresence2-advanced-closed = Avancé ▸
teampresence2-away-title = Pendant votre absence
teampresence2-dismiss = Ignorer
teampresence2-away-changes-one = { $n } changement dans l’emplacement depuis votre dernière visite
teampresence2-away-changes-other = { $n } changements dans l’emplacement depuis votre dernière visite
teampresence2-view-changes = Voir les changements
teampresence2-values-not-shared = Les valeurs modifiées ne sont pas partagées ; consultez l’historique de l’emplacement pour les détails.
# Native Team Create
teampresence2-tc-joining = Connexion à Team Create…
teampresence2-tc-connected = Dans Team Create : ceci est l’emplacement en direct.
teampresence2-tc-leave = Quitter
teampresence2-tc-rejoin = Rejoindre
