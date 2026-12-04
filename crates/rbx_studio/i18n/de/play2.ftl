# Test ribbon › Network tile and popover
play2-net-footnote = Formt den UDP-Spielverkehr des Roblox-Clients, sodass das Spiel selbst laggt. Downloads (TCP) und die Live-Ansicht dieses Editors werden nicht verlangsamt.
play2-net-footnote-windivert = Verwendet das mitgelieferte WinDivert.
play2-net-footnote-sober = Benötigt Sober oder Roséline.
play2-net-footnote-first-windows = Das erste geformte Spielen in diesem Fenster fragt nach Administratorgenehmigung.
play2-net-footnote-first-macos = Das erste geformte Spielen installiert ein kleines Root-Hilfsprogramm (pf und dummynet benötigen Root) und fragt einmal nach Ihrem Passwort.
play2-net-latency = Latenz
play2-net-jitter = Jitter
play2-net-loss = Paketverlust (max. 0.5)
play2-net-tile = Netzwerk
play2-net-tooltip = Netzwerksimulation: { $name }
play2-net-tooltip-needs = Netzwerksimulation: { $name } ({ $needs })
play2-net-delete = Löschen
play2-net-reset = Zurücksetzen
play2-net-save = Speichern
play2-net-apply = Anwenden
play2-net-replace-apply = Ersetzen & Anwenden
play2-net-save-apply = Speichern & Anwenden
play2-net-title = Netzwerksimulation
play2-net-preset = Vorlage
play2-net-inbound = Eingehend
play2-net-inbound-hint = Server → Client
play2-net-outbound = Ausgehend
play2-net-outbound-hint = Client → Server

# Network shaper
play2-shaper-change-failed = Netzwerksimulation konnte nicht geändert werden: { $error }.
play2-shaper-off = Netzwerksimulation ist für diesen Test aus: { $reason }.
play2-shaper-flatpak = der Flatpak-Build kann Sober nicht in einem geformten Netzwerk-Namespace starten (dafür sind flatpak, unshare und slirp4netns des Hosts nötig); der GitHub-Build von rbx-native kann das
play2-shaper-no-client = dafür ist der Client Sober oder Roséline (flatpak) nötig, und keiner wurde gefunden
play2-shaper-unpack-failed = slirp4netns konnte nicht entpackt werden ({ $err })
play2-shaper-notice = Netzwerksimulation: { $notice }.
play2-shaper-not-supported = hier nicht unterstützt
play2-shaper-unsupported = nicht auf dieser Plattform: Es gibt dafür keinen Paketformer
play2-net-needs-first-windows = das erste geformte Spielen in diesem Fenster fragt nach Administratorgenehmigung
play2-net-needs-first-macos = das erste geformte Spielen installiert ein kleines Root-Hilfsprogramm (pf und dummynet benötigen Root) und fragt einmal nach Ihrem Passwort
play2-net-needs-shipped = verwendet die neben dem Editor mitgelieferten WinDivert.dll und WinDivert64.sys
play2-net-needs-both = { $shipped }; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } läuft in diesem Test ohne Haltepunkte: Es konnte nicht zum Debuggen vorbereitet werden ({ $err }).
play2-warn-purchases = { $name } ruft MarketplaceService auf, konnte aber nicht für Testkäufe vorbereitet werden ({ $err }); die Käufe werden in diesem Test nicht simuliert.
play2-warn-prints = { $name } konnte nicht darauf vorbereitet werden, Tabellen als Baum auszugeben ({ $err }); ausgegebene Tabellen erscheinen in diesem Test als reiner Text.
play2-warn-marks = { $name } konnte nicht für Spieltest-Markierungen vorbereitet werden ({ $err }); seine rbxnative.mark-Aufrufe werden in diesem Test übersprungen.
play2-warn-touches = { $name } verwendet UserInputService, konnte aber nicht für simulierte Berührungen vorbereitet werden ({ $err }); auf einem simulierten Touch-Gerät sieht es in diesem Test die Maus.
play2-no-instances = Der Ort hat keine Instanzen, es gibt also nichts zu spielen.
play2-preflight-too-large = Der Ort ist { $size } MB groß; Roblox akzeptiert über Open Cloud höchstens { $max } MB.
play2-preflight-incomplete-one = { $n } { $class }-Instanz wird über Open Cloud möglicherweise unvollständig veröffentlicht.
play2-preflight-incomplete-other = { $n } { $class }-Instanzen werden über Open Cloud möglicherweise unvollständig veröffentlicht.

# Play session: Output rows
play2-connected = Mit dem Server verbunden (Ortsversion { $version }).
play2-disabled-http = HTTP-Anfragen sind im Spiel deaktiviert, und die Sonde funktioniert ohne sie nicht.
play2-disabled-loadstring = loadstring ist im Spiel deaktiviert, und die Sonde funktioniert ohne es nicht.
play2-disabled-both = HTTP-Anfragen und loadstring sind im Spiel deaktiviert, und die Sonde funktioniert ohne sie nicht.
play2-stopped = Spielen gestoppt.
play2-ended-client = Spielen beendet: Roblox wurde geschlossen.
play2-ended-window = Spielen beendet: Das Roblox-Fenster wurde geschlossen.
play2-ended-left = Spielen beendet: Sie haben das Spiel verlassen.
play2-ended-server = Spielen beendet: Der Server wurde heruntergefahren.
play2-failed-update-pending = Spielen fehlgeschlagen: Sober kann derzeit keinen Spielen beitreten. Es wartet auf ein Update für den neuesten Roblox-Build. Installieren Sie Roséline (net.buwryy.Roseline), dann nutzt Spielen es, solange Sober ausfällt.
play2-failed-unavailable = Spielen fehlgeschlagen: Sober kann derzeit keinen Spielen beitreten ({ $why }). Installieren Sie Roséline (net.buwryy.Roseline), dann nutzt Spielen es, solange Sober ausfällt.
play2-failed-closed-early = Spielen fehlgeschlagen: Roblox wurde geschlossen, bevor sich das Spiel geöffnet hat.
play2-failed = Spielen fehlgeschlagen: { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } fps
play2-stats-ping-short = { $value } ms Ping
play2-stats-player-count-one = { $n } Spieler
play2-stats-player-count-other = { $n } Spieler
play2-stats-memory-short = { $value } MB
play2-stats-entry = { $label }: { $value }
play2-unit-megabytes = MB
play2-unit-kilobytes-per-second = KB/s
play2-stats-frame-rate = Bildrate
play2-stats-physics-rate = Physikrate
play2-stats-frame-time = Framezeit
play2-stats-ping = Ping
play2-stats-memory = Speicher
play2-stats-sent = Gesendet
play2-stats-received = Empfangen
play2-stats-instances = Instanzen: { $count }
play2-stats-players = Spieler: { $count }

# 3D view veil (macOS)
play2-veil-title = Eine Roblox-Spielsitzung ist aktiv
play2-veil-text = macOS kann das Spiel nicht in dieser Ansicht zeigen, daher läuft es in der Roblox-App. Drücken Sie F8 im Spiel für das RbxNative-Panel: Ausgabe, Statistiken und Debugger.
play2-veil-stop = Stoppen
play2-veil-show = Roblox zeigen
play2-veil-not-running = Roblox läuft nicht mehr.
play2-net-footnote-local = Formt den Verkehr zwischen dem Server von Local Run und seinen Spielern, sodass das Spiel selbst laggt. Die eigenen Downloads dieses Editors werden nicht verlangsamt.
