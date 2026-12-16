<p align="center">
  <img src="src-tauri/icons/128x128.png" width="72" alt="Llamp">
</p>
<h1 align="center">Llamp</h1>
<p align="center">Una terminal de escritorio para trabajar con proyectos, perfiles de Codex y sesiones SSH.</p>

<p align="center">
  <a href="https://github.com/daespasa/llamp/releases/latest"><img alt="Última versión estable" src="https://img.shields.io/github/v/release/daespasa/llamp?color=76dabc&amp;label=estable&amp;style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/actions/workflows/desktop.yml"><img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-343841?style=flat-square"></a>
  <a href="https://github.com/daespasa/llamp/releases"><img alt="Descargas" src="https://img.shields.io/github/downloads/daespasa/llamp/total?color=92baff&amp;label=descargas&amp;style=flat-square"></a>
  <a href="CONTRIBUTING.es.md"><img alt="Rust + Tauri 2" src="https://img.shields.io/badge/Rust-Tauri%202-c2acff?style=flat-square"></a>
</p>

[English](README.md) · **Español**　·　[Guía de uso](docs/GUIDE.es.md)　·　[Desarrollo](CONTRIBUTING.es.md)　·　[Versiones](https://github.com/daespasa/llamp/releases)

Deja el servidor local en un panel y ejecuta las pruebas en el otro. Cambia de repositorio sin perder la sesión o abre una terminal remota junto a tu trabajo. Llamp funciona en **Linux, macOS y Windows**. La interfaz está en español y puedes usar la terminal sin cuenta de Codex.

![Llamp con proyectos agrupados, pruebas de Rust a la izquierda y el servidor local de una API a la derecha](docs/images/workspace.png)

*Llamp con proyectos de ejemplo y salida de terminal simulada. Todas las capturas usan el mismo entorno de demostración.*

## Descargas

Llamp significa *rayo* en valenciano. La última versión estable se publicó como **Termy 1.1.0**. Sus instaladores conservan el nombre original. [Compila Llamp desde el código](CONTRIBUTING.es.md) para usar la nueva imagen.

| Plataforma | [Estable · 1.1.0](https://github.com/daespasa/llamp/releases/tag/v1.1.0) |
| --- | --- |
| Ubuntu 24.04 · x64 | [Descargar .deb](https://github.com/daespasa/llamp/releases/download/v1.1.0/Termy-1.1.0-linux-amd64.deb) |
| macOS · Apple Silicon | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.1.0/Termy-1.1.0-macos-arm64.dmg) |
| macOS · Intel | [Descargar .dmg](https://github.com/daespasa/llamp/releases/download/v1.1.0/Termy-1.1.0-macos-x64.dmg) |
| Windows 10/11 · x64 | [Descargar .exe](https://github.com/daespasa/llamp/releases/download/v1.1.0/Termy-1.1.0-windows-x64.exe) |
| Sumas SHA-256 | [SHA256SUMS](https://github.com/daespasa/llamp/releases/download/v1.1.0/SHA256SUMS) |

> **Antes de instalar** · Los paquetes de Windows y macOS están sin firmar. La app de macOS también está sin notarizar. El sistema puede bloquear la instalación. [Comprueba el archivo y sigue las instrucciones de tu plataforma](docs/GUIDE.es.md#instalación).

## Tu primera sesión

1. Pulsa **Añadir carpeta** (carpeta con un signo más), elige un repositorio y asígnale un grupo.
2. Abre **Nueva sesión → Terminal**. Arranca tu servidor y pulsa **Ctrl + Mayús + D** para dividir la vista.
3. En el prompt local, pulsa **Ctrl + P** y busca una tarea del proyecto. Revisa el comando sugerido y pulsa Intro para ejecutarlo.
4. Vuelve a **Sesiones** para recuperar un proceso abierto. Con **Ctrl + R** en el prompt puedes buscar en el historial del proyecto.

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
