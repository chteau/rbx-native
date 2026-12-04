# Places bar
game-bar-places = ORTE
game-find = Im Spiel suchen
game-sync = Geteilte syncen
game-save-all = Alle speichern
game-publish-all = Alle veröffentlichen
game-bar-switch-tooltip = Zu diesem Ort wechseln
game-bar-unopened-tooltip = Noch nicht geöffnet: Beim Wechseln wird die Ortsdatei gelesen

# Counted nouns
game-scripts-one = { $n } Skript
game-scripts-other = { $n } Skripte
game-places-one = { $n } Ort
game-places-other = { $n } Orte
game-lines-one = { $n } Zeile
game-lines-other = { $n } Zeilen
game-instances-one = { $n } Instanz
game-instances-other = { $n } Instanzen

# Find in Game
game-find-window-title = Im Spiel suchen — { $name }
game-find-placeholder = In allen Skripten suchen
game-replace-placeholder = Ersetzen durch
game-find-search-failed = Durchsuchen nicht möglich: { $failures }
game-find-replaced = Ersetzt in { $scripts } in { $places }. Ctrl+Z in einem Ort macht dessen Anteil rückgängig.
game-find-replaced-failed = { $done } Öffnen nicht möglich: { $failures }
game-window-gone = Das Spielfenster ist nicht mehr vorhanden.
game-find-hint = Durchsucht die Source jedes Skripts in jedem Ort des Spiels. Groß-/Kleinschreibung wird nicht beachtet.
game-find-no-matches = Keine Treffer.
game-find-matching-lines-one = { $n } passende Zeile
game-find-matching-lines-other = { $n } passende Zeilen
game-find-summary = { $lines } in { $scripts } in { $places }
game-find-summary-cut = { $lines } in { $scripts } in { $places } (Liste gekürzt)
game-replace-all = Alle ersetzen
game-read-from-file = · nicht geöffnet, aus Datei gelesen

# Game files
game-manifest-read-failed = { $path } konnte nicht gelesen werden: { $err }
game-manifest-invalid = { $path } ist keine gültige Spieldatei: { $err }
game-manifest-no-places = { $path } enthält keine Orte
game-manifest-encode-failed = { $path } konnte nicht kodiert werden: { $err }

# Open Game
game-open-prompt = Spiel öffnen
game-open-no-dialog = Spiel öffnen: kein Dateidialog: { $err }
game-open-error = Spiel öffnen: { $err }
game-open-not-place = { $path } ist weder eine Ortsdatei noch ein .{ $extension }-Manifest
game-open-pick-more = wählen Sie ein .rbxgame-Manifest oder zwei oder mehr Ortsdateien

# Save All / Publish All
game-save-not-opened = Nicht geöffnet, nichts zu speichern
game-save-no-changes = Keine ungespeicherten Änderungen
game-save-failed = Nicht gespeichert; der Grund steht in der Ausgabe dieses Orts
game-save-done = In { $file } gespeichert
game-publish-to-place = In Ort { $id } veröffentlichen
game-publish-not-linked = Mit keinem Roblox-Ort verknüpft
game-publish-read-failed = { $path } konnte nicht gelesen werden: { $err }
game-cancel = Abbrechen
game-publish = Veröffentlichen
game-publish-places-one = { $n } Ort veröffentlichen
game-publish-places-other = { $n } Orte veröffentlichen
game-close = Schließen
game-publish-confirm = Jeder mit Roblox verknüpfte Ort von { $name } wird als neue veröffentlichte Version hochgeladen, wie es Veröffentlichen bei Roblox für einen Ort tut.
game-uploading = Wird hochgeladen…

# Sync Shared
game-shared-instance-gone = die Instanz ist nicht mehr vorhanden
game-sync-window-title = Geteilte syncen — { $name }
game-sync-read-failed = Lesen nicht möglich: { $failures }
game-sync-updated-one = { $label }: { $n } aktualisiert
game-sync-updated-other = { $label }: { $n } aktualisiert
game-sync-open-failed = { $label }: Öffnen nicht möglich ({ $err })
game-sync-nothing = Nichts anzuwenden.
game-sync-applied = Angewendet. { $report }. Ctrl+Z in einem Ort macht dessen Anteil rückgängig.
game-mark-nothing = Als geteilt markieren: Wählen Sie ein Model, einen Folder oder ein ModuleScript, das noch nicht geteilt ist.
game-mark-done = { $instances } als geteilt markiert (Attribut { $attribute }). Geteilte syncen kopiert sie in jeden Ort mit derselben ID.
game-sync-no-assets = { $place } enthält keine geteilten Assets. Wählen Sie ein Model, einen Folder oder ein ModuleScript und nutzen Sie Modell › Als geteilt markieren; kopieren Sie es in die anderen Orte, und Geteilte syncen hält jede Kopie auf diesem Stand.
game-sync-from = Aus { $place }: { $assets }. Jeder Ort unten mit demselben Asset erhält diese Version.
game-refresh = Aktualisieren
game-apply = Anwenden
game-apply-places-one = Auf { $n } Ort anwenden
game-apply-places-other = Auf { $n } Orte anwenden
game-sync-holds-none = Enthält keines dieser Assets
game-sync-differ-one = { $changed } von { $n } Asset abweichend
game-sync-differ-other = { $changed } von { $n } Assets abweichend
game-sync-up-to-date = Aktuell
game-sync-identical = identisch
game-sync-view-diff = Diff ansehen

# Game window
game-no-such-place = Ort nicht vorhanden
game-activate-failed = Öffnen nicht möglich: { $err }
game-leave-open-failed = Öffnen: { $err }
game-leave-new-failed = Neu: { $err }
game-single-place = Dies ist ein einzelner Ort. Im Spiel suchen, Geteilte syncen, Alle speichern und Alle veröffentlichen funktionieren in einem Spielfenster: Datei › Spiel öffnen…
