# Guía de Llamp

[Inicio](../README.es.md) · [English](GUIDE.md) · **Español** · [Compilar desde el código](../CONTRIBUTING.es.md)

[Instalación](#instalación) · [Proyectos](#proyectos) · [Codex](#codex) · [SSH y SFTP](#ssh-y-sftp) · [Conexiones](#conexiones) · [Atajos](#atajos) · [Datos locales](#datos-locales) · [Solución de problemas](#solución-de-problemas)

Llamp se llamaba **Termy**. Llamp mantiene el identificador de aplicación y la clave de preferencias para reutilizar los datos existentes.

## Instalación

Descarga [el instalador y el archivo SHA256SUMS de la misma versión](../README.es.md#descargas). Compara el resultado con la línea correspondiente al nombre exacto de tu archivo. Si difieren, descarta el paquete. La suma comprueba la integridad del archivo. Por sí sola no acredita la identidad del editor.

| Sistema | Calcula SHA-256 en la carpeta de descarga | Instalación |
| --- | --- | --- |
| Ubuntu 24.04 x64 | `sha256sum Llamp-1.5.0-linux-amd64.deb` | `sudo apt install ./Llamp-1.5.0-linux-amd64.deb` · Requiere Bash y WebKitGTK 4.1. |
| macOS | `shasum -a 256 Llamp-1.5.0-macos-arm64.dmg` | Abre la imagen y arrastra la app a Aplicaciones. Usa `x64` para Intel y `arm64` para Apple Silicon. |
| Windows 10/11 x64 | `Get-FileHash .\Llamp-1.5.0-windows-x64.exe -Algorithm SHA256` | Ejecuta el instalador. Requiere PowerShell y WebView2. |

Los paquetes de Windows y macOS están sin firmar. La app de macOS también está sin notarizar. Las políticas del equipo pueden bloquear la instalación.

## Proyectos

### Linux en Rust · 1.5

Abre **⋯ → Perfil y preferencias** en la barra superior. La última fila muestra tu apodo. El pie de la barra lateral alterna entre **Proyectos** y **Sesiones** e indica el número de elementos de la vista de destino. **SSH** abre los dispositivos por separado. Con **Reducir movimiento** las vistas y los menús cambian al instante.

Los menús y diálogos muestran el escritorio de Llamp atenuado y con un desenfoque suave. La imagen del fondo se mantiene fija mientras navegas por los submenús. Las terminales siguen ejecutándose y al cerrar el menú verás la salida más reciente.

Puedes elegir la **Fuente del terminal**, su tamaño de 8 a 26 puntos y la **Fuente de la interfaz**. Pulsa Intro sobre un selector para buscar por nombre. El terminal admite fuentes monoespaciadas que detecta Fontconfig. Llamp incluye JetBrains Mono e Inter como opciones de reserva. Prueba los cambios en la vista previa y pulsa **Guardar** o **Esc** para descartarlos.

Abre **⋯ → Cuotas de uso → Elegir cuotas visibles** o pulsa uno de los círculos. Activa las cuentas y periodos que quieras ver y guarda la selección. Puedes ocultarlos todos. Cada proveedor tiene un círculo. Las cuentas y los periodos elegidos se alternan cada cinco segundos, empezando por la cuenta predeterminada de Codex si está seleccionada. **5h** indica cinco horas y **7d** una semana. Pasa el puntero por encima para pausar y usa la rueda para cambiar de lectura. **Restablecer selección automática** muestra las lecturas vigentes y conserva un círculo de Codex si faltan datos. La rotación no cambia la cuenta de los agentes.

| Fuente | Cuándo se muestra una cuota |
| --- | --- |
| Codex | Cada perfil aporta los límites locales de sus sesiones. Puedes elegir las ventanas de 5 horas y 7 días por separado. |
| GitHub Copilot | Copilot CLI debe haber registrado `quotaSnapshots` en los eventos recientes de la sesión. Los planes ilimitados se indican por separado. |
| Claude Code | Activa **Conectar la barra de estado de Claude Code**, guarda y abre una sesión nueva desde **Herramientas y cuentas**. La integración usa un archivo temporal y conserva el comando de tu barra personal. La [barra de estado de Claude](https://code.claude.com/docs/en/statusline) debe proporcionar `rate_limits`. |
| OpenCode | Si ya utilizas [OpenCode Quota](https://github.com/slkiser/opencode-quota/blob/main/docs/readme/external-integration.md), Llamp lee los porcentajes de cada proveedor en `$XDG_CACHE_HOME/opencode/quota-export.json` o `~/.cache/opencode/quota-export.json`. Descarta las lecturas de más de 24 horas. |

Llamp consulta los registros locales cada minuto. **Actualizar lecturas locales** repite la consulta sin enviar peticiones a los proveedores. Un círculo vacío puede indicar una lectura ausente, caducada o una cuota agotada. Pasa el puntero por encima o ábrelo para ver el estado y la hora del último registro. Si usas la integración de Claude, su caché de cuotas guarda únicamente porcentajes y fechas en `$XDG_DATA_HOME/llamp/quotas/claude.json` (por defecto, `~/.local/share/llamp/quotas/claude.json`).

### Sesiones y perfiles

En el escritorio Rust de Linux, **Sesiones** muestra qué está abierto en cada pestaña. Bash indica cuándo puedes escribir y reconoce comandos habituales como Git, SSH y Cargo. Codex y otros agentes pueden mostrar **Pensando**, **Trabajando** o **Requiere atención** según las señales que aparecen en el terminal. Cuando el cliente no da una señal reconocible, aparece **Sesión abierta**. Todo se detecta localmente.

Usa la estrella para destacar un proyecto y pulsa su grupo para plegarlo. Cada agente admite un nivel de razonamiento. **Ctrl + ,** permite configurar el perfil y la reapertura de proyectos. Al salir, se recuerdan las carpetas y se abren shells nuevas. Las conexiones SSH y los comandos requieren una acción explícita. Para conservar los procesos, elige mantener la sesión en segundo plano.

**F1** muestra los atajos. **F2** renombra una sesión. **Ctrl + Mayús + J** abre Jira y **Ctrl + Mayús + N** abre Obsidian. La consulta de Jira utiliza la sesión del cliente local `acli`. **Ctrl + Alt + V** permite revisar una imagen antes de adjuntarla a Codex. Las capturas temporales se eliminan al cerrar normalmente.

En Linux, pulsa **Proyectos** al pie de la barra y elige **Importar proyectos Git**. En **Herramientas y cuentas** puedes ver clientes instalados y acceder a GitHub, GitLab y Jira. Usa `llamp-img ejemplo.png` para mostrar una miniatura en la terminal. El navegador se abre en un panel. El icono de estrella en SSH vincula el dispositivo al proyecto para que aparezca primero. Conectar sigue abriendo una sesión independiente.

En macOS, los botones rojo, amarillo y verde están arriba a la izquierda. Linux y Windows conservan los controles a la derecha.

En **Importar proyectos Git**, selecciona las carpetas y pulsa **Permitir y buscar** para autorizar una búsqueda. Revisa los resultados antes de añadirlos. En **Perfil → Herramientas de IA** puedes consultar los clientes detectados o registrar la ruta de un ejecutable.

En el primer inicio puedes escribir tu nombre o apodo, probar el tamaño del texto y el color del cursor, elegir un perfil de Codex y decidir qué proyectos reabrir. **Saltar** o **Esc** conserva los valores iniciales. La bienvenida se muestra una sola vez en instalaciones nuevas. Para cambiar los ajustes, pulsa tu nombre o **Perfil** en el pie de la barra lateral, o busca **Perfil y preferencias** con Ctrl P. Tu apodo es local e independiente del usuario de SSH y de tus cuentas.

1. Llamp abre una terminal en tu carpeta personal. Usa **Añadir carpeta** para elegir un repositorio, ponerle nombre y asignarle un grupo.
2. En **Nueva sesión** puedes elegir una terminal, abrir Codex o crear un agente con modelo e instrucciones para ese proyecto.
3. En **Conexiones** puedes elegir el perfil de Codex predeterminado. Para elegir una cuenta solo una vez, haz clic derecho en el icono de Codex.
4. Abre la paleta y busca **Restaurar proyectos abiertos al iniciar** si quieres volver a todas las carpetas. Por defecto se abre la última. Se crea una terminal nueva por proyecto. Al cerrar la aplicación se detienen las sesiones, sin repetir órdenes ni volver a conectar servidores.

La paleta detecta scripts npm, pnpm y Composer, servicios de Docker Compose, objetivos de Make y tareas de Git, Rust y Python, entre otras. Las sugerencias se insertan para que puedas revisarlas. Los flujos guardados se ejecutan tras confirmar.

En **Proyectos**, pulsa el lápiz o haz clic derecho en el nombre de un proyecto. Puedes elegir un icono y un color, añadir una descripción y editar los agentes de ese proyecto. **Guardar** aplica los cambios sin cambiar la sesión activa. **Cancelar** descarta los cambios, incluidos los de los agentes.

![Edición de un proyecto y de sus agentes](images/linux-project.png)

## Archivos y avisos

Abre **Archivos** con Ctrl + Shift + L o elige un archivo con Ctrl + Shift + O. Despliega carpetas para cargar su contenido y filtra los nombres visibles. El árbol muestra hasta 5000 entradas por carpeta y omite enlaces simbólicos.

El visor es de solo lectura. Admite TXT, Markdown con vista previa y código con resaltado (JS, PHP, INI, SQL) en UTF-8 hasta 2 MiB, imágenes hasta 12 MiB y PDF con páginas y zoom hasta 32 MiB.

Arrastra archivos al terminal local cuando esté esperando un comando para insertar las rutas. Tú decides cuándo pulsar Intro. Las sesiones SSH y SFTP no aceptan rutas locales. Suelta un archivo fuera del terminal para leerlo.

La campana indica que un agente en segundo plano ha terminado o pide atención. Abre su sesión para quitar la marca. Funciona incluso con las notificaciones del sistema desactivadas.

## Codex

Instala el CLI de Codex e inicia sesión por separado. Llamp busca `CODEX_HOME` o `~/.codex`, carpetas `~/.codex-*` con configuración y lanzadores `codex-*` en `~/bin` y `~/.local/bin`.

- **Nueva sesión → Nuevo agente** guarda el nombre, el modelo opcional y las instrucciones. Por ejemplo, pide que revise el contrato HTTP de una API y señale las pruebas que faltan.
- **Retomar Codex** abre el selector de sesiones del CLI. Para explicar un error, selecciona el texto y elige **Explicar selección con Codex**. Revisa lo que vas a enviar y elimina cualquier dato sensible.
- Los anillos muestran la cuota restante según los eventos locales de límites. Pasa el ratón para ver el reinicio. Un guion indica que falta una lectura vigente. Cada perfil puede mostrar intervalos diferentes.
- Los avisos opcionales usan el fin del proceso, la campana y algunos mensajes de confirmación. Pueden omitir solicitudes o avisar de un proceso que terminó con un error.

## SSH y SFTP

Llamp detecta las entradas literales `Host` en `~/.ssh/config` y deja el archivo intacto. Los patrones y los archivos incluidos quedan fuera de la detección. Puedes añadir esos alias manualmente.

- En **SSH → Dispositivos**puedes añadir, editar, duplicar o quitar servidores, ordenadores, NAS y otros equipos con acceso SSH. Puedes buscar por nombre, grupo, tipo o dirección. La estrella coloca un acceso en Favoritos.
- Usa un alias de OpenSSH, un nombre de host o una dirección IP. Deja el usuario y el puerto en blanco para utilizar los valores de OpenSSH. Llamp usa los clientes locales `ssh` y `sftp` y no almacena contraseñas ni claves.
- El botón de carpeta vincula el equipo al proyecto activo. Al volver a ese proyecto, abre **Nueva sesión** para ver sus accesos. Puedes vincular un equipo a varios proyectos.
- Haz clic en el equipo para abrir SSH o usa **SFTP** para transferir archivos en una pestaña de terminal. El menú contextual y la paleta también ofrecen ambas opciones. El pie de la terminal muestra el destino. Llamp no prueba conexiones en segundo plano ni las reabre al arrancar.
- Se conservan los accesos de la versión 1.0. Los alias leídos de OpenSSH se pueden ocultar y recuperar desde **Mostrar alias ocultos**. Si quitas un acceso personalizado, se pierden sus ajustes locales.

Las sesiones SSH y SFTP se abren en **Dispositivos SSH**, incluso desde un acceso vinculado a un proyecto. Arrastra la pestaña o la fila a un proyecto, o haz clic derecho y elige **Mover sesión a…**. Puedes devolverla al grupo SSH sin reconectar. Esta organización afecta solo a la sesión actual.

En **Editar dispositivo**, abre **Icono, color y características** para completar manualmente el sistema operativo, versión, características, etiquetas y fechas de alta y revisión. El buscador incluye esos campos y la descripción.

## Conexiones

| Proveedor | Cómo funciona |
| --- | --- |
| GitHub | [GitHub CLI](https://cli.github.com/) permite iniciar sesión, comprobar el estado, consultar repositorios y ver pull requests. Cambiar la cuenta activa afecta también al uso de gh fuera de Llamp. |
| GitLab | [GitLab CLI](https://docs.gitlab.com/cli/) permite iniciar sesión, comprobar el estado y consultar repositorios y merge requests. |
| Jira | [Atlassian CLI](https://developer.atlassian.com/cloud/acli/guides/install-acli/) ofrece inicio de sesión web, estado y las primeras 50 incidencias pendientes asignadas a tu cuenta. |
| Obsidian | Selecciona una bóveda local, busca por ruta entre hasta 10 000 notas Markdown y abre la nota en Obsidian. Puedes desconectar la carpeta sin borrar notas. |

GitHub y GitLab muestran nombres encontrados en las configuraciones locales de gh y glab. Comprueba la vigencia con **Estado**. Los clientes oficiales gestionan la autenticación. Para Claude, Gemini, OpenCode y Copilot se detecta la disponibilidad del ejecutable. Tras instalar un cliente pulsa **Actualizar detección**.

## Atajos

| Atajo | Acción |
| --- | --- |
| Ctrl P en el prompt o Ctrl Mayús P | Buscar comandos, proyectos, agentes y flujos |
| Ctrl R / Ctrl K en el prompt | Historial del proyecto / buscar proyecto |
| Tab o flecha derecha | Ver opciones o aceptar la sugerencia |
| Ctrl Mayús T / W | Abrir o cerrar una sesión |
| Ctrl Mayús D | Dividir o reunir paneles |
| Ctrl Mayús F / E | Buscar texto o consultar bloques de órdenes y salidas |
| Ctrl Mayús B | Abrir una dirección HTTP o HTTPS en una ventana separada |
| Alt N / Alt 1–3 | Nueva sesión o uno de los tres primeros agentes |

En macOS también puedes usar Cmd en lugar de Ctrl Mayús. La integración con el prompt funciona en las sesiones locales de Bash y PowerShell. Los bloques conservan en memoria las últimas 50 órdenes de la sesión con salida limitada. Para mostrar imágenes usa SIXEL o el protocolo de iTerm2 con tamaño explícito. Desde el repositorio puedes probar `scripts/imgcat src-tauri/icons/128x128.png` en Bash.

## Datos locales

En Linux, Llamp guarda los ajustes en `~/.config/llamp/workspace.json` y el historial y los flujos en `~/.local/share/llamp/commands.sqlite3`. Al actualizar, si falta el archivo correspondiente, busca primero los datos de `termy` y después los de la versión con WebKitGTK. Los archivos originales se conservan. Cierra las sesiones anteriores antes de actualizar para evitar cambios en dos perfiles distintos.

En macOS y Windows, los proyectos, instrucciones, alias y preferencias se guardan en el almacenamiento local de la aplicación. El historial y los flujos se guardan en `commands.sqlite3` en el directorio de datos de `io.github.daespasa.termy`. Estos datos no están cifrados por Llamp. Evita guardar secretos. Un espacio al principio de la orden la excluye del historial de Llamp. La paleta permite borrar el historial de cada proyecto. El shell y los proveedores tienen sus propios historiales y políticas.

## Solución de problemas

| Síntoma | Qué revisar |
| --- | --- |
| Falta el gestor de dispositivos | Actualiza a 1.5.0 y abre **SSH → Dispositivos**. |
| Falta un perfil o cliente | Comprueba que el programa está en el PATH de la aplicación de escritorio y pulsa **Actualizar detección**. |
| El anillo de cuota está vacío | Comprueba si hay una lectura reciente de límites en el perfil elegido. El total de tokens no permite deducir el saldo. |
| Faltan sugerencias | Prueba en el prompt de una terminal local. Las sesiones remotas y las aplicaciones a pantalla completa gestionan su propia entrada. |

[Comunica un problema reproducible](https://github.com/daespasa/llamp/issues) con el sistema operativo, la arquitectura, la versión y los pasos sin datos privados.
