# Play sandbox
misc7-sandbox-setting = Paramètres › Compte › Jouer
misc7-sandbox-origin = Jouer publie des copies de test dans votre expérience bac à sable (emplacement { $place }) : { $url }. Vous pouvez la changer dans { $setting }.
misc7-sandbox-list-failed = Impossible de rechercher un bac à sable existant ({ $err }). Collez plutôt un lien d’emplacement dans { $setting }.
misc7-sandbox-no-sign-in = La création du bac à sable nécessite votre connexion Roblox. Connectez-vous dans Paramètres › Compte, ou collez un lien d’emplacement dans { $setting }.
misc7-sandbox-sign-in-expired = Votre connexion Roblox a expiré : reconnectez-vous dans Paramètres › Compte.
misc7-sandbox-refused = Roblox a refusé de créer le bac à sable ({ $err }). Collez plutôt un lien d’emplacement dans { $setting }.
misc7-sandbox-name-refused = Roblox a créé l’expérience { $id }, mais a refusé son nom ({ $err }). Renommez-la « { $name } » dans les Paramètres du jeu.
misc7-sandbox-not-private = L’expérience bac à sable { $id } n’est pas privée. Rendez-la privée dans les Paramètres du jeu.

# Pre-publish dock
misc7-prepublish-rule-broken-asset = Les identifiants de contenu qui ne sont pas des références `rbxassetid://`, que Roblox déclare inexistants ou refuse, et les identifiants vides dont un MeshPart, FileMesh, Animation, Sound ou Decal a besoin.
misc7-prepublish-rule-not-checked = Les identifiants sur lesquels le service de ressources n’a pas pu être interrogé (hors ligne). Requêtes en lecture seule, une fois par identifiant et par session.
misc7-prepublish-rule-local = Les fichiers gardés à côté de l’emplacement, dans le dossier En local seulement du Gestionnaire de ressources. Roblox ne les a pas : ils ne s’y chargeront pas tant que vous ne les aurez pas envoyés.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace` et les méthodes marquées Deprecated par le dump de l’API.
misc7-prepublish-rule-unanchored = Les pièces non ancrées du Workspace sans soudure ni contrainte vers une pièce ancrée, hors personnages et outils, comptées par modèle.
misc7-prepublish-rule-pcall = Les appels DataStore et MemoryStore hors de `pcall`, `xpcall` ou d’une Promise.
misc7-prepublish-rule-geometry = Les MeshParts au-delà de la limite Roblox de { $mesh } triangles (erreur), les unions de plus de { $union } triangles.
misc7-prepublish-rule-budget = Plus de { $parts } pièces ou { $instances } instances dans l’emplacement.
misc7-prepublish-rule-streaming = Avec StreamingEnabled, du code client qui atteint une pièce avec `.` au lieu de `WaitForChild`.
misc7-prepublish-rule-audit = Tout ce que trouve l’Audit de sécurité est aussi listé, sous ses propres règles.
misc7-prepublish-options = Options du panneau de prépublication
misc7-prepublish-checking = Vérification…
misc7-prepublish-ask = Demander avant de publier
misc7-prepublish-hide-rules = Masquer les règles
misc7-prepublish-rules = Règles
misc7-prepublish-check-now = Vérifier
misc7-prepublish-errors-one = { $n } erreur
misc7-prepublish-errors-other = { $n } erreurs
misc7-prepublish-warnings-one = { $n } avertissement
misc7-prepublish-warnings-other = { $n } avertissements
misc7-prepublish-infos-one = { $n } info
misc7-prepublish-infos-other = { $n } infos
misc7-prepublish-clean = Aucun problème détecté
misc7-prepublish-security-audit = Audit de sécurité

# Copy / Paste Properties
misc7-clipboard-copy = Copier les propriétés
misc7-clipboard-paste = Coller les propriétés
misc7-clipboard-copied-one = { $n } propriété copiée depuis { $class } « { $name } »
misc7-clipboard-copied-other = { $n } propriétés copiées depuis { $class } « { $name } »
misc7-clipboard-nothing = Aucune des propriétés copiées de { $class } ne s’applique ici, ou elles sont déjà identiques
misc7-clipboard-pasted = Collage effectué : { $properties } sur { $instances }
misc7-clipboard-properties-one = { $n } propriété
misc7-clipboard-properties-other = { $n } propriétés
misc7-clipboard-instances-one = { $n } instance
misc7-clipboard-instances-other = { $n } instances

# Properties rows
misc7-property-pick-object = Choisir un objet dans l’Explorateur
misc7-ref-clear-none = Effacer (aucun)
misc7-ref-clear-nil = Effacer (nil)
misc7-ref-selecting = Sélection…
misc7-ref-select-class = Sélectionner { $class }…

# Explorer query mode and drag
misc7-query-selected = Sélection : { $matches }
misc7-query-mode = Mode requête
misc7-query-select = Sélectionner
misc7-query-search = Rechercher
misc7-query-matches-one = { $n } résultat
misc7-query-matches-other = { $n } résultats
misc7-drag-instances-one = { $n } instance
misc7-drag-instances-other = { $n } instances

# Require Graph
misc7-require-title = Graphe des require
misc7-require-graphing = Création du graphe…
misc7-require-summary = { $scripts } · { $requires } · { $cycles } · { $unknown }
misc7-require-scripts-one = { $n } script
misc7-require-scripts-other = { $n } scripts
misc7-require-requires-one = { $n } require
misc7-require-requires-other = { $n } require
misc7-require-cycles-one = { $n } cycle
misc7-require-cycles-other = { $n } cycles
misc7-require-unknowns-one = { $n } inconnu
misc7-require-unknowns-other = { $n } inconnus
misc7-require-rerun = Relancer
misc7-require-modules-one = { $n } module
misc7-require-modules-other = { $n } modules
misc7-require-never-received = Ln { $line }, le client ne reçoit jamais { $name }
misc7-require-name-line = { $name } · Ln { $line }
misc7-require-line = Ln { $line }
misc7-require-section-cycles = CYCLES
misc7-require-section-crossing = LE CLIENT REQUIERT LE SERVEUR
misc7-require-section-unknown = REQUIRE INCONNUS
misc7-require-section-unused = MODULES INUTILISÉS
misc7-require-no-issues = Aucun cycle, croisement, require inconnu ni module inutilisé.
misc7-require-legend-unknown = inconnu
misc7-require-legend-crossing = client → serveur
misc7-require-legend-cycle = cycle
misc7-require-empty = Aucun ModuleScript, et aucun script ne fait de require.
misc7-require-tag-unused = inutilisé
misc7-require-tag-client = client
