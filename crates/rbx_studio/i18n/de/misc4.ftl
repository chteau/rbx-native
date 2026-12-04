# Script templates › names and files
misc4-name-empty = Namen dürfen nicht leer sein.
misc4-name-forbidden = Namen dürfen / \ : * ? " < > | nicht enthalten
misc4-name-dot = Namen dürfen nicht mit einem Punkt beginnen oder enden.
misc4-name-too-long = Namen dürfen nicht länger als { $max } Zeichen sein.
misc4-name-reserved = „Default“ ist für die Startvorlage reserviert.
misc4-name-taken = Eine { $class }-Vorlage namens { $name } existiert bereits. Namen dürfen sich innerhalb einer Klasse nicht wiederholen.
misc4-template-too-large = Vorlagen dürfen nicht größer als 256 KiB sein.
misc4-template-no-folder = Es gibt keinen Konfigurationsordner für Vorlagen.

# Sequence graph window
misc4-sequence-time = Zeit
misc4-sequence-value = Wert
misc4-sequence-envelope = Hüllkurve
misc4-sequence-color = Farbe
misc4-sequence-delete-stop = Stopp löschen
misc4-reset = Zurücksetzen

# Editor window
misc4-assets-offline = { $count } Asset(s) sind nicht im Cache und können offline nicht abgerufen werden. { $reason }.
misc4-search = Suchen
misc4-search-wally = Wally durchsuchen
misc4-layout-name-placeholder = Neuer Layoutname
misc4-rig-user-placeholder = UserId, z. B. 156
misc4-icon-pack-load-failed = Symbolpaket { $name } konnte nicht geladen werden
misc4-icon-pack-save-failed = Symbolpaket konnte nicht gemerkt werden: { $error }
misc4-settings-save-failed = Einstellungen konnten nicht gespeichert werden: { $error }

# Properties › Attributes and Tags
misc4-attributes = Attribute
misc4-attribute-rename = Attribut umbenennen
misc4-attribute-remove = Attribut entfernen
misc4-attribute-new = Neues Attribut
misc4-attribute-add = Attribut hinzufügen
misc4-tags = Tags
misc4-tag-remove = Tag entfernen
misc4-tag-new = Neuer Tag
misc4-tag-add = Tag hinzufügen

# Bytecode dock
misc4-bytecode-options = Optionen des Bytecode-Docks
misc4-bytecode-lines-one = { $n } Zeile
misc4-bytecode-lines-other = { $n } Zeilen
misc4-bytecode-error = Fehler
misc4-bytecode-compiling = Kompilieren…
misc4-bytecode-view-remarks = Hinweise
misc4-bytecode-view-assembly = Assembly
misc4-bytecode-view-ir-assembly = IR + Assembly
misc4-bytecode-copy-hint = Gesamtes Listing kopieren
misc4-copy = Kopieren
misc4-bytecode-optimize = Optimieren
misc4-bytecode-optimize-none = Keine Optimierung
misc4-bytecode-optimize-default = Standard: Konstantenfaltung und schnelle Aufrufe, weiterhin leicht zu debuggen
misc4-bytecode-optimize-full = Zusätzlich Inlining und Loop-Unrolling, wie in Live-Spielen
misc4-bytecode-debug = Debug
misc4-bytecode-debug-none = Keine Debug-Infos
misc4-bytecode-debug-lines = Zeileninfos und Funktionsnamen, genug für einen Traceback
misc4-bytecode-debug-full = Auch Namen lokaler Variablen und Upvalues, wie ein Debugger sie braucht
misc4-bytecode-roblox-hint = Wie Roblox kompilieren: Vector3.new wird zur Konstante gefaltet und der native Codegenerator kennt Roblox-Datentypen
misc4-bytecode-cold = Alle Funktionen
misc4-bytecode-cold-hint = Nativer Code für jede Funktion, auch für die, die der Codegenerator als nicht lohnend überspringen würde
misc4-bytecode-target = Ziel
misc4-bytecode-target-host = Dieser Rechner
misc4-bytecode-target-a64-plain = ARM64 (ohne Erweiterungen)
misc4-bytecode-empty = Öffnen Sie ein Skript, um zu sehen, wozu Luau es kompiliert

# Title bar and document tabs
misc4-document-viewport = 3D-Ansicht
misc4-document-scripts = Skripteditor
misc4-document-ui-editor = UI-Editor
misc4-document-animation = Animationseditor
misc4-window-minimize = Minimieren
misc4-window-maximize = Maximieren
misc4-close = Schließen
misc4-offline = Offline
misc4-documents = Dokumente
misc4-document-add = Neuer Ort, Datei öffnen oder Editor erneut öffnen
misc4-document-close = { $name } schließen

# Close Place
misc4-new-failed = Neu: { $error }
misc4-open-failed = Öffnen: { $error }
misc4-close-title-restart = Änderungen an { $title } vor dem Neustart speichern?
misc4-close-title-open = Änderungen an { $title } speichern, bevor ein anderer Ort geöffnet wird?
misc4-close-title = Änderungen an { $title } speichern?
misc4-close-body-restart = RbxNative startet neu, um Beta-Funktionen anzuwenden. Nicht gespeicherte Änderungen gehen verloren.
misc4-close-body-open = Ihre Änderungen gehen verloren, wenn Sie einen anderen Ort öffnen, ohne sie zu speichern.
misc4-close-body = Ihre Änderungen gehen verloren, wenn Sie den Ort schließen, ohne sie zu speichern.
misc4-close-discard = Nicht speichern
misc4-cancel = Abbrechen
misc4-save = Speichern

# Live co-editing
misc4-coedit-needs-relay = Live-Co-Editing benötigt das gehostete Relay (Standard) oder einen Worker; dieser Ort nennt einen ntfy-Server, daher werden Änderungen nicht geteilt.
misc4-coedit-gap = Co-Editing: Das Relay hält einige Änderungen von vor Ihrem Beitritt nicht mehr. Öffnen Sie den Ort aus seinem letzten Speicherstand neu, um sie sicher zu haben.
misc4-coedit-note = Co-Editing: { $note }
