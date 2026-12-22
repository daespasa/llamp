# Desarrollo de Llamp

[Inicio](README.es.md) · [English](CONTRIBUTING.md) · **Español** · [Guía de uso](docs/GUIDE.es.md)

## Ejecutar la aplicación

Instala Node.js 22.13 o posterior, Rust estable y los [requisitos de Tauri 2 para tu plataforma](https://v2.tauri.app/start/prerequisites/). En Ubuntu necesitas los archivos de desarrollo de WebKitGTK 4.1. El [flujo Desktop](.github/workflows/desktop.yml) enumera los paquetes usados en Ubuntu 24.04.

```sh
git clone https://github.com/daespasa/llamp.git
cd llamp
npm ci
npm run tauri dev
```

La aplicación de escritorio ejecuta procesos reales y puede detectar perfiles locales. Usa una cuenta temporal del sistema para las demostraciones. Para trabajar con datos ficticios, sigue las pruebas de navegador que aparecen más abajo.

## Escritorio de Linux

Instala los paquetes de Ubuntu indicados en el flujo Desktop. Desde la raíz, ejecuta los comandos siguientes. Las pruebas usan una carpeta personal temporal y Xvfb. El paquete se crea en `linux/target/release/bundle/deb`.

```sh
export LLAMP_VERSION=1.5.0 LLAMP_RENDERER=rust
bash linux/build-rust.sh check
bash linux/package.sh
bash linux/test-rust.sh linux/target/release/bundle/deb/llamp_1.6.0_amd64.deb
```

La [interfaz de Linux](experiments/rust-terminal/src/desk.rs) y el renderizador de terminal se ejecutan en Rust. El navegador usa WebKitGTK en un proceso independiente. El paquete incluye los ejecutables auxiliares de fuentes y multimedia. Consulta los [criterios de prueba](experiments/rust-terminal/PARITY.md). Las variantes GTK y VTE anteriores se conservan para comparar su comportamiento.

## Dónde hacer cada cambio

| Área | Archivos principales |
| --- | --- |
| Ventana, pestañas, paneles y paleta | [main.js](src/main.js), [ui.js](src/ui.js), [style.css](src/style.css) |
| Configuración de proyectos y bienvenida | [projects.js](src/projects.js), [profile.js](src/profile.js) |
| Dispositivos SSH, traslado de sesiones y proveedores | [devices.js](src/devices.js), [session-move.js](src/session-move.js), [connections.js](src/connections.js) |
| xterm.js, integración con el prompt y bloques | [terminal.js](src/terminal.js), [bash.rc](src-tauri/src/bash.rc) |
| Procesos nativos de terminal y comandos de Tauri | [main.rs](src-tauri/src/main.rs), [remote.rs](src-tauri/src/remote.rs) |
| Historial SQLite, tareas, perfiles y cuota | [commands.rs](src-tauri/src/commands.rs), [profiles.rs](src-tauri/src/profiles.rs), [quota.rs](src-tauri/src/quota.rs) |

La vista web dibuja cada terminal con xterm.js. Rust abre una pseudoterminal mediante `portable-pty`, gestiona la entrada y los cambios de tamaño, y envía la salida a la vista. Mover una sesión cambia su agrupación y mantiene el proceso en marcha.

## Probar un cambio

Desde la raíz del repositorio, inicia la vista previa en una terminal y déjala abierta.

```sh
cargo test --locked --lib --manifest-path src-tauri/Cargo.toml
npm run build
npx vite preview --port 49152 --strictPort
```

En una segunda terminal, instala Playwright localmente y ejecuta las pruebas.

```sh
npm install --no-save --package-lock=false playwright@1.66.0
npx playwright install chromium
node tests/desktop.cjs
node tests/files.cjs
node tests/discovery.cjs
node tests/productivity.cjs
node tests/workspace.cjs
node tests/layout.cjs
node tests/browser.cjs
```

Las pruebas de navegador simulan la comunicación con el sistema nativo. Si cambias código nativo, prueba también la plataforma afectada con un perfil temporal. Indica qué sistemas has probado y qué operaciones has simulado.

## Actualizar capturas

Con la vista previa en marcha, ejecuta `node tests/screenshots.cjs`. Genera cuatro PNG en [docs/images](docs/images) con la interfaz de producción y salida de terminal simulada. Revisa las imágenes antes de incluirlas. Evita rutas personales, cuentas reales, nombres de servidores, tokens y datos de trabajo en ejemplos, capturas y registros.

## Paquetes y contribuciones

Ejecuta `npm run tauri build` para crear un paquete local. Quienes mantienen el repositorio pueden ejecutar [Desktop](https://github.com/daespasa/llamp/actions/workflows/desktop.yml) manualmente con **bundle** para generar los cuatro paquetes. La publicación se realiza por separado.

Para comunicar un fallo, incluye versión, sistema, arquitectura, comportamiento esperado, resultado y pasos mínimos para reproducirlo. En una solicitud de cambios, explica el efecto para el usuario, incluye las pruebas y actualiza ambos idiomas. Comenta las propuestas grandes en [Issues](https://github.com/daespasa/llamp/issues). Consulta los [créditos de los recursos](public/assets/README.md) antes de sustituirlos.

Usa [Conventional Commits](https://www.conventionalcommits.org/es/v1.0.0/) para los mensajes de commit. Por ejemplo, `fix(ssh): preserve the active session when moving tabs`.
