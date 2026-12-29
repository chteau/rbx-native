# Window
settingswindow-title = Paramètres
settingswindow-search-placeholder = Rechercher
settingswindow-layout-name-placeholder = Nommer cette disposition

# About
settingswindow-about-dev-build = v{ $version } (version de développement)
settingswindow-about-version = Version
settingswindow-about-releases = Versions publiées
settingswindow-about-source = Code source
settingswindow-about-repository = Dépôt
settingswindow-about-source-describe = Logiciel libre sous licence MIT, sur github.com/chteau/rbx-native.
settingswindow-about-licences = Textes des licences
settingswindow-about-licences-describe = CREDITS.md et le dossier licenses sont fournis avec le programme, ainsi que THIRD-PARTY-LICENSES.html pour les crates Rust intégrées.
settingswindow-about-open-page = Ouvrir la page

# AI assistants
settingswindow-ai-server = Serveur
settingswindow-ai-connect = Connecter un client
settingswindow-ai-capabilities = Ce qu’il peut faire
settingswindow-ai-status-running = ACTIF
settingswindow-ai-listening = À l’écoute sur 127.0.0.1:{ $port } pour la passerelle stdio · studio { $studio }
settingswindow-ai-status-failed = ÉCHEC
settingswindow-ai-failed-describe = Il n’a pas pu démarrer ; la Sortie indique pourquoi.
settingswindow-ai-status-off = ARRÊTÉ
settingswindow-ai-off-describe = Activez-le pour permettre à un client IA de lire et de modifier l’emplacement ouvert.
settingswindow-ai-mcp-server = Serveur MCP
settingswindow-ai-clients-server-off = Aucun tant que le serveur est arrêté.
settingswindow-ai-clients-none-yet = Aucun pour l’instant. Un client se connecte à son premier appel d’outil.
settingswindow-ai-clients-none-last = Aucun connecté · dernier appel { $ago }
settingswindow-ai-attached-last-one = { $n } connecté · dernier appel { $ago }
settingswindow-ai-attached-last-other = { $n } connectés · dernier appel { $ago }
settingswindow-ai-attached-one = { $n } connecté
settingswindow-ai-attached-other = { $n } connectés
settingswindow-ai-testing = Test en cours…
settingswindow-ai-test = Tester la connexion
settingswindow-ai-clients = Clients
settingswindow-ai-copied = Copié
settingswindow-ai-copy = Copier
settingswindow-ai-client = Client
settingswindow-ai-config-file = Fichier de configuration
settingswindow-ai-add-desktop = Ajouter à Claude Desktop
settingswindow-ai-age-seconds = il y a { $n } s
settingswindow-ai-age-minutes = il y a { $n } min
settingswindow-ai-age-hours = il y a { $n } h

# Connection test
settingswindow-ai-probe-error = La passerelle n’a pas fonctionné : { $error }.
settingswindow-ai-editors-one = { $n } éditeur
settingswindow-ai-editors-other = { $n } éditeurs
settingswindow-ai-probe-ok-one = La passerelle a répondu avec { $n } outil et a atteint { $editors }, dont celui-ci. Un client configuré comme ci-dessous fonctionnera.
settingswindow-ai-probe-ok-other = La passerelle a répondu avec { $n } outils et a atteint { $editors }, dont celui-ci. Un client configuré comme ci-dessous fonctionnera.
settingswindow-ai-probe-missed-one = La passerelle a répondu avec { $n } outil, mais n’a pas atteint cet éditeur (trouvé : { $editors }). Le serveur MCP est-il actif ici ?
settingswindow-ai-probe-missed-other = La passerelle a répondu avec { $n } outils, mais n’a pas atteint cet éditeur (trouvé : { $editors }). Le serveur MCP est-il actif ici ?

# Claude Desktop install
settingswindow-ai-kept-one = Votre autre serveur a été conservé.
settingswindow-ai-kept-other = Vos { $n } autres serveurs ont été conservés.
settingswindow-ai-backup = L’ancien fichier est enregistré sous { $file }.
settingswindow-ai-reload = Quittez puis rouvrez Claude Desktop pour le charger.
settingswindow-ai-unchanged = { $name } y est déjà configuré ; rien n’a changé.
settingswindow-ai-added = { $name } a été ajouté.
settingswindow-ai-updated = { $name } a été mis à jour (il exécutait { $command }).
settingswindow-ai-something-else = autre chose

# Tool groups
settingswindow-ai-group-explore = Explorer l’emplacement
settingswindow-ai-group-explore-describe = Rechercher dans l’arborescence, inspecter les propriétés de toute instance, distinguer les éditeurs ouverts. Vérifier l’UI sur téléphone, tablette, ordinateur et télé.
settingswindow-ai-group-scripts = Lire et modifier les scripts
settingswindow-ai-group-scripts-describe = Lire, parcourir et fouiller (grep) tous les scripts. Chaque modification est une étape d’annulation distincte.
settingswindow-ai-group-luau = Exécuter du Luau
settingswindow-ai-group-luau-describe = Exécuter du code dans l’emplacement édité, ou sur le client ou le serveur d’un test de jeu.
settingswindow-ai-group-playtest = Test de jeu
settingswindow-ai-group-playtest-describe = Lancer et arrêter le jeu, lire la Sortie, capturer la vue 3D, déplacer le personnage, taper et cliquer.
settingswindow-ai-group-assets = Ressources
settingswindow-ai-group-assets-describe = Rechercher dans le Creator Store, insérer des modèles, importer des fichiers de modèles et des kits CC0 gratuits, téléverser et stocker des images, téléverser des sons. Insérer un rig comme PNJ.
settingswindow-ai-group-docs = Documentation et guides Roblox
settingswindow-ai-group-docs-describe = Lire les pages creator-docs et des guides sur le scripting, la construction de mondes, le style d’interface, la monétisation, les performances et plus encore.
settingswindow-ai-group-snapshots = Instantanés
settingswindow-ai-group-snapshots-describe = Sauvegarder l’emplacement ou un Local Run en cours, essayer quelque chose, puis y revenir.
settingswindow-ai-group-helpers = Agents auxiliaires et enregistrement
settingswindow-ai-group-helpers-describe = Confier une tâche à un auxiliaire sur le modèle de votre client (s’il prend en charge l’échantillonnage) et enregistrer l’emplacement.
settingswindow-ai-group-generation = Génération par IA de Studio
settingswindow-ai-group-generation-describe = Répertoriés pour que les requêtes écrites pour Studio continuent de fonctionner. Roblox n’a pas d’API publique pour ces outils : chacun indique pourquoi il ne peut pas s’exécuter ici.
settingswindow-ai-tools-one = { $n } outil
settingswindow-ai-tools-other = { $n } outils
