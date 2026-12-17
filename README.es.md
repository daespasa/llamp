<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" alt="Llamp">
</p>
<h1 align="center">Llamp</h1>
<p align="center">Una terminal de escritorio para trabajar con proyectos, perfiles de Codex y sesiones SSH.</p>

<p align="center">
  <a href="https://github.com/daespasa/llamp/releases/latest"><img alt="Última versión estable" src="https://img.shields.io/github/v/release/daespasa/llamp?color=76dabc&amp;label=estable&amp;style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/actions/workflows/desktop.yml"><img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-343841?style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/releases"><img alt="Descargas" src="https://img.shields.io/github/downloads/daespasa/llamp/total?color=92baff&amp;label=descargas&amp;style=flat-square"></a>
  <a href="CONTRIBUTING.es.md"><img alt="Rust y Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-c2acff?style=flat-square"></a>
</p>

[English](README.md) · **Español**　·　[Guía de uso](docs/GUIDE.es.md)　·　[Desarrollo](CONTRIBUTING.es.md)　·　[Versiones](https://github.com/daespasa/llamp/releases)

Deja el servidor local en un panel y ejecuta las pruebas en el otro. Cambia de repositorio sin perder la sesión o abre una terminal remota junto a tu trabajo. Llamp funciona en **Linux, macOS y Windows**. La interfaz está en español y puedes usar la terminal sin cuenta de Codex.

![Llamp con proyectos agrupados, pruebas de Rust a la izquierda y el servidor local de una API a la derecha](docs/images/linux-workspace.png)

*Llamp 1.5.0 en Linux. Las capturas usan proyectos, cuentas, cuotas y salida de terminal simulados.*

Llamp 1.5 estrena una interfaz nativa en Rust para Linux con historial comprimido, fuentes independientes para la terminal y los menús, y un círculo de cuota por proveedor. En macOS y Windows, Tauri y xterm.js permiten ajustar los paneles y abrir el navegador junto a la terminal. **F1** muestra los atajos y **Ctrl + coma** abre las preferencias.

## Descargas

Llamp significa *rayo* en valenciano. Llamp detecta herramientas de IA locales, te permite elegir los proyectos Git que quieres añadir y sitúa los controles de colores a la izquierda en macOS.

| Plataforma | [Estable · 1.5.0](https://github.com/daespasa/llamp/releases/tag/v1.5.0) |
| --- | --- |
| Ubuntu 24.04 · x64 | [Descargar .deb](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-linux-amd64.deb) |
| macOS · Apple Silicon | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-macos-arm64.dmg) |
| macOS · Intel | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-macos-x64.dmg) |
| Windows 10/11 · x64 | [Descargar .exe](https://github.com/daespasa/llamp/releases/download/v1.5.0/Llamp-1.5.0-windows-x64.exe) |
| Sumas SHA-256 | [SHA256SUMS](https://github.com/daespasa/llamp/releases/download/v1.5.0/SHA256SUMS) |

> **Antes de instalar** · Los paquetes de Windows y macOS están sin firmar. La app de macOS también está sin notarizar. El sistema puede bloquear la instalación. [Comprueba el archivo y sigue las instrucciones de tu plataforma](docs/GUIDE.es.md#instalación).

## Rendimiento en Linux

Con **cinco terminales en reposo**, Llamp 1.5.0 y sus procesos Bash usaron **9,93 MiB**. Tras imprimir 30.000 líneas por terminal, el consumo en reposo subió a **13,65 MiB**. En ambos casos la CPU media quedó por debajo del 0,01 % de un núcleo.

| Escenario | RAM de Llamp | RAM total | CPU de Llamp | CPU total |
| --- | ---: | ---: | ---: | ---: |
| 1 terminal en reposo | 4,71 MiB | 5,75 MiB | < 0,01 % | < 0,01 % |
| 5 terminales en reposo | 5,69 MiB | 9,93 MiB | < 0,01 % | < 0,01 % |
| 5 terminales, una imprimiendo unas 1.000 líneas/s | 8,38 MiB | 12,63 MiB | 11,53 % | 14,00 % |
| 5 terminales en reposo tras imprimir 150.000 líneas | 9,35 MiB | 13,65 MiB | < 0,01 % | < 0,01 % |

<details>
<summary>Equipo, carga de trabajo y método de medición</summary>

- **Entorno** · Ubuntu 24.04 x64, Intel Core i5-8350U y ventana de 1300 × 800 en Xvfb. El perfil de prueba tenía 26 proyectos y dos cuentas de Codex simuladas.
- **Medición** · Una ejecución de unos 10 segundos por escenario. La RAM es la mediana de la memoria proporcional (PSS), muestreada cada 250 ms. La CPU es la media del intervalo. El 100 % equivale a un núcleo.
- **Alcance** · El total incluye Llamp y sus procesos Bash. Durante la prueba de salida, Bash generó lotes de 50 líneas cada 50 ms aproximadamente. El navegador, los agentes de IA y el servidor gráfico quedan fuera de la medición.
- **Interpretación** · En otra prueba, tras navegar por la interfaz, las cinco terminales usaron 12,80 MiB y alcanzaron 13,18 MiB con el menú abierto. Son muestras puntuales. Los resultados dependen del equipo, el historial y los procesos activos.

[Descargar las mediciones de los cuatro escenarios (CSV)](docs/linux-1.5.0.csv)

</details>

## Tu primera sesión

1. Pulsa **Añadir carpeta** (carpeta con un signo más), elige un repositorio y asígnale un grupo.
2. Abre **Nueva sesión → Terminal**. Arranca tu servidor y pulsa **Ctrl + Mayús + D** para dividir la vista.
3. En el prompt local, pulsa **Ctrl + P** y busca una tarea del proyecto. Revisa el comando sugerido y pulsa Intro para ejecutarlo.
4. Vuelve a **Sesiones** para recuperar un proceso abierto. Con **Ctrl + R** en el prompt puedes buscar en el historial del proyecto.

## Llamp por dentro

| Agentes del proyecto | Dispositivos SSH |
| --- | --- |
| [![Nueva sesión con perfiles de Codex y tres agentes](docs/images/linux-agents.png)](docs/images/linux-agents.png) | [![Servidores vinculados, fijados y guardados](docs/images/linux-devices.png)](docs/images/linux-devices.png) |
| Elige una cuenta para la sesión o un agente con instrucciones propias. | Vincula un servidor al proyecto o abre una sesión independiente por SSH o SFTP. |
| **Cuotas de uso** | **Perfil y preferencias** |
| [![Cuotas disponibles y reinicios por cuenta y periodo](docs/images/linux-quotas.png)](docs/images/linux-quotas.png) | [![Fuentes, color del cursor y opciones de sesión](docs/images/linux-preferences.png)](docs/images/linux-preferences.png) |
| Elige las lecturas que alterna cada círculo en la barra lateral. | Ajusta las fuentes, las notificaciones y la reapertura de proyectos. |

[Menú principal](docs/images/linux-menu.png) · [Editar proyecto y agentes](docs/images/linux-project.png)

- **Terminal** · Busca en la salida, copia bloques de comandos, visualiza imágenes en línea y abre el navegador en una ventana aparte.
- **Automatización** · Descubre scripts y servicios, guarda secuencias de comandos y revísalas antes de ejecutarlas.
- **Integraciones** · Usa los clientes locales de GitHub, GitLab y Jira o abre una nota de tu bóveda de Obsidian. Cada conexión es opcional.

## Primer arranque y descubrimiento local

Llamp abre **Inicio** sin recorrer carpetas ni importar catálogos. En la bienvenida o en **Proyectos → Importar proyectos Git**, elige una o varias raíces, revisa las rutas y pulsa **Permitir y buscar**. Cada búsqueda requiere un permiso nuevo. Se buscan directorios `.git` y archivos `.git` de worktrees, sin seguir enlaces ni recorrer dependencias como `node_modules`, `vendor` y `.venv`. Puedes cancelar durante el recorrido. La vista previa muestra el nombre y la ruta, y desactiva los duplicados. Marca lo que quieras guardar y pulsa **Importar seleccionados**. **Añadir proyecto** permite elegir una carpeta sin escanearla.

Cancelar o rechazar el permiso conserva el catálogo. Las instalaciones existentes mantienen sus proyectos y preferencias locales.

Abre **Herramientas y cuentas** en Linux o **Perfil → Herramientas de IA** en macOS y Windows para revisar los clientes detectados. La detección es local. Llamp lee las cuotas explícitas de Codex por perfil y descarta los porcentajes caducados.

En Linux, **⋯ → Cuotas de uso → Elegir cuotas visibles** permite elegir las cuentas y periodos de cada proveedor. El círculo alterna las lecturas cada cinco segundos. Pasa el ratón por encima para pausar y usa la rueda para cambiar de lectura. [Cómo conectar cada fuente](docs/GUIDE.es.md#linux-en-rust--15).

### Cobertura local en Linux

Basta una señal por fila. Se comprueban ejecutables en PATH y directorios locales de programas, o extensiones con `package.json` en la carpeta `extensions` de `.vscode`, `.vscode-insiders`, `.vscode-oss`, `.cursor` o `.windsurf`. El registro está en [tools.rs](src-tauri/src/tools.rs). Cada adaptador puede devolver varias lecturas con proveedor, perfil y muestra.

| Herramienta | Ejecutable | Extensión o directorio | Cuota | Varios perfiles |
|---|---|---|---|---|
| Codex | `codex`, `codex-*` | `openai.chatgpt`, `$CODEX_HOME/sessions`, `~/.codex*/sessions` | OpenAI | Sí |
| Claude Code | `claude` | [`anthropic.claude-code`](https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code) | Barra de estado opcional | No |
| Antigravity | `antigravity`, `agy` | `~/.config/Antigravity` | No | No |
| [OpenCode](https://opencode.ai/docs/cli) | `opencode` | — | Exportación local | No |
| Gemini CLI | `gemini` | — | No | No |
| GitHub Copilot CLI | `copilot` | — | Eventos locales | No |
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

## Más información

- [Guía de uso](docs/GUIDE.es.md) · Instalación, atajos, perfiles, solución de problemas y datos locales.
- [Desarrollo y contribuciones](CONTRIBUTING.es.md) · Arquitectura, dependencias, pruebas y capturas reproducibles.
- [Comunicar un problema](https://github.com/daespasa/llamp/issues) · Incluye versión, sistema operativo y pasos para reproducirlo. Elimina tokens, nombres de servidores y salidas privadas.
- [Fuentes e iconos](public/assets/README.md) · Créditos y licencias de terceros. El repositorio aún carece de una licencia general para el proyecto.
