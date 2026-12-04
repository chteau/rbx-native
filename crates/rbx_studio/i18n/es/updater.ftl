# Why this copy doesn't update itself
updater-blocked-dev-build = Una versión de desarrollo no se actualiza sola.
updater-blocked-flatpak = Instalado desde Flathub, que lo mantiene actualizado.
updater-blocked-read-only = No se puede escribir en { $dir }, así que lo actualiza lo que haya instalado RbxNative ahí.
updater-blocked-read-only-unknown = No se puede escribir en la carpeta de instalación, así que lo actualiza lo que haya instalado RbxNative ahí.
updater-blocked-platform = No hay versiones publicadas para esta plataforma.
# Check and download errors
updater-error-no-config = no hay carpeta de configuración
updater-error-not-release = no es una versión publicada
updater-error-no-platform = no hay versiones publicadas para esta plataforma
updater-error-checksum = { $name } no coincide con su suma de verificación firmada
updater-error-too-big = más grande que { $size } MiB
# Install errors
updater-error-replace = no se pudo reemplazar la instalación: { $error }
updater-error-no-bundle = el paquete no tiene un bundle .app
updater-error-no-exe = el paquete no tiene { $name }
updater-error-appimage-whole = una AppImage se reemplaza entera, no se descomprime
updater-error-unpack = no se pudo descomprimir la actualización: { $error }
updater-error-archive-type = no es un .zip ni un .tar.gz
# Release errors
updater-error-release-unreadable = versión ilegible: { $error }
updater-error-no-asset = la versión { $tag } no tiene { $name }
updater-error-tag = la etiqueta de versión { $tag } no es una versión: { $error }
# Signature errors
updater-error-public-key = clave pública no válida: { $error }
updater-error-signature-unreadable = firma ilegible: { $error }
updater-error-unsigned = SHA256SUMS no está firmado con la clave de publicación de RbxNative
updater-error-no-sum = SHA256SUMS no incluye una suma de verificación para { $name }
# Toast after an update
updater-toast-title = Actualizado a v{ $version }
updater-toast-notes = Novedades
updater-toast-dismiss = Descartar
