# Recording file errors
playtests-file-truncated = abgeschnittene Datei
playtests-file-bad-utf8 = ungültiger UTF-8-Text
playtests-file-bad-magic = keine Aufzeichnung (falsche Magic-Bytes)
playtests-file-newer-version = Aufzeichnungsversion { $version } ist neuer als unterstützt
playtests-file-unknown-tag = unbekanntes Ereignis-Tag { $tag }

# Bug report
playtests-report-more-one = …und { $n } weiterer
playtests-report-more-other = …und { $n } weitere
playtests-report-player = Spieler { $user }
playtests-report-title = Spieltest: { $name }
playtests-players-one = { $n } Spieler
playtests-players-other = { $n } Spieler
playtests-deaths-one = { $n } Tod
playtests-deaths-other = { $n } Tode
playtests-report-errors = Fehler und Warnungen
playtests-report-error = Fehler: { $message }
playtests-report-warning = Warnung: { $message }
playtests-deaths = Tode
playtests-report-markers = Markierungen

# Repro files
playtests-size-bytes = { $size } B
playtests-size-kilobytes = { $size } KB
playtests-size-megabytes = { $size } MB
playtests-repro-no-entry = sie enthält kein { $name }
playtests-repro-entry-too-big = ihr { $name } ist zu groß zum Lesen
playtests-repro-entry-damaged = ihr { $name } ist beschädigt ({ $error })
playtests-repro-not-zip = es ist keine Repro-Datei (kein ZIP-Archiv)
playtests-repro-no-manifest = es ist keine Repro-Datei (kein repro.json enthalten)
playtests-repro-manifest-unreadable = ihr repro.json kann nicht gelesen werden ({ $error })
playtests-repro-other-format = es ist keine Repro-Datei (repro.json nennt ein anderes Format)
playtests-repro-newer = sie wurde mit einem neueren RbxNative erstellt ({ $editor }, Repro-Format { $format }); dieses, { $running }, liest bis Format { $supported }. Aktualisieren Sie RbxNative, um sie zu öffnen
playtests-repro-unknown-version = unbekannte Version
playtests-repro-manifest-incomplete = ihr repro.json ist unvollständig ({ $error })
playtests-repro-unknown-kind = sie enthält eine Aufzeichnung der Art { $kind }, die dieses RbxNative ({ $running }) nicht abspielen kann
playtests-repro-recording-unreadable = ihre Aufzeichnung kann nicht gelesen werden: { $error }
playtests-repro-place-damaged = ihr Ort ist beschädigt (er passt nicht zum Hash, mit dem er gespeichert wurde)
playtests-repro-made-newer = Erstellt mit RbxNative { $made }, neuer als dieses ({ $running }): Alles Aufgezeichnete, das diese Version nicht kennt, fehlt in der Wiedergabe.
playtests-repro-made-other = Erstellt mit RbxNative { $made }; dies ist { $running }.
playtests-repro-local-differs = Dieses Repro enthält seinen Ort nicht und wird daher über Ihrer Kopie von Ort { $id } ({ $path }) abgespielt, die nicht dieselbe Datei wie die aufgezeichnete ist: Sie wurde seitdem gespeichert oder liegt in einem anderen Format vor, daher passt eventuell nicht alles zusammen.
playtests-repro-missing-place = Dieses Repro enthält seinen Ort nicht, und Ort { $id } ist nicht auf diesem Computer, daher wird es über einer leeren Baseplate abgespielt. Öffnen Sie zuerst { $name } über „Start“, um es über dem echten Ort abzuspielen.
playtests-repro-missing-own-place = Dieses Repro enthält seinen Ort nicht, und sein Ort ist nicht auf diesem Computer, daher wird es über einer leeren Baseplate abgespielt. Öffnen Sie zuerst { $name } über „Start“, um es über dem echten Ort abzuspielen.

# Session
playtests-no-config-folder = kein Konfigurationsordner zum Aufbewahren vorhanden
playtests-recorded = { $duration } mit { $players } und { $deaths } aufgezeichnet; im Dock „Spieltests“ abspielbar.
playtests-save-failed = Spieltest-Aufzeichnung konnte nicht gespeichert werden: { $error }
playtests-rename-failed = Aufzeichnung konnte nicht umbenannt werden: { $error }
playtests-delete-failed = Aufzeichnung konnte nicht gelöscht werden: { $error }

# Dock
playtests-empty = Für diesen Ort ist noch nichts aufgezeichnet. Jede Spielsitzung zeichnet hier Position, Kamera, Tode, Chat und Fehler jedes Spielers auf, zur Wiedergabe über der 3D-Ansicht. Spielskripte können auch Momente markieren, abgesichert, damit ein veröffentlichtes Spiel dies überspringt: { $code }
playtests-off = Aus
playtests-heat-presence = Präsenz
playtests-heat-stuck = Festhängen
playtests-options = Optionen für das Dock „Spieltests“
playtests-pause = Pause
playtests-play = Abspielen
playtests-speed = Tempo
playtests-heat = Heatmap
playtests-record = Aufnehmen
playtests-delete = Löschen
playtests-unreadable = { $file } kann nicht gelesen werden: { $error }
playtests-rename = Umbenennen
playtests-export = Repro exportieren…
playtests-export-hint = { $name } als eine .rbxrepro-Datei speichern, um sie an einen Fehlerbericht anzuhängen
playtests-copy-report = Fehlerbericht kopieren
playtests-copy-report-hint = Eine Markdown-Zusammenfassung kopieren: Zeit, Spieler, Tode, Fehler, Markierungen
playtests-more = Mehr
