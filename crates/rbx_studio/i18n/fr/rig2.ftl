# Avatar import › download log
rig2-route-anonymous = Téléchargements de ressources : d’abord anonymes, puis rien (non connecté)
rig2-served-anonymous = Ressource { $id } : obtenue en anonyme
rig2-asset-failed = Ressource { $id } : { $why }
# Download errors
rig2-download-auth = HTTP 401 : Roblox ne fournit cette ressource qu’à un compte connecté. Connectez-vous dans Paramètres › Compte
rig2-download-no-access = HTTP { $status } : non téléchargeable publiquement, et le compte connecté ne peut pas la lire : Roblox ne fournit les vêtements et objets qu’aux comptes qui les possèdent ou les ont créés ({ $detail })
rig2-download-forbidden = HTTP { $status } : non téléchargeable publiquement, et le compte connecté ne peut pas la lire non plus
rig2-download-gone = HTTP 404 : supprimée ou modérée
rig2-download-rate-limited = HTTP 429 : Roblox limite la fréquence des téléchargements
# Avatar request errors
rig2-empty-this-avatar = cet avatar ne porte aucune ressource, il n’y a donc rien à importer (Roblox renvoie le même avatar vide pour les identifiants inexistants, les avatars privés et les comptes jamais habillés)
rig2-empty-user-avatar = l’avatar de l’utilisateur { $user } ne porte aucune ressource, il n’y a donc rien à importer (Roblox renvoie le même avatar vide pour les identifiants inexistants, les avatars privés et les comptes jamais habillés)
rig2-user-unknown = Aucun utilisateur Roblox n’a l’identifiant { $user }
rig2-user-no-avatar = Roblox n’a aucun avatar pour l’utilisateur { $user } (HTTP { $status }) : l’identifiant n’existe peut-être pas, ou le compte est peut-être banni
rig2-user-rate-limited = Roblox limite la fréquence des requêtes d’avatar (HTTP 429). Patientez un instant puis réessayez l’insertion
rig2-user-rate-limited-retry = Roblox limite la fréquence des requêtes d’avatar (HTTP 429), nouvel essai possible dans { $seconds } s. Patientez un instant puis réessayez l’insertion
rig2-user-unreachable = Impossible de joindre Roblox ({ $message }). Vérifiez votre connexion
rig2-user-unreadable = Roblox a envoyé pour l’utilisateur { $user } un avatar illisible ({ $error }) ; le compte est peut-être banni ou privé
# What became of worn assets
rig2-asset-note = { $name } (id { $id }, { $kind }) : { $why }
rig2-keeps-stock-head = { $error } ; le rig conserve sa tête et son visage d’origine
rig2-no-step = aucune étape de l’importation ne l’a pris en charge
rig2-no-place = le rig n’a pas d’emplacement pour un élément de type { $kind }
rig2-r6-package = un ensemble R6 (CharacterMeshes) ; le rig R15 attend des pièces R15
rig2-no-complete-part = aucune pièce R15 de l’ensemble ne porte tous les attachments de rig de la pièce d’origine
rig2-no-head-mesh = aucun maillage de tête trouvé dans le modèle
rig2-no-animation = aucune de ses animations ne correspond à un état du script Animate
rig2-dynamic-head-r15 = les têtes dynamiques sont réservées au R15 ; le rig R6 garde sa tête cubique
rig2-unreadable-model-error = modèle illisible : { $error }
rig2-unreadable-model = modèle illisible
rig2-no-clothing = aucun Shirt, Pants ou ShirtGraphic dans le modèle
rig2-clothing-no-texture = le vêtement n’a pas de texture
rig2-clothing-empty-texture = le vêtement a une texture vide
rig2-no-decal = aucun Decal dans le modèle
rig2-face-no-texture = le visage n’a pas de texture
rig2-no-head = le rig n’a pas de Head
rig2-r15-package = un ensemble R15 (des pièces, pas des CharacterMeshes) ; le rig R6 a des pièces cubiques
rig2-layered-note = le vêtement est ajusté de cage à cage, de façon proche de Roblox sans reproduire exactement son déformateur : Puffiness, ShrinkFactor et BindOffset ne sont pas appliqués, et un corps masqué sous le tissu dans Roblox peut encore transparaître par endroits
rig2-layered-r15 = les vêtements superposés s’ajustent à la cage corporelle R15 ; le rig R6 n’en a pas
rig2-no-accessory = aucun Accessory ou Hat dans le modèle
rig2-copy-failed = impossible de le copier dans le rig
rig2-no-handle = il n’a pas de Handle
rig2-no-part = le rig n’a pas de { $part }
rig2-makeup-r15 = le maquillage est peint dans les UV de la tête R15 ; la tête R6 est un bloc
rig2-no-makeup-decal = aucun Decal avec un WrapTextureTransfer dans le modèle
rig2-no-attachment = le rig n’a pas de { $attachment } sur lequel le porter
rig2-attachment-no-part = l’attachment n’a pas de pièce
