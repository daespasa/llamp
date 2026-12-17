<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" alt="Llamp">
</p>
<h1 align="center">Llamp</h1>
<p align="center">Una terminal de escritorio para trabajar con proyectos, perfiles de Codex y sesiones SSH.</p>

<p align="center">
  <a href="https://github.com/daespasa/llamp/releases/latest"><img alt="Última versión estable" src="https://img.shields.io/github/v/release/daespasa/llamp?color=76dabc&amp;label=estable&amp;style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/actions/workflows/desktop.yml"><img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-343841?style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/releases"><img alt="Descargas" src="https://img.shields.io/github/downloads/daespasa/llamp/total?color=92baff&amp;label=descargas&amp;style=flat-square"></a>
  <a href="CONTRIBUTING.es.md"><img alt="Rust, GTK y Tauri 2" src="https://img.shields.io/badge/Rust-GTK%20%2B%20Tauri%202-c2acff?style=flat-square"></a>
</p>

[English](README.md) · **Español**　·　[Guía de uso](docs/GUIDE.es.md)　·　[Desarrollo](CONTRIBUTING.es.md)　·　[Versiones](https://github.com/daespasa/llamp/releases)

Deja el servidor local en un panel y ejecuta las pruebas en el otro. Cambia de repositorio sin perder la sesión o abre una terminal remota junto a tu trabajo. Llamp funciona en **Linux, macOS y Windows**. La interfaz está en español y puedes usar la terminal sin cuenta de Codex.

![Llamp con proyectos agrupados, pruebas de Rust a la izquierda y el servidor local de una API a la derecha](docs/images/workspace.png)

*Llamp con proyectos de ejemplo y salida de terminal simulada. Todas las capturas usan el mismo entorno de demostración.*

La versión 1.4 usa GTK y VTE en Linux. En macOS y Windows usa Tauri y xterm.js. Las tres plataformas comparten el núcleo de Rust. Pulsa **F1** para consultar los atajos y **Ctrl + coma** para abrir las preferencias, la versión y los créditos.

## Descargas

Llamp significa *rayo* en valenciano. Llamp detecta herramientas de IA locales, te permite elegir los proyectos Git que quieres añadir y sitúa los controles de colores a la izquierda en macOS.

| Plataforma | [Estable · 1.4.0](https://github.com/daespasa/llamp/releases/tag/v1.4.0) |
| --- | --- |
| Ubuntu 24.04 · x64 | [Descargar .deb](https://github.com/daespasa/llamp/releases/download/v1.4.0/Llamp-1.4.0-linux-amd64.deb) |
| macOS · Apple Silicon | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.4.0/Llamp-1.4.0-macos-arm64.dmg) |
| macOS · Intel | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.4.0/Llamp-1.4.0-macos-x64.dmg) |
| Windows 10/11 · x64 | [Descargar .exe](https://github.com/daespasa/llamp/releases/download/v1.4.0/Llamp-1.4.0-windows-x64.exe) |
| Sumas SHA-256 | [SHA256SUMS](https://github.com/daespasa/llamp/releases/download/v1.4.0/SHA256SUMS) |

> **Antes de instalar** · Los paquetes de Windows y macOS están sin firmar. La app de macOS también está sin notarizar. El sistema puede bloquear la instalación. [Comprueba el archivo y sigue las instrucciones de tu plataforma](docs/GUIDE.es.md#instalación).

## Tu primera sesión

1. Pulsa **Añadir carpeta** (carpeta con un signo más), elige un repositorio y asígnale un grupo.
2. Abre **Nueva sesión → Terminal**. Arranca tu servidor y pulsa **Ctrl + Mayús + D** para dividir la vista.
3. En el prompt local, pulsa **Ctrl + P** y busca una tarea del proyecto. Revisa el comando sugerido y pulsa Intro para ejecutarlo.
4. Vuelve a **Sesiones** para recuperar un proceso abierto. Con **Ctrl + R** en el prompt puedes buscar en el historial del proyecto.

## Primer arranque y descubrimiento local

Llamp abre **Inicio** sin recorrer carpetas ni importar catálogos. En la bienvenida o en **Proyectos → Importar proyectos Git**, elige una o varias raíces, revisa las rutas y pulsa **Permitir y buscar**. Cada búsqueda requiere un permiso nuevo. Se buscan directorios `.git` y archivos `.git` de worktrees, sin seguir enlaces ni recorrer dependencias como `node_modules`, `vendor` y `.venv`. Puedes cancelar durante el recorrido. La vista previa muestra el nombre y la ruta, y desactiva los duplicados. Marca lo que quieras guardar y pulsa **Importar seleccionados**. **Añadir proyecto** permite elegir una carpeta sin escanearla.

Cancelar o rechazar el permiso conserva el catálogo. Las instalaciones existentes mantienen sus proyectos y preferencias locales.

En **Perfil → Herramientas de IA** puedes consultar la detección y registrar un nombre y una ruta absoluta ejecutable. El nombre del archivo determina el adaptador compatible. Los clientes sin lectura explícita muestran **Cuota no disponible**. Una herramienta puede usar distintos proveedores. La detección no ejecuta clientes, lee credenciales ni consulta servicios. Solo Codex muestra cuotas por perfil, con la fecha de muestra y el reinicio de cada ventana. Se usa el porcentaje explícito de `rate_limits` de los eventos locales de Codex. Los tokens no se convierten en saldo y las ventanas vencidas se muestran sin porcentaje.

### Cobertura local en Linux

Basta una señal por fila. Se comprueban ejecutables en PATH y directorios locales de programas, o extensiones con `package.json` en la carpeta `extensions` de `.vscode`, `.vscode-insiders`, `.vscode-oss`, `.cursor` o `.windsurf`. El registro está en [tools.rs](src-tauri/src/tools.rs). Cada adaptador puede devolver varias lecturas con proveedor, perfil y muestra.

| Herramienta | Ejecutable | Extensión o directorio | Cuota | Varios perfiles |
|---|---|---|---|---|
| Codex | `codex`, `codex-*` | `openai.chatgpt`, `$CODEX_HOME/sessions`, `~/.codex*/sessions` | OpenAI | Sí |
| Claude Code | `claude` | [`anthropic.claude-code`](https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code) | No | No |
| Antigravity | `antigravity`, `agy` | `~/.config/Antigravity` | No | No |
| [OpenCode](https://opencode.ai/docs/cli) | `opencode` | — | No | No |
| Gemini CLI | `gemini` | — | No | No |
| GitHub Copilot CLI | `copilot` | — | No | No |
| Cursor | `cursor`, `cursor-agent` | `~/.config/Cursor` | No | No |
| Windsurf | `windsurf` | `~/.config/Windsurf` | No | No |
| [Qwen Code](https://github.com/QwenLM/qwen-code) | `qwen` | — | No | No |
| Kilo Code | `kilo`, `kilocode` | `kilocode.kilo-code`, [`kilocode.kilo-code-v2`](https://marketplace.visualstudio.com/items?itemName=kilocode.kilo-code-v2) | No | No |
| Cline | `cline` | [`saoudrizwan.claude-dev`](https://marketplace.visualstudio.com/items?itemName=saoudrizwan.claude-dev) | No | No |
| Roo Code | — | [`rooveterinaryinc.roo-cline`](https://marketplace.visualstudio.com/items?itemName=RooVeterinaryInc.roo-cline) | No | No |
| [Aider](https://aider.chat/docs/install.html) | `aider` | — | No | No |
| [Continue](https://docs.continue.dev/cli/quickstart) | `cn` | [`continue.continue`](https://marketplace.visualstudio.com/items?itemName=Continue.continue) | No | No |
| [Ollama](https://docs.ollama.com/linux) | `ollama` | — | No | No |
| GitHub Copilot (VS Code) | — | [`github.copilot`](https://marketplace.visualstudio.com/items?itemName=GitHub.copilot) | No | No |

## Llamp por dentro

| [![Cuentas de Codex, anillos de cuota y agentes](docs/images/agents.png)](docs/images/agents.png) | [![Dispositivos SSH, favoritos y SFTP](docs/images/devices.png)](docs/images/devices.png) |
| --- | --- |
| **Codex** · Elige un perfil para una sesión, consulta la última lectura local de cuota y ejecuta un agente con instrucciones propias del proyecto. | **SSH y SFTP** · Abre un alias configurado o vincula un dispositivo a un proyecto. Usa SFTP para transferir archivos. |

- **Terminal** · Busca en la salida, copia bloques de comandos, visualiza imágenes en línea y abre el navegador en una ventana aparte.
- **Automatización** · Descubre scripts y servicios, guarda secuencias de comandos y revísalas antes de ejecutarlas.
- **Integraciones** · Usa los clientes locales de GitHub, GitLab y Jira o abre una nota de tu bóveda de Obsidian. Cada conexión es opcional.

### Personaliza tu espacio

[Edita el icono, el color, la descripción y los agentes de cada proyecto](docs/images/project.png). Las sesiones SSH se abren en su propio grupo. Arrástralas a un proyecto para organizarlas sin reconectar.

## Más información

- [Guía de uso](docs/GUIDE.es.md) · Instalación, atajos, perfiles, solución de problemas y datos locales.
- [Desarrollo y contribuciones](CONTRIBUTING.es.md) · Arquitectura, dependencias, pruebas y capturas reproducibles.
- [Comunicar un problema](https://github.com/daespasa/llamp/issues) · Incluye versión, sistema operativo y pasos para reproducirlo. Elimina tokens, nombres de servidores y salidas privadas.
- [Fuentes e iconos](public/assets/README.md) · Créditos y licencias de terceros. El repositorio aún carece de una licencia general para el proyecto.
