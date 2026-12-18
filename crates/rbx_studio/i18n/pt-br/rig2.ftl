# Avatar import › download log
rig2-route-anonymous = Downloads de ativos: primeiro anônimos, depois nada (não conectado)
rig2-served-anonymous = Ativo { $id }: entregue anonimamente
rig2-asset-failed = Ativo { $id }: { $why }
# Download errors
rig2-download-auth = HTTP 401: o Roblox só fornece isto a uma conta conectada. Entre em Configurações › Conta
rig2-download-no-access = HTTP { $status }: não pode ser baixado publicamente, e a conta conectada não pode lê-lo: o Roblox só libera roupas e itens para contas que os possuem ou criaram ({ $detail })
rig2-download-forbidden = HTTP { $status }: não pode ser baixado publicamente, e a conta conectada também não pode lê-lo
rig2-download-gone = HTTP 404: excluído ou moderado
rig2-download-rate-limited = HTTP 429: o Roblox está limitando a taxa de downloads
# Avatar request errors
rig2-empty-this-avatar = este avatar não usa nenhum ativo, então não há nada para importar (o Roblox retorna o mesmo avatar vazio para ids que não existem, avatares privados e contas que nunca se vestiram)
rig2-empty-user-avatar = o avatar do usuário { $user } não usa nenhum ativo, então não há nada para importar (o Roblox retorna o mesmo avatar vazio para ids que não existem, avatares privados e contas que nunca se vestiram)
rig2-user-unknown = Nenhum usuário do Roblox tem o id { $user }
rig2-user-no-avatar = O Roblox não tem avatar para o usuário { $user } (HTTP { $status }): o id pode não existir, ou a conta pode estar banida
rig2-user-rate-limited = O Roblox está limitando as solicitações de avatar (HTTP 429). Espere um momento e insira novamente
rig2-user-rate-limited-retry = O Roblox está limitando as solicitações de avatar (HTTP 429), tente de novo em { $seconds }s. Espere um momento e insira novamente
rig2-user-unreachable = Não foi possível acessar o Roblox ({ $message }). Verifique sua conexão
rig2-user-unreadable = O Roblox enviou um avatar para o usuário { $user } que não pode ser lido ({ $error }); a conta pode estar banida ou ser privada
# What became of worn assets
rig2-asset-note = { $name } (id { $id }, { $kind }): { $why }
rig2-keeps-stock-head = { $error }; o rig mantém a cabeça e o rosto padrão
rig2-no-step = nenhuma etapa da importação o utilizou
rig2-no-place = o rig não tem lugar para um { $kind }
rig2-r6-package = um pacote R6 (CharacterMeshes); o rig R15 usa partes R15
rig2-no-complete-part = nenhuma parte R15 do pacote traz todos os attachments de rig que a parte padrão tem
rig2-no-head-mesh = nenhuma malha de cabeça encontrada no modelo
rig2-no-animation = nenhuma animação nele corresponde a um estado do script Animate
rig2-dynamic-head-r15 = uma cabeça dinâmica é exclusiva do R15; o rig R6 mantém sua cabeça em bloco
rig2-unreadable-model-error = não é um modelo legível: { $error }
rig2-unreadable-model = modelo ilegível
rig2-no-clothing = nenhum Shirt, Pants ou ShirtGraphic no modelo
rig2-clothing-no-texture = a roupa não tem textura
rig2-clothing-empty-texture = a roupa tem uma textura vazia
rig2-no-decal = nenhum Decal no modelo
rig2-face-no-texture = o rosto não tem textura
rig2-no-head = o rig não tem Head
rig2-r15-package = um pacote R15 (partes, não CharacterMeshes); o rig R6 tem partes em bloco
rig2-layered-note = a peça é ajustada de cage a cage, próxima do Roblox, mas não igual ao deformador exato dele: Puffiness, ShrinkFactor e BindOffset não são aplicados, e um corpo que se esconde sob o tecido no Roblox ainda pode aparecer em alguns pontos
rig2-layered-r15 = roupas em camadas são ajustadas à cage do corpo R15; o rig R6 não tem nenhuma
rig2-no-accessory = nenhum Accessory ou Hat no modelo
rig2-copy-failed = não foi possível copiá-lo
rig2-no-handle = não tem Handle
rig2-no-part = o rig não tem { $part }
rig2-makeup-r15 = a maquiagem é pintada nas UVs da cabeça R15; a cabeça R6 é um bloco
rig2-no-makeup-decal = nenhum Decal com um WrapTextureTransfer no modelo
rig2-no-attachment = o rig não tem { $attachment } para usá-lo
rig2-attachment-no-part = o attachment não tem parte
