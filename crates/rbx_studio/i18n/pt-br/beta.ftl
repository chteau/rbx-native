# Configurações › Recursos beta: um nome e uma descrição por recurso
beta-coedit-name = Coedição ao vivo
beta-coedit-describe = Compartilha edições ao vivo com outras pessoas na sala do Team Presence do lugar (apenas relay hospedado). Edições remotas são etapas de desfazer próprias; edições simultâneas de scripts são mescladas, com os conflitos mantidos lado a lado.
beta-update-planning-name = Planejamento de atualizações
beta-update-planning-describe = Ícones de contagem regressiva no piloto automático: cronômetros sobre o ícone atual, enviados antecipadamente para análise e trocados na hora certa pelo editor ou por um auxiliar em segundo plano que o sistema executa enquanto o PC está ligado. Ainda não testado com o Roblox: a troca de ícone precisa da permissão legacy-universe:manage da chave.
beta-luau-exports-name = Exports do Luau e requires cíclicos
beta-luau-exports-describe = export local, export const e export function em um ModuleScript, como no beta de mesmo nome do Studio: o módulo retorna uma tabela com o que exporta, e dois módulos que exportam podem fazer require um do outro. Misturar export com um return no nível superior também é erro de compilação aqui.
beta-orthographic-name = Câmera ortográfica
beta-orthographic-describe = A visualização 3D segue ProjectionType, OrthographicSize e OrthographicMode da câmera do lugar, como no beta de mesmo nome do Studio: defina workspace.CurrentCamera.ProjectionType como Orthographic e a visualização fica plana nesse tamanho, e o zoom grava o tamanho de volta.
beta-camera-controls-name = Novos controles de câmera do Studio
beta-camera-controls-describe = A câmera de edição voa como no beta de mesmo nome do Studio: modos Adaptive, FPS e Orbit sob o View Selector, velocidade de voo que acompanha a distância de foco, zoom da roda em direção ao cursor, Alt + arrastar com o botão direito para fazer dolly e um Focus que desliza e enquadra a seleção em 70% da visualização.
beta-draggers-name = Manipuladores de nova geração
beta-draggers-describe = Alças de Mover e Girar com o visual do beta de mesmo nome do Studio: suas cores, alças menores e mais finas, apenas setas positivas com um quadrado para arrastar em cada plano, e anéis desenhados na metade próxima dentro de um anel branco de visualização, com um trackball dentro deles para giro livre.
beta-ui-blur-name = UIBlur
beta-ui-blur-describe = Lista UIBlur no seletor de inserção do Explorer e no + do Editor de UI, e o desenha como o beta de mesmo nome do Studio: tudo o que está atrás do frame pai na tela, incluindo a visão 3D, desfocado em Light, Medium ou Heavy, tingido por Color e esmaecido por Transparency, no formato UICorner do frame. No máximo 10 desfoques cobrindo 1,5 tela são desenhados ao mesmo tempo, começando pelo de cima. Desligado, um UIBlur não desenha nada, como no Studio.
beta-ugc-visual-name = Visualização da validação de UGC
beta-ugc-visual-describe = Clique em um problema em Verificar item de avatar e a visualização 3D desenha onde ele falhou no item, nas cores do Studio: arestas abertas de uma malha que não é estanque e os vértices de uma cage cujos UVs saíram do modelo base. Outras verificações não têm um ponto para indicar e não desenham nada, como no Studio.
beta-alpha-mode-name = Modo alfa de MaterialVariant
beta-alpha-mode-describe = Lista AlphaMode em um MaterialVariant e desenha cada modo como o beta de mesmo nome do Studio: Overlay mostra a cor da parte onde o mapa de cor está transparente, TintMask tinge apenas onde ele é opaco e Transparency recorta a superfície abaixo de meio alfa. Desativado, o alfa é ignorado, como no Studio, mas a propriedade ainda é salva.
beta-particle-layers-name = Efeitos de detalhe e distorção do ParticleEmitter
beta-particle-layers-describe = Mostra as propriedades de detalhe, distorção e AlphaErosion do ParticleEmitter e do ParticleEmitter2D, e as desenha como o beta de mesmo nome no Studio: uma segunda imagem rolando sobre cada partícula, um campo de distorção que entorta as duas imagens e uma dissolução ao longo da vida da partícula. Desligado, elas são ignoradas, como no Studio, mas continuam sendo salvas.
beta-video-uploads-name = Envio de vídeos
beta-video-uploads-describe = Importar aceita .mp4 e .mov, como no beta de mesmo nome do Studio: os limites do Roblox (5 minutos, 4096x2160, 3.75 GB) são verificados primeiro, o preço de 2.000 Robux é informado antes de qualquer envio, e o vídeo chega como um VideoFrame. O Roblox só aceita vídeos de contas 13+ com identidade verificada.
beta-auto-reimport-name = Reimportação automática
beta-auto-reimport-describe = Reimportar para modelos 3D importados, como no beta de mesmo nome do Studio: o menu do Explorer pode reimportar um modelo do arquivo dele, escolher o arquivo e ativar Auto-Reimport, que reimporta sempre que o arquivo é salvo, nesta sessão. Cada reimportação envia o arquivo novamente, então as malhas recebem novos IDs de ativo.
beta-solid-meshes-name = Modelagem sólida em malhas
beta-solid-meshes-describe = Union, Intersect e Negate aceitam MeshParts, como no beta de mesmo nome do Studio: uma malha recorta com seus próprios triângulos, e uma que não é fechada é recusada com as palavras do Studio. O Studio cria uma MeshPart que é salva apenas como uma caixa e não pode ser separada; aqui é criada uma união, então a forma é salva e Separate devolve a MeshPart. Desativado, uma MeshPart recorta como sua caixa.
beta-if-local-name = Bindings if local/const
beta-if-local-describe = if local, if const e while local/while const, como no beta de mesmo nome do Studio: um binding com escopo no bloco que só executa quando seu valor é verdadeiro. Por enquanto, um nome e um valor, como no Studio. A Análise de script também reconhece a sintaxe.
beta-sample-name = Recurso de exemplo
beta-sample-describe = Não controla nada. Listado apenas quando RBX_STUDIO_BETA_SAMPLE está definida, para testar a página.

# Erros
beta-error-no-config-dir = nenhum diretório de configuração para beta.json
