# Test ribbon › Network tile and popover
play2-net-footnote = Dégrade le trafic de jeu UDP du client Roblox, pour que le jeu lui-même soit ralenti. Les téléchargements (TCP) et la vue en direct de cet éditeur ne sont pas ralentis.
play2-net-footnote-windivert = Utilise le WinDivert fourni.
play2-net-footnote-sober = Nécessite Sober ou Roséline.
play2-net-footnote-first-windows = Le premier test avec simulation dans cette fenêtre demande l’approbation d’un administrateur.
play2-net-footnote-first-macos = Le premier test avec simulation installe un petit assistant root (pf et dummynet exigent root) et demande votre mot de passe une seule fois.
play2-net-latency = Latence
play2-net-jitter = Gigue
play2-net-loss = Perte de paquets (max. 0.5)
play2-net-tile = Réseau
play2-net-tooltip = Simulation réseau : { $name }
play2-net-tooltip-needs = Simulation réseau : { $name } ({ $needs })
play2-net-delete = Supprimer
play2-net-reset = Réinitialiser
play2-net-save = Enregistrer
play2-net-apply = Appliquer
play2-net-replace-apply = Remplacer et appliquer
play2-net-save-apply = Enregistrer et appliquer
play2-net-title = Simulation réseau
play2-net-preset = Préréglage
play2-net-inbound = Entrant
play2-net-inbound-hint = serveur → client
play2-net-outbound = Sortant
play2-net-outbound-hint = client → serveur

# Network shaper
play2-shaper-change-failed = Impossible de modifier la simulation réseau : { $error }.
play2-shaper-off = La simulation réseau est désactivée pour ce test : { $reason }.
play2-shaper-flatpak = la version Flatpak ne peut pas démarrer Sober dans un espace de noms réseau simulé (cela exige flatpak, unshare et slirp4netns de l’hôte) ; la version GitHub de rbx-native le permet
play2-shaper-no-client = elle nécessite le client Sober ou Roséline (flatpak), et aucun n’a été trouvé
play2-shaper-unpack-failed = impossible de décompresser slirp4netns ({ $err })
play2-shaper-notice = Simulation réseau : { $notice }.
play2-shaper-not-supported = non pris en charge ici
play2-shaper-unsupported = indisponible sur cette plateforme : aucun outil de simulation de paquets n’existe pour elle
play2-net-needs-first-windows = le premier test avec simulation dans cette fenêtre demande l’approbation d’un administrateur
play2-net-needs-first-macos = le premier test avec simulation installe un petit assistant root (pf et dummynet exigent root) et demande votre mot de passe une seule fois
play2-net-needs-shipped = utilise les fichiers WinDivert.dll et WinDivert64.sys fournis à côté de l’éditeur
play2-net-needs-both = { $shipped } ; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } s’exécute sans points d’arrêt dans ce test : sa préparation pour le débogage a échoué ({ $err }).
play2-warn-purchases = { $name } appelle MarketplaceService mais n’a pas pu être préparé pour les achats de test ({ $err }) ; ses achats ne sont pas simulés dans ce test.
play2-warn-prints = { $name } n’a pas pu être préparé pour afficher les tables sous forme d’arbre ({ $err }) ; ses tables s’affichent en texte brut dans ce test.
play2-warn-marks = { $name } n’a pas pu être préparé pour les repères de test ({ $err }) ; ses appels à rbxnative.mark sont ignorés dans ce test.
play2-warn-touches = { $name } utilise UserInputService mais n’a pas pu être préparé pour les touchers simulés ({ $err }) ; sur un appareil tactile simulé, il voit la souris dans ce test.
play2-no-instances = L’emplacement ne contient aucune instance : il n’y a rien à jouer.
play2-preflight-too-large = L’emplacement pèse { $size } Mo ; Roblox accepte au maximum { $max } Mo via Open Cloud.
play2-preflight-incomplete-one = { $n } instance { $class } risque d’être publiée incomplète via Open Cloud.
play2-preflight-incomplete-other = { $n } instances { $class } risquent d’être publiées incomplètes via Open Cloud.

# Play session: Output rows
play2-connected = Connecté au serveur (version { $version } de l’emplacement).
play2-disabled-http = Les requêtes HTTP sont désactivées dans le jeu, et la sonde ne peut pas fonctionner sans elles.
play2-disabled-loadstring = loadstring est désactivé dans le jeu, et la sonde ne peut pas fonctionner sans lui.
play2-disabled-both = Les requêtes HTTP et loadstring sont désactivés dans le jeu, et la sonde ne peut pas fonctionner sans eux.
play2-stopped = Test arrêté.
play2-ended-client = Test terminé : Roblox a été fermé.
play2-ended-window = Test terminé : la fenêtre Roblox a été fermée.
play2-ended-left = Test terminé : vous avez quitté le jeu.
play2-ended-server = Test terminé : le serveur s’est arrêté.
play2-failed-update-pending = Échec du test : Sober ne peut pas rejoindre de jeux pour le moment. Il attend une mise à jour pour la dernière version de Roblox. Installez Roséline (net.buwryy.Roseline) et Jouer l’utilisera tant que Sober est indisponible.
play2-failed-unavailable = Échec du test : Sober ne peut pas rejoindre de jeux pour le moment ({ $why }). Installez Roséline (net.buwryy.Roseline) et Jouer l’utilisera tant que Sober est indisponible.
play2-failed-closed-early = Échec du test : Roblox s’est fermé avant l’ouverture du jeu.
play2-failed = Échec du test : { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } i/s
play2-stats-ping-short = ping { $value } ms
play2-stats-player-count-one = { $n } joueur
play2-stats-player-count-other = { $n } joueurs
play2-stats-memory-short = { $value } Mo
play2-stats-entry = { $label } : { $value }
play2-unit-megabytes = Mo
play2-unit-kilobytes-per-second = Ko/s
play2-stats-frame-rate = Fréquence d’images
play2-stats-physics-rate = Fréquence physique
play2-stats-frame-time = Durée d’image
play2-stats-ping = Ping
play2-stats-memory = Mémoire
play2-stats-sent = Envoyé
play2-stats-received = Reçu
play2-stats-instances = Instances : { $count }
play2-stats-players = Joueurs : { $count }

# 3D view veil (macOS)
play2-veil-title = Une session de jeu Roblox est active
play2-veil-text = macOS ne peut pas afficher le jeu dans cette vue, il s’exécute donc dans l’application Roblox. Appuyez sur F8 dans le jeu pour ouvrir le panneau RbxNative : Sortie, statistiques et débogueur.
play2-veil-stop = Arrêter
play2-veil-show = Afficher Roblox
play2-veil-not-running = Roblox n’est plus en cours d’exécution.
play2-net-footnote-local = Dégrade le trafic entre le serveur de Local Run et ses joueurs, pour que le jeu lui-même soit ralenti. Les téléchargements de cet éditeur ne sont pas ralentis.
