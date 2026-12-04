# Recording file errors
playtests-file-truncated = file be chopped short
playtests-file-bad-utf8 = invalid UTF-8 text, arr
playtests-file-bad-magic = not a recordin’ (bad magic)
playtests-file-newer-version = recording version { $version } be newer than supported
playtests-file-unknown-tag = unknown event tag { $tag }, arr

# Bug report
playtests-report-more-one = …and { $n } more
playtests-report-more-other = …and { $n } more
playtests-report-player = matey { $user }
playtests-report-title = Playtest: { $name }
playtests-players-one = { $n } matey
playtests-players-other = { $n } mateys
playtests-deaths-one = { $n } trip to Davy Jones
playtests-deaths-other = { $n } trips to Davy Jones
playtests-report-errors = Blunders and warnings
playtests-report-error = Blimey: { $message }
playtests-report-warning = Avast: { $message }
playtests-deaths = Deaths
playtests-report-markers = Markers

# Repro files
playtests-size-bytes = { $size } B
playtests-size-kilobytes = { $size } KB
playtests-size-megabytes = { $size } MB
playtests-repro-no-entry = it has no { $name } inside, matey
playtests-repro-entry-too-big = its { $name } be too big to read
playtests-repro-entry-damaged = its { $name } be damaged ({ $error })
playtests-repro-not-zip = it ain't a repro file (not a zip archive)
playtests-repro-no-manifest = it ain't a repro file (no repro.json inside)
playtests-repro-manifest-unreadable = its repro.json can't be read, arr ({ $error })
playtests-repro-other-format = it ain't a repro file (repro.json names another format)
playtests-repro-newer = it were made by a newer RbxNative ({ $editor }, repro format { $format }); this one, { $running }, reads up to format { $supported }. Update RbxNative to open it
playtests-repro-unknown-version = unknown version, arr
playtests-repro-manifest-incomplete = its repro.json be incomplete ({ $error })
playtests-repro-unknown-kind = it holds a { $kind } recordin’, which this RbxNative ({ $running }) can't replay
playtests-repro-recording-unreadable = its recordin’ can't be read: { $error }
playtests-repro-place-damaged = its place be damaged (it don't match the hash it was stowed with)
playtests-repro-made-newer = Made with RbxNative { $made }, newer than this one ({ $running }): anythin’ it recorded that this version don’t know be left out o’ the replay.
playtests-repro-made-other = Made with RbxNative { $made }; this be { $running }.
playtests-repro-local-differs = This repro don’t carry its place, so it replays over yer copy of place { $id } ({ $path }), which ain’t the same file as the one recorded: it were stowed since, or in another format, so things may not line up.
playtests-repro-missing-place = This repro don’t carry its place, and place { $id } ain’t on this computer, so it replays over an empty Baseplate. Open { $name } from Home first to replay it over the real place.
playtests-repro-missing-own-place = This repro don’t carry its place, and its place ain’t on this computer, so it replays over an empty Baseplate. Open { $name } from Home first to replay it over the real place.

# Session
playtests-no-config-folder = no config folder to stow it in
playtests-recorded = Recorded { $duration } with { $players } an’ { $deaths }; replay it in the Playtests dock.
playtests-save-failed = Couldn’t stow the playtest recording: { $error }
playtests-rename-failed = Couldn’t rechristen the recording: { $error }
playtests-delete-failed = Couldn’t scuttle the recording: { $error }

# Dock
playtests-empty = Nothin’ recorded fer this place yet. Every Play session records each matey’s position, camera, deaths, chat and errors here, to replay over the 3D view. Game scripts can mark moments too, guarded so a published game skips it: { $code }
playtests-off = Off
playtests-heat-presence = Presence
playtests-heat-stuck = Marooned
playtests-options = Playtests dock choices
playtests-pause = Hold
playtests-play = Play
playtests-speed = Speed
playtests-heat = Heat
playtests-record = Record
playtests-delete = Scuttle
playtests-unreadable = Can't read { $file }: { $error }
playtests-rename = Rechristen
playtests-export = Ship repro…
playtests-export-hint = Stow { $name } as one .rbxrepro file to lash to a bug report
playtests-copy-report = Copy bug report, arr
playtests-copy-report-hint = Copy a Markdown summary: time, mateys, deaths, errors, markers
playtests-more = More
