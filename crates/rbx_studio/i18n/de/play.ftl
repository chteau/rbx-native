# Play: client updates and start steps
play-client-updated = { $name } wurde auf den neuesten Build aktualisiert.
play-client-update-failed = { $name } konnte nicht aktualisiert werden ({ $why }), daher nutzt dieser Test den installierten Build.
play-real-client = Altes Spielen (Sober / Roséline)
play-local-offline = Sie sind offline, daher nutzt Spielen Local Run, direkt hier im Editor.
play-local-signed-out = Sie sind nicht bei Roblox angemeldet, daher nutzt Spielen Local Run, direkt hier im Editor.
play-local-no-client = Der Roblox-Client ist nicht installiert, daher nutzt Spielen Local Run, direkt hier im Editor.
play-local-network-lost = Roblox ist nicht mehr erreichbar, daher läuft dieser Test in Local Run.
play-step-sandbox = Sandbox wird eingerichtet…
play-sandbox-made = Für „Spielen“ wurde eine private Sandbox erstellt: ein Erlebnis namens „{ $name }“ in Ihrem Konto. Sie können das unter { $setting } ändern.
play-step-checking = Roblox wird gesucht…
play-fail-no-sandbox = kein Sandbox-Ort ausgewählt.
play-fail-channel = der lokale Kanal konnte nicht gestartet werden: { $err }.
play-step-closing = Roblox wird geschlossen…
play-fail-close = Roblox konnte nicht geschlossen werden: { $err }.
play-step-tunnel-open = Tunnel wird geöffnet…
play-fail-cloudflared = das mitgelieferte cloudflared konnte nicht entpackt werden: { $err }
play-step-tunnel-wait = Warten auf den Tunnel…
play-fail-tunnel-timeout = der Tunnel hat nicht innerhalb von 60 Sekunden geantwortet.
play-step-preparing = Ort wird vorbereitet…
play-step-publishing = Veröffentlichen in der Sandbox…
play-fail-publish = Veröffentlichen in der Sandbox fehlgeschlagen: { $err }
play-restart-failed = Alte Testserver konnten nicht neu gestartet werden ({ $err }), daher landet Spielen vielleicht auf einem veralteten Server.
play-rename-scope = Ihr Konto kann diesen Place nicht bearbeiten.
play-rename-failed = Die Sandbox konnte nicht in „{ $name }“ umbenannt werden ({ $err }). { $why }
play-step-starting = Roblox wird gestartet…
play-fail-start = Roblox konnte nicht gestartet werden: { $err }.
play-step-embedding = Roblox-Fenster wird eingebettet…
play-embed-no-keyboard = { $err } Wenn Sie ins Spiel klicken, erhält es möglicherweise keine Tastatureingaben.
play-embed-own-window = { $err } Roblox bleibt in einem eigenen Fenster.
play-sober-update-pending = wartet auf ein Update für den neuesten Roblox-Build
play-client-switch = { $from } kann gerade keinen Spielen beitreten ({ $why }). Dieser Test wird stattdessen in { $next } geöffnet.

# Running session
play-teleporting = Teleport: Wir folgen Ihnen zum nächsten Server.
play-followed = Ihnen auf den neuen Server gefolgt.
play-join-copied = Beitrittslink für diesen Server kopiert: { $uri }
play-join-none = Es läuft noch kein Play-Server, zu dem Sie einladen können.
play-script-only-in-game = { $path } existiert nur im laufenden Spiel, daher kann der Quellcode nicht angezeigt werden.

# Dialogs
play-sandbox-dialog-title = Private Sandbox für „Spielen“ erstellt
play-sandbox-dialog-body = Es ist ein Erlebnis namens „{ $name }“ in Ihrem Konto. Sie können das in den Einstellungen ändern.
play-sandbox-dialog-open = Einstellung öffnen
play-ok = OK
play-running-title = Roblox läuft bereits
play-running-body = „Spielen“ schließt es und startet Ihren Test.
play-cancel = Abbrechen
play-close-and-play = Schließen und spielen

# Client options
play-desktop-menus-touch = { $client } führt den Desktop-Client von Roblox aus, daher bleiben die Roblox-Menüs Desktop-Menüs. Ihre Skripte sehen weiterhin ein Touch-Gerät.
play-desktop-menus-console = { $client } führt den Desktop-Client von Roblox aus, daher bleiben die Roblox-Menüs Desktop-Menüs. Ihre Skripte sehen weiterhin eine Konsole.
play-flatpak-options = Der Flatpak-Build öffnet Sober über das Desktop-Portal, daher erreichen das simulierte Gerät und der Controller-Emulator diesen Test nicht. Der GitHub-Build von rbx-native bietet beides.

# Network Simulator
play-network-off = Aus
play-network-custom = Eigene
play-network-name-empty = Geben Sie der Voreinstellung einen Namen.
play-network-name-reserved = Namen integrierter Voreinstellungen und „Eigene“ sind reserviert.
play-network-next-play = Gilt ab dem nächsten „Spielen“: Dieser Test wurde ohne Simulation gestartet.
play-network-menu-off = Aus (keine Simulation)
play-network-flatpak = Nicht im Flatpak-Build: Die Netzwerksimulation benötigt flatpak, unshare und slirp4netns des Hosts. Der GitHub-Build von rbx-native bietet sie.

# Network simulation presets (Studio’s names)
play-network-preset-fiber = Ideale Glasfaser
play-network-preset-broadband = Kabel-Breitband
play-network-preset-wifi = Heim-WLAN
play-network-preset-4g = Standard-Mobilfunk (4G/LTE)
play-network-preset-3g = Schlechte Verbindung (3G)
