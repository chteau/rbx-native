# Avatar import › download log
rig2-route-anonymous = Descargas de activos: primero anónimas, luego nada (sin iniciar sesión)
rig2-served-anonymous = Activo { $id }: entregado de forma anónima
rig2-asset-failed = Activo { $id }: { $why }
# Download errors
rig2-download-auth = HTTP 401: Roblox solo sirve esto a una cuenta con sesión iniciada. Inicia sesión en Configuración › Cuenta
rig2-download-no-access = HTTP { $status }: no se puede descargar públicamente, y la cuenta con sesión iniciada no puede leerlo: Roblox solo entrega ropa y objetos a las cuentas que los poseen o los crearon ({ $detail })
rig2-download-forbidden = HTTP { $status }: no se puede descargar públicamente, y la cuenta con sesión iniciada tampoco puede leerlo
rig2-download-gone = HTTP 404: eliminado o moderado
rig2-download-rate-limited = HTTP 429: Roblox está limitando la frecuencia de las descargas
# Avatar request errors
rig2-empty-this-avatar = este avatar no lleva ningún activo, así que no hay nada que importar (Roblox devuelve el mismo avatar vacío para ids que no existen, avatares privados y cuentas que nunca se vistieron)
rig2-empty-user-avatar = el avatar del usuario { $user } no lleva ningún activo, así que no hay nada que importar (Roblox devuelve el mismo avatar vacío para ids que no existen, avatares privados y cuentas que nunca se vistieron)
rig2-user-unknown = Ningún usuario de Roblox tiene el id { $user }
rig2-user-no-avatar = Roblox no tiene ningún avatar para el usuario { $user } (HTTP { $status }): puede que el id no exista o que la cuenta esté baneada
rig2-user-rate-limited = Roblox está limitando las solicitudes de avatares (HTTP 429). Espera un momento y vuelve a insertar
rig2-user-rate-limited-retry = Roblox está limitando las solicitudes de avatares (HTTP 429), reintenta en { $seconds }s. Espera un momento y vuelve a insertar
rig2-user-unreachable = No se pudo conectar con Roblox ({ $message }). Revisa tu conexión
rig2-user-unreadable = Roblox envió un avatar para el usuario { $user } que no se puede leer ({ $error }); puede que la cuenta esté baneada o sea privada
# What became of worn assets
rig2-asset-note = { $name } (id { $id }, { $kind }): { $why }
rig2-keeps-stock-head = { $error }; el rig conserva su cabeza y cara predeterminadas
rig2-no-step = ningún paso de la importación lo tomó
rig2-no-place = el rig no tiene lugar para un { $kind }
rig2-r6-package = un paquete R6 (CharacterMeshes); el rig R15 usa piezas R15
rig2-no-complete-part = ninguna pieza R15 del paquete tiene todos los attachments de rig que tiene la pieza predeterminada
rig2-no-head-mesh = no se encontró ninguna malla de cabeza en el modelo
rig2-no-animation = ninguna animación que contiene coincide con un estado del script Animate
rig2-dynamic-head-r15 = una cabeza dinámica es exclusiva de R15; el rig R6 conserva su cabeza de bloque
rig2-unreadable-model-error = no es un modelo legible: { $error }
rig2-unreadable-model = modelo ilegible
rig2-no-clothing = no hay Shirt, Pants ni ShirtGraphic en el modelo
rig2-clothing-no-texture = la prenda no tiene textura
rig2-clothing-empty-texture = la prenda tiene una textura vacía
rig2-no-decal = no hay ningún Decal en el modelo
rig2-face-no-texture = la cara no tiene textura
rig2-no-head = el rig no tiene Head
rig2-r15-package = un paquete R15 (piezas, no CharacterMeshes); el rig R6 tiene piezas de bloque
rig2-layered-note = la prenda se ajusta de jaula a jaula, cerca de Roblox pero sin su deformador exacto: no se aplican Puffiness, ShrinkFactor ni BindOffset, y un cuerpo que en Roblox queda oculto bajo la tela aún puede verse en algunos puntos
rig2-layered-r15 = la ropa en capas se ajusta a la jaula del cuerpo R15; el rig R6 no tiene ninguna
rig2-no-accessory = no hay Accessory ni Hat en el modelo
rig2-copy-failed = no se pudo copiar
rig2-no-handle = no tiene Handle
rig2-no-part = el rig no tiene { $part }
rig2-makeup-r15 = el maquillaje se pinta en los UV de la cabeza R15; la cabeza R6 es un bloque
rig2-no-makeup-decal = no hay ningún Decal con un WrapTextureTransfer en el modelo
rig2-no-attachment = el rig no tiene { $attachment } donde ponerlo
rig2-attachment-no-part = el attachment no tiene pieza
