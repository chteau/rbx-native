# Recording file errors
playtests-file-truncated = arquivo truncado
playtests-file-bad-utf8 = texto UTF-8 inválido
playtests-file-bad-magic = não é uma gravação (assinatura inválida)
playtests-file-newer-version = a versão { $version } da gravação é mais nova que a suportada
playtests-file-unknown-tag = tag de evento desconhecida { $tag }

# Bug report
playtests-report-more-one = …e mais { $n }
playtests-report-more-other = …e mais { $n }
playtests-report-more-many = …e mais { $n }
playtests-report-player = jogador { $user }
playtests-report-title = Playtest: { $name }
playtests-players-one = { $n } jogador
playtests-players-other = { $n } jogadores
playtests-players-many = { $n } de jogadores
playtests-deaths-one = { $n } morte
playtests-deaths-other = { $n } mortes
playtests-deaths-many = { $n } de mortes
playtests-report-errors = Erros e avisos
playtests-report-error = Erro: { $message }
playtests-report-warning = Aviso: { $message }
playtests-deaths = Mortes
playtests-report-markers = Marcadores

# Repro files
playtests-size-bytes = { $size } B
playtests-size-kilobytes = { $size } KB
playtests-size-megabytes = { $size } MB
playtests-repro-no-entry = não há { $name } dentro dele
playtests-repro-entry-too-big = o { $name } dele é grande demais para ler
playtests-repro-entry-damaged = o { $name } dele está danificado ({ $error })
playtests-repro-not-zip = não é um arquivo repro (não é um arquivo zip)
playtests-repro-no-manifest = não é um arquivo repro (não há repro.json dentro)
playtests-repro-manifest-unreadable = não é possível ler o repro.json dele ({ $error })
playtests-repro-other-format = não é um arquivo repro (o repro.json indica outro formato)
playtests-repro-newer = ele foi criado por um RbxNative mais novo ({ $editor }, formato repro { $format }); este, { $running }, lê até o formato { $supported }. Atualize o RbxNative para abri-lo
playtests-repro-unknown-version = versão desconhecida
playtests-repro-manifest-incomplete = o repro.json dele está incompleto ({ $error })
playtests-repro-unknown-kind = ele contém uma gravação { $kind }, que este RbxNative ({ $running }) não consegue reproduzir
playtests-repro-recording-unreadable = não é possível ler a gravação dele: { $error }
playtests-repro-place-damaged = o lugar dele está danificado (não corresponde ao hash com que foi salvo)
playtests-repro-made-newer = Criado com o RbxNative { $made }, mais novo que este ({ $running }): tudo o que foi gravado e esta versão não conhece fica fora da reprodução.
playtests-repro-made-other = Criado com o RbxNative { $made }; este é o { $running }.
playtests-repro-local-differs = Este repro não inclui o lugar, então é reproduzido sobre a sua cópia do lugar { $id } ({ $path }), que não é o mesmo arquivo gravado: ele foi salvo depois, ou em outro formato, então as coisas podem não se alinhar.
playtests-repro-missing-place = Este repro não inclui o lugar, e o lugar { $id } não está neste computador, então é reproduzido sobre um Baseplate vazio. Abra { $name } pelo Início antes para reproduzi-lo sobre o lugar real.
playtests-repro-missing-own-place = Este repro não inclui o lugar, e o lugar dele não está neste computador, então é reproduzido sobre um Baseplate vazio. Abra { $name } pelo Início antes para reproduzi-lo sobre o lugar real.

# Session
playtests-no-config-folder = não há pasta de configuração para guardá-la
playtests-recorded = Gravados { $duration } com { $players } e { $deaths }; reproduza no painel Playtests.
playtests-save-failed = Não foi possível salvar a gravação do playtest: { $error }
playtests-rename-failed = Não foi possível renomear a gravação: { $error }
playtests-delete-failed = Não foi possível excluir a gravação: { $error }

# Dock
playtests-empty = Nada gravado para este lugar ainda. Cada sessão de Play grava aqui a posição, a câmera, as mortes, o chat e os erros de cada jogador, para reproduzir sobre a visualização 3D. Os scripts do jogo também podem marcar momentos, com uma proteção para que o jogo publicado ignore: { $code }
playtests-off = Desativado
playtests-heat-presence = Presença
playtests-heat-stuck = Travado
playtests-options = Opções do painel Playtests
playtests-pause = Pausar
playtests-play = Reproduzir
playtests-speed = Velocidade
playtests-heat = Calor
playtests-record = Gravar
playtests-delete = Excluir
playtests-unreadable = Não é possível ler { $file }: { $error }
playtests-rename = Renomear
playtests-export = Exportar repro…
playtests-export-hint = Salvar { $name } como um único arquivo .rbxrepro para anexar a um relato de bug
playtests-copy-report = Copiar relato de bug
playtests-copy-report-hint = Copiar um resumo em Markdown: tempo, jogadores, mortes, erros, marcadores
playtests-more = Mais
