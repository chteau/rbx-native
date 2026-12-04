# Why this copy doesn't update itself
updater-blocked-dev-build = A development build don’t update itself.
updater-blocked-flatpak = Installed from Flathub, which keeps it up to date.
updater-blocked-read-only = { $dir } ain’t writable, so whatever installed RbxNative there updates it.
updater-blocked-read-only-unknown = The install folder ain’t writable, so whatever installed RbxNative there updates it.
updater-blocked-platform = There be no release builds for this platform.
# Check and download errors
updater-error-no-config = no config folder
updater-error-not-release = not a release build
updater-error-no-platform = no release builds for this platform
updater-error-checksum = { $name } don’t match its signed checksum
updater-error-too-big = bigger than { $size } MiB
# Install errors
updater-error-replace = couldn’t replace the install: { $error }
updater-error-no-bundle = the package has no .app bundle
updater-error-no-exe = the package has no { $name }
updater-error-appimage-whole = an AppImage be replaced whole, not unpacked
updater-error-unpack = couldn’t unpack the update: { $error }
updater-error-archive-type = not a .zip or .tar.gz
# Release errors
updater-error-release-unreadable = unreadable release: { $error }
updater-error-no-asset = release { $tag } has no { $name }
updater-error-tag = release tag { $tag } ain’t a version: { $error }
# Signature errors
updater-error-public-key = scurvy public key: { $error }
updater-error-signature-unreadable = unreadable signature: { $error }
updater-error-unsigned = SHA256SUMS ain’t signed by the RbxNative release key
updater-error-no-sum = SHA256SUMS lists no checksum for { $name }
# Toast after an update
updater-toast-title = Updated to v{ $version }
updater-toast-notes = Fresh news
updater-toast-dismiss = Shove off
