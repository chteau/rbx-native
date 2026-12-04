# Collaborators dock › notes
teampresence2-note = Präsenz funktioniert nur bei Mitwirkenden, deren Studio mit dem rbx-native-Präsenz-Plugin läuft.
teampresence2-studio-note = Zum ersten Mal in Studio? Es fragt nach ntfy.sh und 127.0.0.1: beides erlauben. Mit RbxNative auf demselben Computer war’s das. Von einem anderen Computer aus fragt es auch nach einer trycloudflare.com-Adresse, bei jedem Start neu.
# Connection status
teampresence2-status-hosting = Verbunden · Raum für Mitwirkende wird gehostet
teampresence2-status-waiting = Warten, bis Mitwirkende den Ort öffnen
teampresence2-status-off = Aus
teampresence2-status-no-place = Verknüpfen Sie diese Datei zuerst mit einem Roblox-Ort (Veröffentlichen)
teampresence2-status-no-secret = Dieser Ort ist noch nicht freigegeben. Geben Sie ihn frei, um einen Präsenzschlüssel darin abzulegen und den Raum zu öffnen.
teampresence2-status-no-user = Melden Sie sich bei Roblox an (Einstellungen > Konto), damit Mitwirkende wissen, wer Sie sind
teampresence2-status-connecting = Verbinden...
teampresence2-status-connected = Verbunden
teampresence2-status-refused = Abgelehnt: { $why }
teampresence2-status-reconnecting = Verbindung wird wiederhergestellt: { $why }
teampresence2-status-mock = Testraum
teampresence2-status-minted = { $status }. Dieser Ort hatte keinen Präsenzschlüssel, daher habe ich einen erstellt. Speichern Sie ihn bei Roblox (Datei > Speichern bei Roblox), damit Studio ihn erhält. Hat Studio den Ort bereits mit eigenem Schlüssel geöffnet, speichern Sie ihn stattdessen aus Studio, dann wird hier automatisch umgestellt.
# Paused tunnel
teampresence2-paused-rate-limited = Cloudflare begrenzt die Anfragen aus diesem Netzwerk
teampresence2-paused-now = Verbunden · Studio auf diesem Computer sieht Sie. Entfernte Mitwirkende pausiert: { $why }, neuer Versuch läuft
teampresence2-paused-later = Verbunden · Studio auf diesem Computer sieht Sie. Entfernte Mitwirkende pausiert: { $why }, neuer Versuch in { $left }
# Key conflict
teampresence2-conflict-studio = Studio hat diesen Ort mit einem anderen Präsenzschlüssel geöffnet, daher können Sie einander nicht sehen.
teampresence2-conflict-native = Ein anderes RbxNative hat diesen Ort mit einem anderen Präsenzschlüssel geöffnet, daher können Sie einander nicht sehen.
teampresence2-conflict-studio-reopen = Studio hat eine ältere Kopie: Schließen Sie den Ort in Studio und öffnen Sie ihn erneut von Roblox.
teampresence2-conflict-native-switches = Es wechselt von selbst zu dem bei Roblox gespeicherten Schlüssel.
teampresence2-conflict-studio-unreadable = Der bei Roblox gespeicherte Ort konnte nicht gelesen werden ({ $why }). Speichern Sie den Ort aus Studio (Datei > Speichern bei Roblox), öffnen Sie ihn dann hier erneut unter „Meine Spiele“ und wählen Sie „Veröffentlichte Version herunterladen“.
teampresence2-conflict-native-unreadable = Der bei Roblox gespeicherte Ort konnte nicht gelesen werden ({ $why }). Veröffentlichen Sie ihn auf einer Seite, öffnen Sie ihn dann auf der anderen erneut unter „Meine Spiele“ und wählen Sie „Veröffentlichte Version herunterladen“.
teampresence2-conflict-studio-save = Speichern Sie den Ort in Studio (Datei > Speichern bei Roblox), dann wird automatisch zum Schlüssel von Studio gewechselt.
teampresence2-conflict-native-publish = Veröffentlichen Sie den Ort von einer der beiden Seiten, dann wechselt die andere von selbst.
# Catch-up author summary
teampresence2-author-line = { $name }: { $edits } an { $properties } in { $instances }
teampresence2-edits-one = { $n } Änderung
teampresence2-edits-other = { $n } Änderungen
teampresence2-properties-one = { $n } Eigenschaft
teampresence2-properties-other = { $n } Eigenschaften
teampresence2-instances-one = { $n } Instanz
teampresence2-instances-other = { $n } Instanzen
# Collaborator row
teampresence2-selected = Ausgewählt: { $total }
teampresence2-selected-unresolved = Ausgewählt: { $total } ({ $unresolved } nicht in diesem Ort)
teampresence2-script-open = Hat { $path } geöffnet
teampresence2-last-edit = { $property } von { $path } -> { $value }
# Dock body
teampresence2-dock-options = Optionen für Mitwirkende
teampresence2-relay = Relay: { $url } ({ $kind })
teampresence2-share-presence = Meine Präsenz teilen
teampresence2-owner-setup = Einrichtung durch Besitzer, Änderungen werden im Ort gespeichert
teampresence2-relay-auto = Auto
teampresence2-share-place = Ort freigeben
teampresence2-advanced-open = Erweitert ▾
teampresence2-advanced-closed = Erweitert ▸
teampresence2-away-title = Während Ihrer Abwesenheit
teampresence2-dismiss = Schließen
teampresence2-away-changes-one = { $n } Änderung am Ort seit Ihrem letzten Besuch
teampresence2-away-changes-other = { $n } Änderungen am Ort seit Ihrem letzten Besuch
teampresence2-view-changes = Änderungen ansehen
teampresence2-values-not-shared = Bearbeitete Werte werden nicht geteilt; Details finden Sie im Ortsverlauf.
# Native Team Create
teampresence2-tc-joining = Team Create wird beigetreten…
teampresence2-tc-connected = In Team Create: Dies ist der Live-Ort.
teampresence2-tc-leave = Verlassen
teampresence2-tc-rejoin = Erneut beitreten
