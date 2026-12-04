# Auto-rigger
rig-source = Rig auto
rig-no-cages = Ce rig n’a pas de cages corporelles, les vêtements superposés ne s’y adapteront donc pas : { $reason }
rig-cache-part-failed = mise en cache de { $part } : { $error }
rig-cache-upload-failed = mise en cache de l’envoi : { $error }
rig-pick-prompt = Créer automatiquement le rig d’un maillage
rig-rigging = Création du rig de { $name }…
rig-cut-restored = { $error }. Les articulations sont revenues au dernier rig découpé avec succès.
rig-no-workspace = L’emplacement n’a pas de Workspace
rig-rigged-one = Rig de { $name } créé : 15 pièces, { $n } triangle. Ajustez les articulations, puis publiez.
rig-rigged-other = Rig de { $name } créé : 15 pièces, { $n } triangles. Ajustez les articulations, puis publiez.

# Publish
rig-nothing-to-publish = Aucun rig à publier : ses pièces utilisent déjà des maillages envoyés
rig-publishing = Publication de { $name }…
rig-cut-gone = La découpe de { $name } n’est plus dans le cache local : relancez le rig automatique du maillage
rig-cages-refused = Roblox a refusé l’envoi avec les cages corporelles ({ $error }), il a donc été fait sans elles : les vêtements superposés ne s’adapteront pas à ce rig
rig-cages-ignored = L’envoi contenait des cages corporelles, mais l’importation de Roblox n’en a tiré aucun WrapTarget : les vêtements superposés ne s’adapteront pas à ce rig
rig-published = Publié en tant que modèle { $id } : chaque pièce utilise désormais son maillage envoyé
rig-published-partial-one = Publié en tant que modèle { $id }, mais seule { $n } pièce sur 15 a été trouvée dans l’envoi
rig-published-partial-other = Publié en tant que modèle { $id }, mais seules { $n } pièces sur 15 ont été trouvées dans l’envoi
rig-joint-guarded = { $joint } s’arrête au bout de son membre : une articulation reste entre ses voisines et à l’intérieur du maillage.

# Model sources
rig-model-read-failed = impossible de lire { $path } : { $error }
rig-model-already-rigged-one = Le modèle a déjà un rig ({ $n } instance Bone ou Motor6D) : le rig automatique attend un modèle sans rig
rig-model-already-rigged-other = Le modèle a déjà un rig ({ $n } instances Bone ou Motor6D) : le rig automatique attend un modèle sans rig
rig-model-unions-one = Le modèle contient { $n } opération d’union, que le rig automatique ne peut pas lire : convertissez-la d’abord en MeshPart
rig-model-unions-other = Le modèle contient { $n } opérations d’union, que le rig automatique ne peut pas lire : convertissez-les d’abord en MeshParts
rig-model-empty = Le modèle est vide : il ne contient aucune pièce à rigger
rig-model-fetch-failed = Impossible de récupérer les maillages du modèle (êtes-vous hors ligne ?) : { $errors }
rig-model-no-geometry = Le modèle n’a aucune géométrie visible à rigger
rig-model-mixed-texture = Les pièces du modèle n’ont pas toutes la même texture, le rig est donc créé sans
rig-model-mixed-surface = Les pièces du modèle ne partagent pas toutes le même SurfaceAppearance, le rig est donc créé sans
rig-model-mixed-colour = Les pièces du modèle n’ont pas toutes la même couleur, le rig est donc créé sans
