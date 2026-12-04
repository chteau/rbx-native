# Data Stores › Bestätigungsdialog: gemeinsame Wendungen
datastores3-in-store = { $store } (Scope { $scope })
datastores3-universe-unnamed = Universum { $id }
datastores3-of-named = { $name } (Universum { $id })
datastores3-of-unnamed = Universum { $id }
# Beschriftungen der Detailzeilen
datastores3-label-experience = Erlebnis
datastores3-label-scope = Scope
datastores3-label-key = Schlüssel
datastores3-label-store = Data Store
datastores3-label-ordered-store = Ordered Data Store
datastores3-label-map = Sortierte Map
datastores3-label-queue = Warteschlange
datastores3-label-value = Wert
datastores3-label-expires = Läuft ab nach
# Werte der Detailzeilen
datastores3-entry-value = { $size }, { $users }, { $attributes }
datastores3-user-ids-one = { $n } UserId
datastores3-user-ids-other = { $n } UserIds
datastores3-attributes-one = { $n } Attribut
datastores3-attributes-other = { $n } Attribute
datastores3-version-from = Version von { $when }
datastores3-seconds-short = { $seconds } s
datastores3-add-value = { $size }, Priorität { $priority }, läuft ab nach { $seconds } s
datastores3-read-value-one = { $n } Element, { $seconds } s verborgen
datastores3-read-value-other = { $n } Elemente, { $seconds } s verborgen
# Schaltflächen
datastores3-create = Erstellen
datastores3-save = Speichern
datastores3-delete = Löschen
datastores3-increment = Erhöhen
datastores3-rollback = Zurücksetzen
datastores3-add = Hinzufügen
datastores3-read = Lesen
datastores3-discard = Verwerfen
# Titel
datastores3-create-title = „{ $key }“ erstellen?
datastores3-save-title = „{ $key }“ speichern?
datastores3-delete-title = „{ $key }“ löschen?
datastores3-increment-title = „{ $key }“ um { $amount } erhöhen?
datastores3-rollback-title = „{ $key }“ zurücksetzen?
datastores3-add-title = Element zu „{ $queue }“ hinzufügen?
datastores3-read-title-one = { $n } Element aus „{ $queue }“ lesen?
datastores3-read-title-other = { $n } Elemente aus „{ $queue }“ lesen?
datastores3-discard-title-one = { $n } Element der Warteschlange verwerfen?
datastores3-discard-title-other = { $n } Elemente der Warteschlange verwerfen?
# Texte
datastores3-create-entry-body = Fügt „{ $key }“ zu { $store } von { $of } hinzu.
datastores3-save-entry-body = Überschreibt „{ $key }“ in { $store } von { $of }.
datastores3-delete-entry-body = Entfernt „{ $key }“ aus { $store } von { $of }. Roblox bewahrt die Versionen 30 Tage lang auf.
datastores3-increment-body = Addiert { $amount } zu „{ $key }“ in { $store } von { $of }.
datastores3-rollback-body = In { $store } von { $of }. Wert, UserIds und Attribute von { $when } werden als neue Version geschrieben; nichts geht verloren.
datastores3-save-ordered-body = Setzt „{ $key }“ auf { $value } in { $store } von { $of }.
datastores3-delete-ordered-body = Entfernt „{ $key }“ aus { $store } von { $of }.
datastores3-save-map-body = Schreibt „{ $key }“ in die sortierte Map „{ $map }“ von { $of }.
datastores3-delete-map-body = Entfernt „{ $key }“ aus der sortierten Map „{ $map }“ von { $of }.
datastores3-add-body = Hängt ein Element an die Warteschlange „{ $queue }“ von { $of } an.
datastores3-read-body = Das Lesen verbirgt die Elemente in { $of } für { $seconds } Sekunden vor Spielservern. Wenn Sie sie nicht verwerfen, erscheinen sie danach wieder.
datastores3-discard-body = Entfernt die gerade gelesenen Elemente dauerhaft aus der Warteschlange „{ $queue }“ von { $of }.
