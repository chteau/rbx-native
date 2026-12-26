# Jogar: atualizações do cliente e etapas de início
play-client-updated = { $name } foi atualizado para a versão mais recente.
play-client-update-failed = Não foi possível atualizar { $name } ({ $why }), então este teste usa a versão instalada.
play-real-client = Jogar antigo (Sober / Roséline)
play-local-offline = Você está offline, então Jogar usa o Local Run, aqui mesmo no editor.
play-local-signed-out = Você não entrou no Roblox, então Jogar usa o Local Run, aqui mesmo no editor.
play-local-no-client = O cliente do Roblox não está instalado, então Jogar usa o Local Run, aqui mesmo no editor.
play-local-network-lost = O Roblox não pode mais ser acessado, então este teste roda no Local Run.
play-step-sandbox = Configurando a sandbox…
play-sandbox-made = Uma sandbox privada foi criada para o Jogar: uma experiência chamada “{ $name }” na sua conta. Você pode mudar isso em { $setting }.
play-step-checking = Procurando o Roblox…
play-fail-no-sandbox = nenhum lugar sandbox foi escolhido.
play-fail-channel = não foi possível iniciar o canal local: { $err }.
play-step-closing = Fechando o Roblox…
play-fail-close = não foi possível fechar o Roblox: { $err }.
play-step-tunnel-open = Abrindo o túnel…
play-fail-cloudflared = não foi possível descompactar o cloudflared incluído: { $err }
play-step-tunnel-wait = Aguardando o túnel…
play-fail-tunnel-timeout = o túnel não respondeu em 60 segundos.
play-step-preparing = Preparando o lugar…
play-step-publishing = Publicando na sandbox…
play-fail-publish = falha ao publicar na sandbox: { $err }
play-restart-failed = Não foi possível reiniciar os servidores de teste antigos ({ $err }), então Jogar pode cair num servidor desatualizado.
play-rename-scope = Sua conta não pode editar este place.
play-rename-failed = Não foi possível renomear a sandbox para “{ $name }” ({ $err }). { $why }
play-step-starting = Iniciando o Roblox…
play-fail-start = não foi possível iniciar o Roblox: { $err }.
play-step-embedding = Incorporando a janela do Roblox…
play-embed-no-keyboard = { $err } Clique no jogo e talvez ele não receba o teclado.
play-embed-own-window = { $err } O Roblox permanece na própria janela.
play-sober-update-pending = está aguardando uma atualização para a versão mais recente do Roblox
play-client-switch = { $from } não consegue entrar em jogos agora ({ $why }). Este teste abre no { $next }.

# Sessão em execução
play-teleporting = Teleportando: seguindo você para o próximo servidor.
play-followed = Seguimos você até o novo servidor.
play-join-copied = Link para entrar neste servidor copiado: { $uri }
play-join-none = Ainda não há um servidor do Jogar em execução para convidar alguém.
play-script-only-in-game = { $path } só existe no jogo em execução, então o código-fonte não pode ser mostrado.

# Diálogos
play-sandbox-dialog-title = Sandbox privada criada para o Jogar
play-sandbox-dialog-body = É uma experiência chamada “{ $name }” na sua conta. Você pode mudar isso em Configurações.
play-sandbox-dialog-open = Abrir a opção
play-ok = OK
play-running-title = O Roblox já está em execução
play-running-body = O Jogar vai fechá-lo e iniciar seu teste.
play-cancel = Cancelar
play-close-and-play = Fechar e jogar

# Opções do cliente
play-desktop-menus-touch = { $client } executa o cliente de computador do Roblox, então os menus do próprio Roblox continuam os de computador. Seus scripts ainda veem um dispositivo de toque.
play-desktop-menus-console = { $client } executa o cliente de computador do Roblox, então os menus do próprio Roblox continuam os de computador. Seus scripts ainda veem um console.
play-flatpak-options = A versão Flatpak abre o Sober pelo portal da área de trabalho, então o dispositivo simulado e o emulador de controle não chegam a este teste. A versão do GitHub do rbx-native tem esses recursos.

# Simulador de rede
play-network-off = Desligado
play-network-custom = Personalizado
play-network-name-empty = Dê um nome à predefinição.
play-network-name-reserved = Os nomes das predefinições integradas e “Personalizado” são reservados.
play-network-next-play = Vale a partir do próximo Jogar: este teste começou sem simulação.
play-network-menu-off = Desligado (sem simulação)
play-network-flatpak = Indisponível na versão Flatpak: modelar a rede exige o flatpak, o unshare e o slirp4netns do sistema host. A versão do GitHub do rbx-native tem esse recurso.

# Predefinições de simulação de rede (nomes do Studio)
play-network-preset-fiber = Fibra ideal
play-network-preset-broadband = Banda larga cabeada
play-network-preset-wifi = Wi-Fi doméstico
play-network-preset-4g = Móvel padrão (4G/LTE)
play-network-preset-3g = Conexão ruim (3G)
