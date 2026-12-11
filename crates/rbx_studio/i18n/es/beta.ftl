# Settings › Beta features: one name and description per feature
beta-coedit-name = Coedición en vivo
beta-coedit-describe = Comparte los cambios en vivo con los demás en la sala de Team Presence del lugar (solo con el relay alojado). Los cambios remotos son pasos de deshacer propios; las ediciones simultáneas de scripts se combinan y los conflictos se conservan lado a lado.
beta-update-planning-name = Planificación de actualizaciones
beta-update-planning-describe = Iconos de cuenta regresiva en piloto automático: temporizadores sobre el icono actual, subidos con anticipación para su revisión y cambiados a su hora por el editor o por un asistente en segundo plano que el sistema operativo ejecuta mientras la PC está encendida. Aún no se ha probado contra Roblox: el cambio de icono necesita el permiso legacy-universe:manage de la clave.
beta-luau-exports-name = Exportaciones de Luau y requires cíclicos
beta-luau-exports-describe = export local, export const y export function en un ModuleScript, como la beta de Studio del mismo nombre: el módulo devuelve una tabla con lo que exporta, y dos módulos que exportan pueden requerirse entre sí. Mezclar export con un return de nivel superior también es un error de compilación allí.
beta-orthographic-name = Cámara ortográfica
beta-orthographic-describe = La vista 3D sigue ProjectionType, OrthographicSize y OrthographicMode de la cámara del lugar, como la beta de Studio del mismo nombre: pon workspace.CurrentCamera.ProjectionType en Orthographic y la vista se vuelve plana con ese tamaño, y al hacer zoom se escribe el tamaño de vuelta.
beta-camera-controls-name = Nuevos controles de cámara de Studio
beta-camera-controls-describe = La cámara de edición vuela como en la beta de Studio del mismo nombre: modos Adaptive, FPS y Orbit bajo el selector de vista, velocidad de vuelo según la distancia de enfoque, zoom con la rueda hacia el cursor, Alt + arrastre derecho para desplazar la cámara (dolly), y Enfocar, que se desliza y encuadra la selección al 70% de la vista.
beta-draggers-name = Manipuladores de nueva generación
beta-draggers-describe = Controles de mover y rotar con el aspecto de la beta de Studio del mismo nombre: sus colores, controles más pequeños y delgados, solo flechas positivas con un cuadrado para arrastrar por cada plano, y anillos dibujados en su mitad cercana dentro de un anillo de vista blanco, con un trackball dentro para girar libremente.
beta-ui-blur-name = UIBlur
beta-ui-blur-describe = Incluye UIBlur en el selector de inserción del Explorador y en el + del editor de UI, y lo dibuja como la beta del mismo nombre de Studio: todo lo que hay detrás del marco padre en pantalla, vista 3D incluida, desenfocado en Light, Medium o Heavy, teñido con Color y atenuado con Transparency, con la forma UICorner del marco. Como mucho se dibujan a la vez 10 desenfoques que cubran 1,5 pantallas, empezando por el de más arriba. Desactivado, un UIBlur no dibuja nada, como en Studio.
beta-ugc-visual-name = Visualizar la validación de UGC
beta-ugc-visual-describe = Haz clic en un hallazgo en la revisión del objeto de avatar y la vista 3D dibuja dónde falló en el objeto, con los colores de Studio: bordes abiertos de una malla que no es estanca y vértices de una jaula cuyas UV se salieron de la plantilla. Las demás comprobaciones no tienen un punto que señalar y no dibujan nada, como en Studio.
beta-alpha-mode-name = Alpha Mode de MaterialVariant
beta-alpha-mode-describe = Muestra AlphaMode en un MaterialVariant y dibuja cada modo como lo hace la beta de Studio del mismo nombre: Overlay muestra el color de la pieza donde el mapa de color es transparente, TintMask tiñe solo donde es opaco y Transparency recorta la superficie por debajo de la mitad de alfa. Desactivado, el alfa se ignora, como en Studio, pero la propiedad se guarda igual.
beta-particle-layers-name = Efectos de detalle y deformación de ParticleEmitter
beta-particle-layers-describe = Muestra las propiedades de detalle, deformación y AlphaErosion de ParticleEmitter y ParticleEmitter2D, y las dibuja como la beta del mismo nombre en Studio: una segunda imagen que se desplaza sobre cada partícula, un campo de deformación que dobla ambas imágenes y una disolución a lo largo de la vida de la partícula. Desactivada, se ignoran, como en Studio, pero se siguen guardando.
beta-video-uploads-name = Subida de videos
beta-video-uploads-describe = Importar acepta .mp4 y .mov, como la beta de Studio del mismo nombre: primero se comprueban los límites de Roblox (5 minutos, 4096x2160, 3.75 GB), se pide confirmar el precio de 2,000 Robux antes de subir nada y el video llega como un VideoFrame. Roblox solo acepta videos de cuentas verificadas con ID de 13+.
beta-auto-reimport-name = Reimportación automática
beta-auto-reimport-describe = Reimportación para modelos 3D importados, como la beta de Studio del mismo nombre: el menú del Explorador puede reimportar un modelo desde su archivo, elegir el archivo y activar Auto-Reimport, que reimporta cada vez que se guarda el archivo, durante esta sesión. Cada reimportación vuelve a subir el archivo, así que las mallas reciben nuevos IDs de activo.
beta-solid-meshes-name = Modelado sólido en mallas
beta-solid-meshes-describe = Union, Intersect y Negate aceptan MeshParts, como la beta de Studio del mismo nombre: una malla se talla con sus propios triángulos, y una que no está cerrada se rechaza con las palabras de Studio. Studio crea un MeshPart que solo se guarda como caja y no se puede separar; esto crea una unión, así que la forma se guarda y Separate devuelve el MeshPart. Desactivado, un MeshPart se talla como su caja.
beta-if-local-name = Enlaces if local/const
beta-if-local-describe = if local, if const y while local/while const, como la beta de Studio del mismo nombre: un enlace limitado al bloque que se ejecuta solo cuando su valor es verdadero. Por ahora, un nombre y un valor, como en Studio. El Análisis de scripts también conoce la sintaxis.
beta-sample-name = Función de ejemplo
beta-sample-describe = No controla nada. Solo aparece cuando RBX_STUDIO_BETA_SAMPLE está definida, para probar la página.

# Errors
beta-error-no-config-dir = no hay directorio de configuración para beta.json
