# Guía de Termy

[Inicio](../README.es.md) · [English](GUIDE.md) · **Español** · [Compilar desde el código](../CONTRIBUTING.es.md)

[Instalación](#instalación) · [Proyectos](#proyectos) · [Codex](#codex) · [SSH y SFTP](#ssh-y-sftp) · [Conexiones](#conexiones) · [Atajos](#atajos) · [Datos locales](#datos-locales) · [Solución de problemas](#solución-de-problemas)

Esta guía sigue la **1.1.0 beta 1**. La bienvenida y el gestor de dispositivos requieren la beta. Los párrafos marcados como **En desarrollo** describen cambios posteriores a esa versión.

## Instalación

Descarga [el instalador y el archivo SHA256SUMS de la misma versión](../README.es.md#descargas). Compara el resultado con la línea correspondiente al nombre exacto de tu archivo. Si difieren, descarta el paquete. La suma comprueba la integridad del archivo. Por sí sola no acredita la identidad del editor.

| Sistema | Calcula SHA-256 en la carpeta de descarga | Instalación |
| --- | --- | --- |
| Ubuntu 24.04 x64 | `sha256sum Termy-1.0.0-linux-amd64.deb` | `sudo apt install ./Termy-1.0.0-linux-amd64.deb` · Requiere Bash y WebKitGTK 4.1. |
| macOS | `shasum -a 256 Termy-1.0.0-macos-arm64.dmg` | Abre la imagen y arrastra Termy a Aplicaciones. Usa `x64` para Intel y `arm64` para Apple Silicon. |
| Windows 10/11 x64 | `Get-FileHash .\Termy-1.0.0-windows-x64.exe -Algorithm SHA256` | Ejecuta el instalador. Requiere PowerShell y WebView2. |

Para la beta, sustituye `1.0.0` por `1.1.0-beta.1`. Los paquetes de Windows y macOS están sin firmar. La app de macOS también está sin notarizar. Las políticas del equipo pueden bloquear la instalación.

## Proyectos

En el primer inicio puedes escribir tu nombre o apodo, probar el tamaño del texto y el color del cursor, elegir un perfil de Codex y decidir qué proyectos reabrir. **Saltar** o **Esc** conserva los valores iniciales. La bienvenida se muestra una sola vez en instalaciones nuevas. Para cambiar los ajustes, pulsa tu nombre o **Perfil** en el pie de la barra lateral, o busca **Perfil y preferencias** con Ctrl P. Tu apodo es local e independiente del usuario de SSH y de tus cuentas.

1. Termy abre una terminal en tu carpeta personal. Usa **Añadir carpeta** para elegir un repositorio, ponerle nombre y asignarle un grupo.
2. En **Nueva sesión** puedes elegir una terminal, abrir Codex o crear un agente con modelo e instrucciones para ese proyecto.
3. En **Conexiones** puedes elegir el perfil de Codex predeterminado. Para elegir una cuenta solo una vez, haz clic derecho en el icono de Codex.
4. Abre la paleta y busca **Restaurar proyectos abiertos al iniciar** si quieres volver a todas las carpetas. Por defecto se abre la última. Se crea una terminal nueva por proyecto. Al cerrar la aplicación se detienen las sesiones, sin repetir órdenes ni volver a conectar servidores.

La paleta detecta scripts npm, pnpm y Composer, servicios de Docker Compose, objetivos de Make y tareas de Git, Rust y Python, entre otras. Las sugerencias se insertan para que puedas revisarlas. Los flujos guardados se ejecutan tras confirmar.

**En desarrollo** · En **Proyectos**, pulsa el lápiz o haz clic derecho en el nombre de un proyecto. Puedes elegir un icono y un color, añadir una descripción y editar los agentes de ese proyecto. **Guardar** aplica los cambios sin cambiar la sesión activa. **Cancelar** descarta los cambios, incluidos los de los agentes.

![Edición de un proyecto y de sus agentes](images/project.png)

## Codex

Instala el CLI de Codex e inicia sesión por separado. Termy busca `CODEX_HOME` o `~/.codex`, carpetas `~/.codex-*` con configuración y lanzadores `codex-*` en `~/bin` y `~/.local/bin`.

- **Nueva sesión → Nuevo agente** guarda el nombre, el modelo opcional y las instrucciones. Por ejemplo, pide que revise el contrato HTTP de una API y señale las pruebas que faltan.
- **Retomar Codex** abre el selector de sesiones del CLI. Para explicar un error, selecciona el texto y elige **Explicar selección con Codex**. Revisa lo que vas a enviar y elimina cualquier dato sensible.
- Los anillos muestran la cuota restante según los eventos locales de límites. Pasa el ratón para ver el reinicio. Un guion indica que falta una lectura vigente. Cada perfil puede mostrar intervalos diferentes.
- Los avisos opcionales usan el fin del proceso, la campana y algunos mensajes de confirmación. Pueden omitir solicitudes o avisar de un proceso que terminó con un error.

## SSH y SFTP

Termy detecta las entradas literales `Host` en `~/.ssh/config` y deja el archivo intacto. Los patrones y los archivos incluidos quedan fuera de la detección. Puedes añadir esos alias manualmente.

- En **SSH → Dispositivos**puedes añadir, editar, duplicar o quitar servidores, ordenadores, NAS y otros equipos con acceso SSH. Puedes buscar por nombre, grupo, tipo o dirección. La estrella coloca un acceso en Favoritos.
- Usa un alias de OpenSSH, un nombre de host o una dirección IP. Deja el usuario y el puerto en blanco para utilizar los valores de OpenSSH. Termy usa los clientes locales `ssh` y `sftp` y no almacena contraseñas ni claves.
- El botón de carpeta vincula el equipo al proyecto activo. Al volver a ese proyecto, abre **Nueva sesión** para ver sus accesos. Puedes vincular un equipo a varios proyectos.
- Haz clic en el equipo para abrir SSH o usa **SFTP** para transferir archivos en una pestaña de terminal. El menú contextual y la paleta también ofrecen ambas opciones. El pie de la terminal muestra el destino. Termy no prueba conexiones en segundo plano ni las reabre al arrancar.
- Se conservan los accesos de la versión 1.0. Los alias leídos de OpenSSH se pueden ocultar y recuperar desde **Mostrar alias ocultos**. Si quitas un acceso personalizado, se pierden sus ajustes locales.

**En desarrollo** · Las sesiones SSH y SFTP se abren en **Dispositivos SSH**, incluso desde un acceso vinculado a un proyecto. Arrastra la pestaña o la fila a un proyecto, o haz clic derecho y elige **Mover sesión a…**. Puedes devolverla al grupo SSH sin reconectar. Esta organización afecta solo a la sesión actual.

**En desarrollo** · En **Editar dispositivo**, abre **Icono, color y características** para completar manualmente el sistema operativo, versión, características, etiquetas y fechas de alta y revisión. El buscador incluye esos campos y la descripción.

## Conexiones

| Proveedor | Cómo funciona |
| --- | --- |
| GitHub | [GitHub CLI](https://cli.github.com/) permite iniciar sesión, comprobar el estado, consultar repositorios y ver pull requests. Cambiar la cuenta activa afecta también al uso de gh fuera de Termy. |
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

Los proyectos, instrucciones, alias y preferencias se guardan en el almacenamiento local de la aplicación. El historial y los flujos se guardan en `commands.sqlite3` en el directorio de datos de `io.github.daespasa.termy`. Estos datos no están cifrados por Termy. Evita guardar secretos. Un espacio al principio de la orden la excluye del historial de Termy. La paleta permite borrar el historial de cada proyecto. El shell y los proveedores tienen sus propios historiales y políticas.

## Solución de problemas

| Síntoma | Qué revisar |
| --- | --- |
| Falta el gestor de dispositivos | Comprueba que has instalado la beta. La estable 1.0 incluye accesos SSH básicos. |
| Falta un perfil o cliente | Comprueba que el programa está en el PATH de la aplicación de escritorio y pulsa **Actualizar detección**. |
| El anillo de cuota está vacío | Comprueba si hay una lectura reciente de límites en el perfil elegido. El total de tokens no permite deducir el saldo. |
| Faltan sugerencias | Prueba en el prompt de una terminal local. Las sesiones remotas y las aplicaciones a pantalla completa gestionan su propia entrada. |

[Comunica un problema reproducible](https://github.com/daespasa/termy/issues) con el sistema operativo, la arquitectura, la versión y los pasos sin datos privados.
