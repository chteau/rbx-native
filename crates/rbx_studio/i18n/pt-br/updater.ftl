# Why this copy doesn't update itself
updater-blocked-dev-build = Uma versão de desenvolvimento não se atualiza sozinha.
updater-blocked-flatpak = Instalado pelo Flathub, que o mantém atualizado.
updater-blocked-read-only = Não há permissão de escrita em { $dir }, então quem instalou o RbxNative ali é que o atualiza.
updater-blocked-read-only-unknown = Não há permissão de escrita na pasta de instalação, então quem instalou o RbxNative ali é que o atualiza.
updater-blocked-platform = Não há versões publicadas para esta plataforma.
# Check and download errors
updater-error-no-config = sem pasta de configuração
updater-error-not-release = não é uma versão publicada
updater-error-no-platform = não há versões publicadas para esta plataforma
updater-error-checksum = { $name } não corresponde ao checksum assinado
updater-error-too-big = maior que { $size } MiB
# Install errors
updater-error-replace = não foi possível substituir a instalação: { $error }
updater-error-no-bundle = o pacote não tem um bundle .app
updater-error-no-exe = o pacote não tem { $name }
updater-error-appimage-whole = um AppImage é substituído por inteiro, não descompactado
updater-error-unpack = não foi possível descompactar a atualização: { $error }
updater-error-archive-type = não é um .zip nem um .tar.gz
# Release errors
updater-error-release-unreadable = versão ilegível: { $error }
updater-error-no-asset = a versão { $tag } não tem { $name }
updater-error-tag = a tag de versão { $tag } não é uma versão: { $error }
# Signature errors
updater-error-public-key = chave pública inválida: { $error }
updater-error-signature-unreadable = assinatura ilegível: { $error }
updater-error-unsigned = SHA256SUMS não está assinado pela chave de lançamento do RbxNative
updater-error-no-sum = SHA256SUMS não lista checksum para { $name }
# Toast after an update
updater-toast-title = Atualizado para v{ $version }
updater-toast-notes = Novidades
updater-toast-dismiss = Dispensar
