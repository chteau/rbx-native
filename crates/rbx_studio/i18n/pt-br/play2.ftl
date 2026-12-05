# Test ribbon › Network tile and popover
play2-net-footnote = Limita o tráfego UDP de jogo do cliente Roblox, então o próprio jogo sofre lag. Downloads (TCP) e a visualização ao vivo deste editor não ficam mais lentos.
play2-net-footnote-windivert = Usa o WinDivert incluído.
play2-net-footnote-sober = Requer Sober ou Roséline.
play2-net-footnote-first-windows = O primeiro Play com rede limitada nesta janela pede aprovação de administrador.
play2-net-footnote-first-macos = O primeiro Play com rede limitada instala um pequeno auxiliar root (pf e dummynet precisam de root) e pede sua senha uma vez.
play2-net-latency = Latência
play2-net-jitter = Jitter
play2-net-loss = Perda de pacotes (máx. 0.5)
play2-net-tile = Rede
play2-net-tooltip = Simulação de rede: { $name }
play2-net-tooltip-needs = Simulação de rede: { $name } ({ $needs })
play2-net-delete = Excluir
play2-net-reset = Redefinir
play2-net-save = Salvar
play2-net-apply = Aplicar
play2-net-replace-apply = Substituir e aplicar
play2-net-save-apply = Salvar e aplicar
play2-net-title = Simulação de rede
play2-net-preset = Predefinição
play2-net-inbound = Entrada
play2-net-inbound-hint = servidor → cliente
play2-net-outbound = Saída
play2-net-outbound-hint = cliente → servidor

# Network shaper
play2-shaper-change-failed = Não foi possível alterar a simulação de rede: { $error }.
play2-shaper-off = A simulação de rede está desativada neste teste: { $reason }.
play2-shaper-flatpak = a versão Flatpak não consegue iniciar o Sober dentro de um namespace de rede limitado (isso exige flatpak, unshare e slirp4netns do host); a versão do rbx-native no GitHub consegue
play2-shaper-no-client = requer o cliente Sober ou Roséline (flatpak), e nenhum foi encontrado
play2-shaper-unpack-failed = não foi possível descompactar o slirp4netns ({ $err })
play2-shaper-notice = Simulação de rede: { $notice }.
play2-shaper-not-supported = não há suporte aqui
play2-shaper-unsupported = não disponível nesta plataforma: não há limitador de pacotes para ela
play2-net-needs-first-windows = o primeiro Play com rede limitada nesta janela pede aprovação de administrador
play2-net-needs-first-macos = o primeiro Play com rede limitada instala um pequeno auxiliar root (pf e dummynet precisam de root) e pede sua senha uma vez
play2-net-needs-shipped = usa o WinDivert.dll e o WinDivert64.sys fornecidos junto ao editor
play2-net-needs-both = { $shipped }; { $first }

# Play session: preparing the place
play2-warn-breakpoints = { $name } é executado sem breakpoints neste teste: não foi possível prepará-lo para depuração ({ $err }).
play2-warn-purchases = { $name } chama o MarketplaceService, mas não foi possível prepará-lo para compras de teste ({ $err }); suas compras não são simuladas neste teste.
play2-warn-prints = Não foi possível preparar { $name } para imprimir tabelas como árvores ({ $err }); as tabelas impressas aparecem como texto simples neste teste.
play2-warn-marks = Não foi possível preparar { $name } para marcas de playtest ({ $err }); suas chamadas rbxnative.mark são ignoradas neste teste.
play2-warn-touches = { $name } usa o UserInputService, mas não foi possível prepará-lo para toques simulados ({ $err }); em um dispositivo de toque simulado, ele vê o mouse neste teste.
play2-no-instances = O lugar não tem instâncias, então não há nada para jogar.
play2-preflight-too-large = O lugar tem { $size } MB; o Roblox aceita no máximo { $max } MB pelo Open Cloud.
play2-preflight-incomplete-one = { $n } instância de { $class } pode ser publicada incompleta pelo Open Cloud.
play2-preflight-incomplete-other = { $n } instâncias de { $class } podem ser publicadas incompletas pelo Open Cloud.
play2-preflight-incomplete-many = { $n } de instâncias de { $class } podem ser publicadas incompletas pelo Open Cloud.

# Play session: Output rows
play2-connected = Conectado ao servidor (versão do lugar { $version }).
play2-disabled-http = As solicitações HTTP estão desativadas no jogo, e a sonda não funciona sem elas.
play2-disabled-loadstring = O loadstring está desativado no jogo, e a sonda não funciona sem ele.
play2-disabled-both = As solicitações HTTP e o loadstring estão desativados no jogo, e a sonda não funciona sem eles.
play2-stopped = Play interrompido.
play2-ended-client = Play encerrado: o Roblox foi fechado.
play2-ended-window = Play encerrado: a janela do Roblox foi fechada.
play2-ended-left = Play encerrado: você saiu do jogo.
play2-ended-server = Play encerrado: o servidor foi desligado.
play2-failed-update-pending = Falha no Play: o Sober não consegue entrar em jogos agora. Ele aguarda uma atualização para a versão mais recente do Roblox. Instale o Roséline (net.buwryy.Roseline) e o Play o usará enquanto o Sober estiver fora do ar.
play2-failed-unavailable = Falha no Play: o Sober não consegue entrar em jogos agora ({ $why }). Instale o Roséline (net.buwryy.Roseline) e o Play o usará enquanto o Sober estiver fora do ar.
play2-failed-closed-early = Falha no Play: o Roblox fechou antes de o jogo abrir.
play2-failed = Falha no Play: { $text }

# Test ribbon › stats readout
play2-stats-fps = { $value } fps
play2-stats-ping-short = { $value } ms ping
play2-stats-player-count-one = { $n } jogador
play2-stats-player-count-other = { $n } jogadores
play2-stats-player-count-many = { $n } de jogadores
play2-stats-memory-short = { $value } MB
play2-stats-entry = { $label }: { $value }
play2-unit-megabytes = MB
play2-unit-kilobytes-per-second = KB/s
play2-stats-frame-rate = Taxa de quadros
play2-stats-physics-rate = Taxa da física
play2-stats-frame-time = Tempo de quadro
play2-stats-ping = Ping
play2-stats-memory = Memória
play2-stats-sent = Enviado
play2-stats-received = Recebido
play2-stats-instances = Instâncias: { $count }
play2-stats-players = Jogadores: { $count }

# 3D view veil (macOS)
play2-veil-title = Há uma sessão de Play do Roblox ativa
play2-veil-text = O macOS não consegue mostrar o jogo dentro desta visualização, então ele é executado no app Roblox. Pressione F8 no jogo para abrir o painel do RbxNative: Saída, estatísticas e o depurador.
play2-veil-stop = Parar
play2-veil-show = Mostrar Roblox
play2-veil-not-running = O Roblox não está mais em execução.
play2-net-footnote-local = Limita o tráfego entre o servidor do Local Run e seus jogadores, então o próprio jogo sofre lag. Os downloads deste editor não ficam mais lentos.
