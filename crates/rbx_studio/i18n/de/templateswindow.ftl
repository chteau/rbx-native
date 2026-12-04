# Script Templates window
templateswindow-title = Skriptvorlagen
templateswindow-filter = Filtern
templateswindow-output-error = Skriptvorlagen: { $error }

# List
templateswindow-default-starter = Standardvorlage
templateswindow-skipped = Übersprungen
templateswindow-new = Neu
templateswindow-open-folder = Vorlagenordner öffnen
templateswindow-import-files = .luau-Dateien importieren
templateswindow-import-files-dialog = .luau-Dateien importieren…
templateswindow-tag-yours = Eigene
templateswindow-tag-built-in = Integriert

# Actions and notices
templateswindow-delete-failed = Löschen nicht möglich: { $error }
templateswindow-copy-suffix = Kopie
templateswindow-duplicate-failed = Duplizieren nicht möglich: { $error }
templateswindow-name-taken = Eine { $class }-Vorlage namens { $name } ist bereits vorhanden.
templateswindow-import-prompt = Importieren
templateswindow-no-file-picker = Auf diesem System konnte keine Dateiauswahl geöffnet werden.
templateswindow-import-stopped = Import abgebrochen: { $error }
templateswindow-import-added-one = { $n } Vorlage importiert
templateswindow-import-added-other = { $n } Vorlagen importiert
templateswindow-import-ignored-one = { $n } Datei ignoriert, die nicht .luau ist
templateswindow-import-ignored-other = { $n } Dateien ignoriert, die nicht .luau sind
templateswindow-import-refused = { $file } übersprungen ({ $why })
templateswindow-refused-not-utf8 = kein UTF-8-Text
templateswindow-refused-too-large = über 256 KiB
templateswindow-refused-unreadable = nicht lesbar

# Dialogs
templateswindow-no-templates = Noch keine Vorlagen
templateswindow-delete-heading = „{ $name }“ löschen?
templateswindow-delete-template-body = Sie verschwindet sofort aus dem Menü „Bearbeiten“ und dem Skriptmenü im Menüband. Bereits daraus erstellte Skripte, in jedem Ort, bleiben unverändert.
templateswindow-delete-skipped-body = RbxNative verwendet diese Datei nicht als Vorlage, daher ändert sich kein Menü.
templateswindow-delete-permanent = Dies kann nicht rückgängig gemacht werden.
templateswindow-cancel = Abbrechen
templateswindow-delete = Löschen
templateswindow-new-template = Neue Vorlage
templateswindow-name = Name
templateswindow-class = Klasse
templateswindow-start-from = Beginnen mit
templateswindow-start-empty = Leer
templateswindow-start-empty-sub = Eine leere Datei
templateswindow-start-starter = Die integrierte { $class }-Startvorlage
templateswindow-start-copy = Kopie einer anderen Vorlage
templateswindow-start-copy-sub = Aus der Liste wählen
templateswindow-new-hint = Öffnet sich im Editor, bereit zum Tippen.
templateswindow-create = Erstellen

# Empty state
templateswindow-empty-title = Noch keine eigenen Vorlagen
templateswindow-empty-body = Jedes neue Skript beginnt mit einer integrierten Startvorlage. Fügen Sie eigene hinzu, um ein Gegner-KI-Modul, eine animierte Tür oder ein Kamerawackeln mit einem Klick zu erhalten – über das Menü „Bearbeiten“ und die Skript-Kachel im Menüband.

# Editor pane
templateswindow-rename = Umbenennen
templateswindow-duplicate-as-new = Als neu duplizieren
templateswindow-reset = Auf Standard zurücksetzen
templateswindow-duplicate = Duplizieren
templateswindow-built-in-path = Integriert · wird als { $class }/Default.luau gespeichert
templateswindow-move-failed = Verschieben nach { $class } nicht möglich.
templateswindow-too-large-lead = Über dem Limit von 256 KiB.
templateswindow-too-large-body = Ihre zuletzt gespeicherte Version wird weiter verwendet. Kürzen Sie diese, um sie zu speichern, oder legen Sie die Daten stattdessen in einem ModuleScript ab.
templateswindow-yours-lead = Ihre Version der Startvorlage.
templateswindow-yours-body = Jedes neue { $class } beginnt so. „Auf Standard zurücksetzen“ löscht { $file } und stellt die integrierte Vorlage wieder her.
templateswindow-starter-lead = Integrierte Startvorlage.
templateswindow-starter-body = Jedes neue { $class } beginnt so. Bearbeiten Sie sie, und RbxNative speichert Ihre Version als { $file }, die die integrierte ersetzt.

# Skipped file pane
templateswindow-not-used = Nicht als Vorlage verwendet.
templateswindow-reason-too-large = Die Datei ist { $size } groß; eine Vorlage darf höchstens 256 KiB groß sein, damit nie eine versehentlich generierte Datei in der Source eines Skripts landet.
templateswindow-reason-not-utf8 = Die Datei ist kein UTF-8-Text und kann daher nicht als Luau-Quellcode gelesen werden. Speichern Sie sie als UTF-8, um sie zu verwenden.
templateswindow-reason-unreadable = RbxNative konnte sie nicht lesen. Prüfen Sie, ob die Datei Ihnen gehört und lesbar ist.
templateswindow-where = Speicherort
templateswindow-show-in-folder = Im Ordner anzeigen
templateswindow-open-elsewhere = In anderem Editor öffnen
templateswindow-delete-file = Datei löschen

# Status line and menu preview
templateswindow-size-bytes = { $n } B
templateswindow-size-kib = { $n } KiB
templateswindow-size-of-limit = { $size } von { $max } KiB
templateswindow-status-built-in = Integriert, noch nichts auf dem Datenträger
templateswindow-status-saved = Gespeichert
templateswindow-status-saving = Speichern…
templateswindow-status-not-saved = Nicht gespeichert
templateswindow-status-failed = Nicht gespeichert: { $error }
templateswindow-shows-up-as = ERSCHEINT ALS
templateswindow-menu-model = Modell › { $name } einfügen ({ $class })
templateswindow-menu-script = Skript ▾ › { $name } ({ $class })
