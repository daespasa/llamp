# Termy

Terminal de escritorio por proyectos para Linux, macOS y Windows. Usa Rust y Tauri para gestionar procesos locales, xterm.js para la terminal y SQLite para el historial. La interfaz está en español.

[Descargar Termy](https://github.com/daespasa/termy/releases/latest)

## Instalación

| Equipo | Paquete | Pasos |
| --- | --- | --- |
| Ubuntu 24.04 x64 | `.deb` | Desde la carpeta de descarga, ejecuta `sudo apt install ./Termy-1.0.0-linux-amd64.deb`. Necesita WebKitGTK 4.1 y Bash. |
| macOS con Apple Silicon | `macos-arm64.dmg` | Abre la imagen y arrastra Termy a Aplicaciones. |
| macOS con Intel | `macos-x64.dmg` | Usa el paquete x64 y arrastra Termy a Aplicaciones. |
| Windows 10/11 x64 | `.exe` | Ejecuta el instalador. Usa PowerShell y WebView2. |

Los instaladores de Windows y macOS carecen de firma de editor verificado. La aplicación para macOS tampoco está notarizada. El sistema puede mostrar advertencias o impedir su apertura. Comprueba el origen de la descarga y el archivo SHA256SUMS antes de instalar.

## Primeros pasos

1. Termy abre una terminal en tu carpeta personal. Usa **Añadir carpeta** para elegir un repositorio, ponerle nombre y asignarle un grupo.
2. En **Nueva sesión** puedes elegir una terminal, abrir Codex o crear un agente con modelo e instrucciones para ese proyecto.
3. En **Conexiones** puedes elegir el perfil de Codex predeterminado. Para elegir una cuenta solo una vez, haz clic derecho en el icono de Codex.
4. Abre la paleta y busca **Restaurar proyectos abiertos al iniciar** si quieres volver a todas las carpetas. Por defecto se abre la última. Se crea una terminal nueva por proyecto. Al cerrar la aplicación se detienen las sesiones, sin repetir órdenes ni volver a conectar servidores.

## Conexiones opcionales

| Proveedor | Cómo funciona |
| --- | --- |
| SSH | Detecta entradas literales `Host` en `~/.ssh/config`. En **SSH → Gestionar alias** puedes añadir un alias o nombre de host. El usuario, puerto, clave y demás opciones los gestiona OpenSSH. Termy no modifica el archivo ni enumera patrones o ficheros incluidos. |
| Codex | Usa el CLI local, `CODEX_HOME` o `~/.codex`, carpetas `~/.codex-*` con configuración y lanzadores `codex-*` de `~/bin` y `~/.local/bin`. Los indicadores de cuota restante usan los últimos eventos disponibles en los registros de Codex. Pueden faltar o estar desactualizados. |
| GitHub | [GitHub CLI](https://cli.github.com/) permite iniciar sesión, comprobar el estado, consultar repositorios y ver pull requests. Cambiar la cuenta activa afecta también al uso de gh fuera de Termy. |
| GitLab | [GitLab CLI](https://docs.gitlab.com/cli/) permite iniciar sesión, comprobar el estado y consultar repositorios y merge requests. |
| Jira | [Atlassian CLI](https://developer.atlassian.com/cloud/acli/guides/install-acli/) ofrece inicio de sesión web, estado y las primeras 50 incidencias pendientes asignadas a tu cuenta. |
| Obsidian | Selecciona una bóveda local, busca por ruta entre hasta 10 000 notas Markdown y abre la nota en Obsidian. Puedes desconectar la carpeta sin borrar notas. |

GitHub y GitLab muestran nombres encontrados en las configuraciones locales de gh y glab. Comprueba la vigencia con **Estado**. Los clientes oficiales gestionan la autenticación. Para Claude, Gemini, OpenCode y Copilot se detecta la disponibilidad del ejecutable. Tras instalar un cliente pulsa **Actualizar detección**.

## Atajos

| Atajo | Acción |
| --- | --- |
| Ctrl P en el prompt o Ctrl Mayús P | Buscar comandos, proyectos, agentes y flujos |
| Ctrl R en el prompt | Historial del proyecto |
| Tab o flecha derecha | Ver opciones o aceptar la sugerencia |
| Ctrl Mayús T / W | Abrir o cerrar una sesión |
| Ctrl Mayús D | Dividir o reunir paneles |
| Ctrl Mayús F / E | Buscar texto o consultar bloques de órdenes y salidas |
| Ctrl Mayús B | Abrir una dirección HTTP o HTTPS en una ventana separada |
| Alt N / Alt 1–3 | Nueva sesión o uno de los tres primeros agentes |

En macOS también puedes usar Cmd en lugar de Ctrl Mayús. La integración con el prompt funciona en las sesiones locales de Bash y PowerShell. Los bloques conservan en memoria las últimas 50 órdenes de la sesión con salida limitada. Para mostrar imágenes usa SIXEL o el protocolo de iTerm2 con tamaño explícito. Desde el repositorio puedes probar `scripts/imgcat src-tauri/icons/128x128.png` en Bash.

La paleta detecta scripts npm, pnpm y Composer, servicios de Docker Compose, objetivos de Make y tareas de Git, Rust y Python, entre otras. Las sugerencias se insertan para que puedas revisarlas. Los flujos guardados se ejecutan tras confirmar. Para pedir una explicación, selecciona el error, abre el menú contextual y revisa el texto antes de enviarlo a Codex. Los avisos de agentes son opcionales y se basan en el fin del proceso, la campana y algunos mensajes de confirmación.

## Datos locales

Los proyectos, instrucciones, alias y preferencias se guardan en el almacenamiento local de la aplicación. El historial y los flujos se guardan en `commands.sqlite3` en el directorio de datos de `io.github.daespasa.termy`. Estos datos no están cifrados por Termy. Evita guardar secretos. Un espacio al principio de la orden la excluye del historial de Termy. La paleta permite borrar el historial de cada proyecto. El shell y los proveedores tienen sus propios historiales y políticas.

## Desarrollo

Instala Node.js 22.12 o posterior, Rust estable y los [requisitos de Tauri 2](https://v2.tauri.app/start/prerequisites/). Desde la raíz ejecuta los siguientes comandos.

```sh
npm ci
cargo test --locked --lib --manifest-path src-tauri/Cargo.toml
npm run tauri dev
```

Para generar un paquete local usa `npm run tauri build`. En GitHub Actions el flujo Desktop con la opción bundle crea los cuatro paquetes.

Para probar la interfaz con perfiles ficticios, ejecuta `npm run build` y `npx vite preview --port 49152 --strictPort`. En otra terminal instala Playwright con `npm install --no-save --package-lock=false playwright@1.66.0`, ejecuta `npx playwright install chromium` y después `node tests/desktop.cjs`. Esta prueba simula el puente nativo y no inicia sesiones externas.

Las licencias de Inter, JetBrains Mono y los iconos se incluyen en [public/assets](public/assets).
