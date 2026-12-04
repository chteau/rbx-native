# Recording file errors
playtests-file-truncated = truncated file
playtests-file-bad-utf8 = invalid UTF-8 text
playtests-file-bad-magic = not a recording (bad magic)
playtests-file-newer-version = recording version { $version } is newer than supported
playtests-file-unknown-tag = unknown event tag { $tag }

# Bug report
playtests-report-more-one = …and { $n } more
playtests-report-more-other = …and { $n } more
playtests-report-player = player { $user }
playtests-report-title = Playtest: { $name }
playtests-players-one = { $n } player
playtests-players-other = { $n } players
playtests-deaths-one = { $n } death
playtests-deaths-other = { $n } deaths
playtests-report-errors = Errors and warnings
playtests-report-error = Error: { $message }
playtests-report-warning = Warning: { $message }
playtests-deaths = Deaths
playtests-report-markers = Markers

# Repro files
playtests-size-bytes = { $size } B
playtests-size-kilobytes = { $size } KB
playtests-size-megabytes = { $size } MB
playtests-repro-no-entry = it has no { $name } inside
playtests-repro-entry-too-big = its { $name } is too big to read
playtests-repro-entry-damaged = its { $name } is damaged ({ $error })
playtests-repro-not-zip = it isn't a repro file (not a zip archive)
playtests-repro-no-manifest = it isn't a repro file (no repro.json inside)
playtests-repro-manifest-unreadable = its repro.json can't be read ({ $error })
playtests-repro-other-format = it isn't a repro file (repro.json names another format)
playtests-repro-newer = it was made by a newer RbxNative ({ $editor }, repro format { $format }); this one, { $running }, reads up to format { $supported }. Update RbxNative to open it
playtests-repro-unknown-version = unknown version
playtests-repro-manifest-incomplete = its repro.json is incomplete ({ $error })
playtests-repro-unknown-kind = it holds a { $kind } recording, which this RbxNative ({ $running }) can't replay
playtests-repro-recording-unreadable = its recording can't be read: { $error }
playtests-repro-place-damaged = its place is damaged (it doesn't match the hash it was saved with)
playtests-repro-made-newer = Made with RbxNative { $made }, newer than this one ({ $running }): anything it recorded that this version doesn't know is left out of the replay.
playtests-repro-made-other = Made with RbxNative { $made }; this is { $running }.
playtests-repro-local-differs = This repro doesn't carry its place, so it replays over your copy of place { $id } ({ $path }), which isn't the same file as the one recorded: it was saved since, or in another format, so things may not line up.
playtests-repro-missing-place = This repro doesn't carry its place, and place { $id } isn't on this computer, so it replays over an empty Baseplate. Open { $name } from Home first to replay it over the real place.
playtests-repro-missing-own-place = This repro doesn't carry its place, and its place isn't on this computer, so it replays over an empty Baseplate. Open { $name } from Home first to replay it over the real place.

# Session
playtests-no-config-folder = no config folder to keep it in
playtests-recorded = Recorded { $duration } with { $players } and { $deaths }; replay it in the Playtests dock.
playtests-save-failed = Could not save the playtest recording: { $error }
playtests-rename-failed = Could not rename the recording: { $error }
playtests-delete-failed = Could not delete the recording: { $error }

# Dock
playtests-empty = Nothing recorded for this place yet. Every Play session records each player's position, camera, deaths, chat and errors here, to replay over the 3D view. Game scripts can mark moments too, guarded so a published game skips it: { $code }
playtests-off = Off
playtests-heat-presence = Presence
playtests-heat-stuck = Stuck
playtests-options = Playtests dock options
playtests-pause = Pause
playtests-play = Play
playtests-speed = Speed
playtests-heat = Heat
playtests-record = Record
playtests-delete = Delete
playtests-unreadable = Can't read { $file }: { $error }
playtests-rename = Rename
playtests-export = Export repro…
playtests-export-hint = Save { $name } as one .rbxrepro file to attach to a bug report
playtests-copy-report = Copy bug report
playtests-copy-report-hint = Copy a Markdown summary: time, players, deaths, errors, markers
playtests-more = More
