# Settings › Beta features: one name and description per feature
beta-coedit-name = Coédition en direct
beta-coedit-describe = Partage les modifications en direct avec les autres membres du salon Team Presence de l’emplacement (relais hébergé uniquement). Les modifications distantes forment leurs propres étapes d’annulation ; les modifications simultanées d’un script sont fusionnées, les conflits étant conservés côte à côte.
beta-update-planning-name = Planification des mises à jour
beta-update-planning-describe = Des icônes à compte à rebours en pilotage automatique : des minuteurs sur l’icône actuelle, envoyés à l’avance pour examen, puis mis en place à l’heure prévue par l’éditeur ou par un assistant en arrière-plan que le système exécute tant que le PC est allumé. Pas encore essayé avec Roblox : le changement d’icône nécessite l’autorisation legacy-universe:manage sur la clé.
beta-luau-exports-name = Exports Luau et requires cycliques
beta-luau-exports-describe = export local, export const et export function dans un ModuleScript, comme dans la bêta de Studio du même nom : le module renvoie une table de ce qu’il exporte, et deux modules qui exportent peuvent se require l’un l’autre. Y mêler export et un return de premier niveau est aussi une erreur de compilation.
beta-orthographic-name = Caméra orthographique
beta-orthographic-describe = La vue 3D suit les propriétés ProjectionType, OrthographicSize et OrthographicMode de la caméra de l’emplacement, comme dans la bêta de Studio du même nom : réglez workspace.CurrentCamera.ProjectionType sur Orthographic et la vue devient plate à cette taille, et le zoom réécrit la taille.
beta-camera-controls-name = Nouvelles commandes de caméra de Studio
beta-camera-controls-describe = La caméra d’édition vole comme dans la bêta de Studio du même nom : modes Adaptive, FPS et Orbit sous le View Selector, vitesse de vol qui suit la distance de mise au point, zoom à la molette vers le curseur, Alt + glisser avec le bouton droit pour avancer ou reculer, et un Focus qui s’approche en douceur et cadre la sélection à 70 % de la vue.
beta-draggers-name = Manipulateurs nouvelle génération
beta-draggers-describe = Des poignées de déplacement et de rotation à l’image de la bêta de Studio du même nom : ses couleurs, des poignées plus petites et plus fines, des flèches positives seulement avec un carré pour faire glisser sur chaque plan, et des anneaux dessinés sur leur moitié proche à l’intérieur d’un anneau de vue blanc, avec une boule de commande au centre pour une rotation libre.
beta-ui-blur-name = UIBlur
beta-ui-blur-describe = Ajoute UIBlur au sélecteur d’insertion de l’Explorateur et au + de l’éditeur d’interface, et le dessine comme la bêta du même nom dans Studio : tout ce qui se trouve derrière le cadre parent à l’écran, vue 3D comprise, flouté en Light, Medium ou Heavy, teinté par Color et estompé par Transparency, dans la forme UICorner du cadre. Au plus 10 flous couvrant 1,5 écran s’affichent à la fois, en commençant par le plus haut. Désactivé, un UIBlur ne dessine rien, comme dans Studio.
beta-ugc-visual-name = Visualisation de la validation UGC
beta-ugc-visual-describe = Cliquez sur un résultat dans la vérification d’objet d’avatar et la vue 3D dessine l’endroit de l’objet qui a échoué, aux couleurs de Studio : les arêtes ouvertes d’un maillage non étanche et les sommets d’une cage dont les UV se sont écartés du modèle de référence. Les autres vérifications n’ont aucun endroit à désigner et ne dessinent rien, comme dans Studio.
beta-alpha-mode-name = Mode alpha de MaterialVariant
beta-alpha-mode-describe = Affiche AlphaMode sur un MaterialVariant et dessine chaque mode comme la bêta de Studio du même nom : Overlay montre la couleur de la pièce là où la texture de couleur est transparente, TintMask ne teinte que là où elle est opaque, et Transparency découpe la surface sous un alpha de moitié. Désactivé, l’alpha est ignoré, comme dans Studio, mais la propriété est tout de même enregistrée.
beta-particle-layers-name = Effets de détail et de déformation des ParticleEmitter
beta-particle-layers-describe = Affiche les propriétés de détail, de déformation et AlphaErosion des ParticleEmitter et ParticleEmitter2D, et les dessine comme la bêta du même nom dans Studio : une deuxième image qui défile sur chaque particule, un champ de déformation qui tord les deux images, et une dissolution au fil de la vie de la particule. Désactivée, elles sont ignorées, comme dans Studio, mais elles sont quand même enregistrées.
beta-video-uploads-name = Envoi de vidéos
beta-video-uploads-describe = L’importation accepte les fichiers .mp4 et .mov, comme dans la bêta de Studio du même nom : les limites de Roblox (5 minutes, 4096x2160, 3.75 GB) sont d’abord vérifiées, le prix de 2,000 Robux est demandé avant tout envoi, et la vidéo arrive sous forme de VideoFrame. Roblox n’accepte les vidéos que des comptes de 13 ans et plus à l’identité vérifiée.
beta-auto-reimport-name = Réimportation automatique
beta-auto-reimport-describe = La réimportation des modèles 3D importés, comme dans la bêta de Studio du même nom : le menu de l’Explorateur permet de réimporter un modèle depuis son fichier, de choisir le fichier et d’activer la réimportation automatique, qui réimporte à chaque enregistrement du fichier, pour cette session. Chaque réimportation envoie de nouveau le fichier, les maillages reçoivent donc de nouveaux identifiants de ressource.
beta-solid-meshes-name = Modélisation solide sur les maillages
beta-solid-meshes-describe = Union, Intersect et Negate acceptent les MeshParts, comme dans la bêta de Studio du même nom : un maillage découpe selon ses propres triangles, et un maillage non fermé est refusé avec les mots de Studio. Studio crée un MeshPart qui n’est enregistré que comme un bloc et ne peut pas être séparé ; ici, une union est créée, la forme est donc enregistrée et Separate rend le MeshPart. Désactivé, un MeshPart découpe comme son bloc.
beta-if-local-name = Liaisons if local/const
beta-if-local-describe = if local, if const et while local/while const, comme dans la bêta de Studio du même nom : une liaison limitée au bloc, qui ne s’exécute que si sa valeur est évaluée à vrai. Un seul nom et une seule valeur pour l’instant, comme dans Studio. L’analyse de script connaît aussi cette syntaxe.
beta-sample-name = Fonctionnalité d’exemple
beta-sample-describe = Ne contrôle rien. Affichée uniquement quand RBX_STUDIO_BETA_SAMPLE est défini, pour essayer la page.

# Errors
beta-error-no-config-dir = aucun dossier de configuration pour beta.json
