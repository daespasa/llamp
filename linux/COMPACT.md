# Llamp on Linux · CPU terminal

The experimental desktop uses the same workspace, projects, preferences, integrations, file viewers, browser and command tools as the Linux release. Only the terminal widget and its PTY adapter change. The GTK host runs Python. A Rust extension in the same process parses terminal output, draws rows, caches glyphs and compresses scrollback. No renderer process runs per tab. Browser content still uses WebKit on demand.

From the linux directory, use the regular Linux development dependencies, Rust stable, Python 3.11 or newer, PyGObject, Pycairo, the GTK 3 Cairo bindings, pkg-config and libzstd-dev.

```sh
bash build-compact.sh
LLAMP_RENDERER=compact bash test.sh
bash compare.sh target/measurements
```

The tests use temporary profiles, Xvfb and xdotool. The comparison also needs python3-psutil. It alternates VTE and the CPU renderer over three pairs, records PSS of the application and its children at 36 checkpoints, and writes PSS-samples.json and USS-samples.json. USS counts only private pages. The paired column reports the median of the three within-pair differences. Each reading includes the test harness and all features loaded so far. The restore checkpoint waits for both projects to have independent, responsive shells. A separate test waits for both shells, sends 31,000 lines and verifies the next command block. Always examine regressions and repeat small differences on the target hardware.

For a real session, close the regular application before running `./llamp-compact`. It reads and saves the same profile. The default launcher remains on VTE. To stage a Debian package, first build the optional native helper with `cargo build --locked --release --features native --bins`, then use `LLAMP_RENDERER=compact bash package.sh`. Installing it would replace the regular package.

To benchmark the two launchers independently of the test harness, use the [headless lab](../experiments/rust-terminal/README.md) dependencies and run the following from the lab directory.

```sh
./compare-desktop.sh /path/to/regular/llamp /path/to/llamp-compact target/desktop
```

This uses synthetic HTTP logs, checks the five Bash PIDs and records 30,000 lines per tab. Producer timings measure when the shell finishes writing, not display latency. The standalone lab excludes the desktop and must be reported separately. Archived rows retain their original line breaks. Complex scripts, IMEs, remote programs, live accounts and platform-specific shortcuts need additional validation before release.

## Escritorio experimental en Linux

Los dos motores comparten la aplicación GTK y el perfil. El motor nuevo dibuja la terminal en Rust y guarda hasta 30.000 filas por pestaña en memoria. Comprime el texto y los cambios de estilo por separado para buscar sin descomprimir los colores y enlaces. Al cambiar el ancho, las filas archivadas mantienen sus saltos de línea.

Los primeros tres comandos compilan, prueban y comparan los dos motores con perfiles temporales. Para abrir tu perfil habitual cierra antes Llamp y ejecuta `./llamp-compact`. El paquete experimental sustituiría al estable si lo instalases. La versión normal sigue usando VTE.

Las 36 mediciones incluyen la aplicación, la propia prueba y los procesos hijos. Son puntos de un recorrido acumulativo. La prueba independiente compara ambos lanzadores con cinco procesos Bash distintos y 150.000 líneas de ejemplo. El tiempo de escritura del proceso no mide cuándo termina de pintarse la pantalla. Las cifras del prototipo sin escritorio se presentan por separado. Quedan por validar cuentas reales, escritura compleja, aplicaciones remotas y las demás plataformas.

For a strict comparison run `python3 compare.py target/measurements PSS --require-lower` after the paired suites. It returns a nonzero exit code if any checkpoint fails to improve both the independent medians and the median paired difference. Repeat with USS to examine private memory. A single run is not a statistical guarantee.

Para comprobar cada función, ejecuta `python3 compare.py target/measurements PSS --require-lower`. La prueba falla si algún punto empata o empeora en cualquiera de las dos comparaciones. Para la memoria privada sustituye PSS por USS.

## Startup and widget measurements

On subsequent launches the compact renderer opens one local Bash PTY while GTK loads fonts and builds the window. Only the selected project's normal shell can claim it. Restored tabs use their own PTYs. New profiles, reactivation of an existing window, SSH and agent launches do not trigger this optimization.

Quota rings are drawn at their final size by Rust. Search scans pages of up to 256 rows in either direction. Copying streams the rows into one string without materializing the full scrollback in Python. Selection offsets refer to Unicode characters. Wide and combining glyphs can occupy a different number of screen columns.

Use two extracted compact package directories for the widget benchmark and three executable paths for the startup benchmark. The latter runs under a private Xwayland display with all six possible launcher orders.

```sh
# From linux/
./compare-widgets.sh /path/to/previous/usr/lib/llamp /path/to/current/usr/lib/llamp
cd ../experiments/rust-terminal
./headless.sh ./startup.sh /path/to/stable /path/to/previous /path/to/current
```

The startup benchmark records the first Bash signal, detection of a visible window after that signal and a completed keyboard command. The command must report the original shell PID. Times include test input and display-server scheduling. The widget benchmark reports median elapsed microseconds and process memory after each operation. It uses synthetic quota data and 29,990 repeated rows. These snapshots are distinct from the full desktop measurements.

## Arranque y componentes de la interfaz

En perfiles ya configurados se inicia una única sesión Bash local del proyecto seleccionado mientras GTK prepara la ventana. Las demás pestañas reciben su propio proceso. El arranque anticipado no lanza agentes ni conexiones SSH.

Los comandos anteriores comparan los indicadores de cuota, la búsqueda y la copia de texto, además del inicio del escritorio. La prueba de arranque mide por separado la señal de Bash y la respuesta a una orden enviada con el teclado. Comprueba que responde el mismo proceso. Los tiempos dependen de la carga del equipo. Las pruebas usan datos sintéticos.
