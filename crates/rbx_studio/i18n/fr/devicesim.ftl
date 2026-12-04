# Platforms, tiers, orientations
devicesim-platform-phone = Téléphone
devicesim-platform-tablet = Tablette
devicesim-platform-desktop = Ordinateur
devicesim-platform-console = Console
devicesim-platform-headset = Casque
devicesim-tier-flagship = Haut de gamme
devicesim-tier-mid-range = Milieu de gamme
devicesim-tier-entry = Entrée de gamme
devicesim-orientation-portrait = Portrait
devicesim-orientation-landscape = Paysage

# Device names
devicesim-custom = Personnalisé
devicesim-name-desktop-1080p = Ordinateur 1080p
devicesim-name-desktop-1440p = Ordinateur 1440p
devicesim-name-laptop = Portable 1366×768

# Display scaling and keyboard layouts
devicesim-scaling-fit = Ajuster à la fenêtre
devicesim-scaling-actual = Résolution réelle
devicesim-scaling-physical = Taille physique
devicesim-layout-azerty = AZERTY (français)

# Client report
devicesim-input-touch = tactile
devicesim-input-keyboard = clavier
devicesim-input-gamepad = manette
devicesim-input-none = aucune entrée
devicesim-summary-ten-foot-on = client { $size } · { $inputs } · ten-foot activé
devicesim-summary-ten-foot-off = client { $size } · { $inputs } · ten-foot désactivé
devicesim-summary-keyboard = clavier affiché
devicesim-summary-last-input = dernière entrée { $input }
devicesim-check = Vérification de l’appareil : { $values }.
devicesim-check-differs = Vérification de l’appareil : { $values } ; écran simulé { $screen } (différent).
devicesim-check-matches = Vérification de l’appareil : { $values } ; écran simulé { $screen } (identique).
devicesim-check-unavailable = indisponible

# Device menu
devicesim-restart-note = Arrêtez puis relancez Jouer pour passer le client aux commandes de cet appareil (tactile, console ou ordinateur) : Sober ne les lit qu’au lancement.
devicesim-tile = Appareil
devicesim-current = Appareil actuel
devicesim-current-hint = Aucune simulation : la vue 3D et le client de jeu gardent leur propre taille et leurs propres commandes.
devicesim-rotate-portrait = Pivoter en portrait
devicesim-rotate-landscape = Pivoter en paysage
devicesim-no-play-hint = Aperçu en édition uniquement. Jouer : indisponible — Sober ne gère pas la VR.
devicesim-take-screen = Utiliser la taille d’écran comme personnalisée
devicesim-take-screen-hint = Saisissez d’abord une largeur et une hauteur dans la ligne Écran du panneau Vue 3D.
devicesim-custom-platform = Plateforme personnalisée : { $from } → { $to }

# Device options
devicesim-keyboard = Clavier à l’écran
devicesim-keyboard-hint = Affiche un aperçu du clavier système sur le bas de l’écran. En jeu, il apparaît de lui-même quand une TextBox ou la barre de discussion a le focus, et les scripts du jeu le lisent via OnScreenKeyboardSize. L’interface de Roblox ne le voit pas.
devicesim-back = Bouton Retour Android
devicesim-back-hint = Appareils Android, en jeu : envoie Échap au client, ce qui ouvre le menu de Roblox comme le fait Retour.
devicesim-back-hint-linux-only = Linux uniquement : le client reçoit la touche via la fenêtre de Sober.
devicesim-layout = Disposition du clavier
devicesim-scaling = Mise à l’échelle
devicesim-scaling-fit-hint = Aussi grand que la vue 3D le permet.
devicesim-scaling-actual-hint = Un point de l’appareil pour un pixel de l’éditeur, la taille à laquelle Jouer affiche le client.
devicesim-scaling-physical-hint = La taille réelle de l’appareil, en supposant 96 dpi × l’échelle de la fenêtre. Les moniteurs, téléviseurs et casques n’ont pas de taille : l’écran est alors ajusté. Jouer est toujours en 1:1.

# Client errors
devicesim-cover-error = Cache du clavier : { $error }
devicesim-back-error = Bouton Retour Android : { $error }
