# Play: client updates and start steps
play-client-updated = { $name } a été mis à jour vers sa dernière version.
play-client-update-failed = Impossible de mettre à jour { $name } ({ $why }) : ce test utilise la version installée.
play-real-client = Ancien Jouer (Sober / Roséline)
play-local-offline = Vous êtes hors ligne : Jouer utilise Local Run, directement dans l’éditeur.
play-local-signed-out = Vous n’êtes pas connecté à Roblox : Jouer utilise Local Run, directement dans l’éditeur.
play-local-no-client = Le client Roblox n’est pas installé : Jouer utilise Local Run, directement dans l’éditeur.
play-local-network-lost = Roblox n’est plus joignable : ce test se joue en Local Run.
play-step-sandbox = Préparation du bac à sable…
play-sandbox-made = Un bac à sable privé a été créé pour Jouer : une expérience nommée « { $name } » sur votre compte. Vous pouvez le changer dans { $setting }.
play-step-checking = Recherche de Roblox…
play-fail-no-sandbox = aucun emplacement bac à sable n’est choisi.
play-fail-channel = le canal local n’a pas pu démarrer : { $err }.
play-step-closing = Fermeture de Roblox…
play-fail-close = Impossible de fermer Roblox : { $err }.
play-step-tunnel-open = Ouverture du tunnel…
play-fail-cloudflared = impossible d’extraire le cloudflared fourni : { $err }
play-step-tunnel-wait = Attente du tunnel…
play-fail-tunnel-timeout = le tunnel n’a pas répondu en 60 secondes.
play-step-preparing = Préparation de l’emplacement…
play-step-publishing = Publication dans le bac à sable…
play-fail-publish = la publication dans le bac à sable a échoué : { $err }
play-restart-failed = Les anciens serveurs de test n’ont pas pu être redémarrés ({ $err }), Jouer peut donc arriver sur un serveur périmé.
play-rename-scope = Votre compte ne peut pas modifier cette place.
play-rename-failed = Impossible de renommer le bac à sable en « { $name } » ({ $err }). { $why }
play-step-starting = Démarrage de Roblox…
play-fail-start = Impossible de démarrer Roblox : { $err }.
play-step-embedding = Intégration de la fenêtre Roblox…
play-embed-no-keyboard = { $err } Si vous cliquez dans le jeu, il risque de ne pas recevoir le clavier.
play-embed-own-window = { $err } Roblox reste dans sa propre fenêtre.
play-sober-update-pending = une mise à jour pour la dernière version de Roblox est attendue
play-client-switch = { $from } ne peut pas rejoindre de jeux pour le moment ({ $why }). Ce test s’ouvre dans { $next } à la place.

# Running session
play-teleporting = Téléportation : nous vous suivons vers le serveur suivant.
play-followed = Vous avez été suivi sur le nouveau serveur.
play-join-copied = Lien pour rejoindre ce serveur copié : { $uri }
play-join-none = Aucun serveur de jeu n’est encore en cours pour y inviter quelqu’un.
play-script-only-in-game = { $path } n’existe que dans le jeu en cours : son code source ne peut pas être affiché.

# Dialogs
play-sandbox-dialog-title = Bac à sable privé créé pour Jouer
play-sandbox-dialog-body = Il s’agit d’une expérience nommée « { $name } » sur votre compte. Vous pouvez le changer dans les Paramètres.
play-sandbox-dialog-open = Ouvrir le réglage
play-ok = OK
play-running-title = Roblox est déjà en cours d’exécution
play-running-body = Jouer le ferme et démarre votre test.
play-cancel = Annuler
play-close-and-play = Fermer et jouer

# Client options
play-desktop-menus-touch = { $client } exécute le client de bureau de Roblox : les menus de Roblox restent ceux du bureau. Vos scripts voient tout de même un appareil tactile.
play-desktop-menus-console = { $client } exécute le client de bureau de Roblox : les menus de Roblox restent ceux du bureau. Vos scripts voient tout de même une console.
play-flatpak-options = La version Flatpak ouvre Sober via le portail du bureau : l’appareil simulé et l’émulateur de manette n’atteignent donc pas ce test. La version GitHub de rbx-native les prend en charge.

# Network Simulator
play-network-off = Désactivé
play-network-custom = Personnalisé
play-network-name-empty = Donnez un nom au préréglage.
play-network-name-reserved = Les noms des préréglages intégrés et « Custom » sont réservés.
play-network-next-play = S’appliquera au prochain Jouer : ce test a démarré sans simulation.
play-network-menu-off = Désactivé (aucune simulation)
play-network-flatpak = Indisponible dans la version Flatpak : limiter le réseau nécessite flatpak, unshare et slirp4netns sur l’hôte. La version GitHub de rbx-native le permet.

# Préréglages de simulation réseau
play-network-preset-fiber = Fibre idéale
play-network-preset-broadband = Haut débit filaire
play-network-preset-wifi = Wi-Fi domestique
play-network-preset-4g = Mobile standard (4G/LTE)
play-network-preset-3g = Mauvaise connexion (3G)
