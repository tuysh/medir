# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Estado

Existe el núcleo `crates/medidas-core` (dominio, casos de uso, formato `.lum`; sin dependencias externas). La UI es `crates/medidas-gtk` (binario `medidas-lun`, `gtk4` 0.11 con feature `v4_14`, sin libadwaita; exige Rust ≥ 1.92). Aún no se ha probado en Windows.

En la UI, la lógica sin GTK (transformación de vista, geometría de trazos, detección bajo el cursor, pasos del modo guiado de la ficha, disposición y textos de la comparativa) vive en `view.rs`, `shapes.rs`, `hit.rs`, `sheet_guide.rs` y `lineup.rs` con tests; el resto de módulos solo traduce eventos a llamadas al `Editor` y repinta. Solo la imagen activa tiene textura decodificada.

Reglas de la UI que costaron fallos reales (ver también la cabecera de `ui.rs`):

- Ningún manejador de señal destruye síncronamente su propio widget ni sus ancestros: se aplaza con `refresh_later`/idle.
- Toda closure conectada a un widget captura widgets y `Ui` en débil (`glib::clone!(#[weak] …)`); una captura fuerte crea un ciclo y fuga memoria.
- Un popover creado a mano se desactiva (`set_sensitive(false)`) justo antes de `unparent()`, en el mismo idle: oculto pero aún realizado puede recibir el foco de puntero de la ventana (movimiento sintético de GTK), y un popover sin padre que siga vivo con ese foco hace que GTK 4.14 desreferencie una superficie nula en la siguiente recolocación (`calibrate.rs`).
- Nunca `if let … = state.borrow().x { state.borrow_mut() … }`: el préstamo temporal sigue vivo en el bloque y aborta.
- `refresh()` actualiza en sitio y solo reconstruye una lista si cambian sus ids; `refresh_all()` solo al abrir documento. Durante un arrastre solo se repinta el lienzo y los textos de valor.
- Operaciones compuestas van en `Editor::group` (un solo paso de deshacer); el «Deshacer» de un aviso usa `undo_action(rev)`, nunca `undo()` a ciegas.
- Pintado (`paint.rs`): la imagen activa se convierte una vez a `cairo::ImageSurface` (se suelta la textura) y toda la escena va en **un único nodo cairo con los límites enteros del lienzo completo**, fondo opaco incluido. No vuelvas a nodos de textura ni a nodos con cajas pequeñas que cambian entre fotogramas: con el renderizador cairo, el repintado parcial deja contornos de rectángulos en pantalla y la textura se reconvierte entera en cada fotograma.
- Un hijo de un `gtk::Overlay` que acepta clics los captura en toda su caja, también en sus huecos y sobre hijos que no los aceptan: el texto de ayuda y la barra del modo guiado son hijos separados del overlay, y el texto nunca acepta clics (si no, se traga los que van al lienzo). Su posición y ancho los fija `connect_get_child_position` del overlay: el texto se limita al espacio a la izquierda de la barra de zoom (con elipsis) y la fila de botones va por encima de la franja inferior; nunca se asigna a un widget menos de su ancho mínimo.
- Las etiquetas del inspector no deben pedir más ancho natural que el panel (`set_width_chars(1)` + `set_max_width_chars` + ajuste de línea): si no, seleccionar una medida ensancha el panel y desplaza el lienzo. Lo mismo dentro de un popover (`wrap_within_form` en `calibrate.rs`): una etiqueta con texto largo lo ensancha a más del doble y, donde el escritorio limita el tamaño de las ventanas emergentes, GTK lo cierra porque el contenido no cabe.
- Desplegables (`DropDown`), fallo de GTK 4.14 en X11: al cerrarse la lista, GTK sigue dando el puntero por dentro de ella, y si la ventana o el popover se redistribuye justo entonces (casi siempre: elegir una opción cambia textos o campos) la siguiente pulsación sobre lo que quede bajo el antiguo rectángulo de la lista se pierde (había que pulsar dos veces). **Todo `DropDown` pasa por `dropdown::release_pointer_when_list_closes` al crearse** (reelige el destino del puntero y destruye la superficie de la lista al cerrarse). Dentro de un popover hace falta además que `Canvas::size_allocate` pida la fase `FLUSH_EVENTS` del reloj de fotogramas tras volver a presentarlo. Los tests de interfaz no simulan clics reales: el clic perdido solo se comprueba con `xdotool` sobre Xvfb.
- Un botón de fila cuya acción reconstruye su lista (quitar, subir, bajar) pasa por `Ui::accept_row_action`: tras el primer clic otra fila ocupa su sitio bajo el puntero y el segundo clic de un doble clic actuaría sobre ella.
- Una ventana secundaria que `Ui` retiene (la comparativa) suelta su `transient_for` en el `destroy` de la principal: `destroy_with_parent` la destruye pero no la libera ni rompe el enlace mientras alguien la retenga, y al liberarse después desconectaría señales de una principal ya liberada (avisos `GLib-GObject-CRITICAL` al cerrar la app).
- Sin iconos del tema (se dibujan en `icons.rs`) y renderizador cairo por defecto (`main.rs`; `GSK_RENDERER=gl` lo revierte): ~53 MB en vacío frente a >120 MB con GL.

La app es de instancia única: si queda un proceso `medidas-lun` vivo dentro del contenedor (p. ej. tras un `timeout` que solo mató a `distrobox enter`), un segundo lanzamiento se reenvía a él y sale sin hacer nada. Mátalo antes con `distrobox enter rust -- pkill medidas-lun`.

**Plan de trabajo en curso: `TAREAS.md`** (herramientas para medir personajes, una por pull request, con sus subtareas). Léelo al retomar el trabajo y marca las casillas en el mismo commit que el código que las cumple.

Pendiente a futuro, ya previsto en el modelo y en el formato (`Calibration` y `ReferenceKind` son `#[non_exhaustive]`): corrección de perspectiva por homografía, puntos de fuga, escala por datos de cámara.

## Qué es

Aplicación de escritorio en Rust para tomar medidas de cualquier cosa, con foco en **personajes** (alturas, proporciones, comparativas). Requisitos que mandan sobre cualquier decisión de diseño:

1. **Mínimo consumo de RAM.** Es un criterio de aceptación, no un deseo: justifica cada dependencia nueva, evita copias de imágenes en memoria, cachés sin límite y runtimes pesados (nada de webviews ni async runtime si no hace falta).
2. **Multiplataforma: Linux y Windows.** No usar APIs exclusivas de una plataforma sin alternativa; rutas siempre con `std::path`, nunca separadores escritos a mano.
3. **Formato de archivo propio con extensión `.lum`** para guardar localmente. Debe llevar número de versión desde el primer día para poder migrar.
4. **Muchas herramientas de medición** que hagan fácil medir. Cada herramienta nueva debe poder añadirse sin tocar las existentes.
5. **UI intuitiva inspirada en las Apple Human Interface Guidelines**: claridad, jerarquía visual, una acción principal por vista, feedback inmediato, deshacer en vez de diálogos de confirmación, atajos de teclado coherentes, revelado progresivo de opciones avanzadas.

Toolkit: **GTK 4** (`gtk4-rs`), elegido por el dueño para cubrir Linux y Windows.

## Entorno: distrobox `rust`

Todo se compila, prueba e instala **dentro del distrobox `rust`** (Ubuntu 24.04). No instales toolchains ni librerías en el host. Las dependencias de sistema se instalan ahí con `sudo apt-get` (sudo sin contraseña).

Usa siempre el script `./cargo-box` (desde la raíz): ejecuta el cargo de rustup del contenedor, y funciona igual lanzado desde el anfitrión que desde dentro del contenedor. `distrobox enter rust -- cargo` a secas no encuentra cargo (el de rustup solo está en el PATH de las shells de inicio de sesión; el cargo 1.75 de apt se desinstaló).

**Máquina con poca RAM (7 GB, 14 hilos): una ejecución local congeló el sistema entero.** Reglas obligatorias:

- Un solo cargo o script de tests a la vez en toda la máquina. Nunca dos subagentes compilando o probando en paralelo; si uno compila, los demás solo leen.
- `./cargo-box` limita la compilación a 4 trabajos (`CARGO_BUILD_JOBS`); no lo subas.
- Nada de pruebas «bajo carga», bucles de repetición de tests ni generadores de carga en local. La robustez frente a máquinas lentas se comprueba en GitHub Actions.
- No dejes procesos huérfanos: antes de terminar, comprueba que no queda ningún `cargo`, test ni `medidas-lun` vivo en el contenedor.
- Lo pesado (suite de interfaz completa, AppImage, release) va preferentemente a GitHub Actions; en local, solo los tests concretos que hagan falta.

```bash
./cargo-box build
./cargo-box run
./cargo-box test
./cargo-box test nombre_del_test      # un solo test
./cargo-box test -p <crate>           # un solo crate
./cargo-box clippy --all-targets -- -D warnings
./cargo-box fmt --all
```

Tests de interfaz (`crates/medidas-gtk/src/gui_tests.rs`): abren una ventana real, están marcados `#[ignore]` y deben ejecutarse uno por proceso (GTK admite un solo hilo). El script los lanza todos y falla también si aparece algún `Gtk-CRITICAL`:

```bash
distrobox enter rust -- bash -l scripts/gui-tests.sh
./cargo-box test -p medidas-gtk -- --ignored --exact gui_tests::<nombre>   # uno solo
```

`distrobox enter rust -- bash -lc '...'` rompe el entrecomillado cuando el comando lleva comillas o pipes. Para algo más complejo que un comando simple, escribe un script y ejecútalo con `distrobox enter rust -- bash -l ruta/al/script.sh`.

GTK disponible en el contenedor es el de Ubuntu 24.04 (4.14): no actives features de `gtk4-rs` para versiones posteriores.

## Empaquetado

- **Versión**: única fuente `[workspace.package] version` del `Cargo.toml` raíz; `scripts/version.sh` la imprime y con `--check vX.Y.Z` falla si la etiqueta no coincide (lo usa `release.yml`).
- **AppImage**: `distrobox enter rust -- bash -l scripts/build-appimage.sh` → `dist/Medidas_Lun-<versión>-x86_64.AppImage`. linuxdeploy (solo bibliotecas y RPATH) + AppDir y `AppRun` propios + appimagetool con runtime type2; herramientas con versión fija y SHA-256 en el script. Sin plugin GTK de linuxdeploy (sin versiones, fuerza X11, mete librsvg). El `AppRun` genera `loaders.cache` de gdk-pixbuf por montaje en `$XDG_RUNTIME_DIR` (exige rutas absolutas) y aísla GTK/GIO de los módulos del anfitrión. Sin FUSE: `APPIMAGE_EXTRACT_AND_RUN=1`. Requiere glibc ≥ 2.39 en el anfitrión (se compila en Ubuntu 24.04).
- **Windows**: `scripts/build-windows.sh` en MSYS2 UCRT64 (Rust de MSYS2, no rustup: mismo CRT y gcc que GTK). Carpeta plana `dist/medidas-lun-windows/` (exe + DLL + `lib/gdk-pixbuf-2.0` + `share/glib-2.0/schemas` + `share/locale/es`) y zip. Las dependencias se resuelven por nombre leyendo las importaciones con `objdump -p` (prefijo de MSYS2 → se copia; System32 o `api-ms-*` → del sistema; no se recorren DLL de Windows) y una comprobación final exige que toda DLL importada por un binario del paquete esté en él o en Windows. No usar `ntldd -R`: busca en su propio directorio (`/ucrt64/bin`), recorre DLL de Windows y falló en la primera ejecución real. `build.rs` incrusta icono y versión con `windres` solo al compilar para Windows-gnu; el `.ico` se regenera del SVG con `rsvg-convert` + `icotool` (icoutils). En Windows no hay instancia única: `main.rs` desactiva D-Bus (evita lanzar `gdbus.exe`).
- **Workflows**: `.github/workflows/ci.yml` (fmt, clippy, tests y tests de interfaz con Xvfb en Ubuntu; `cargo check` con el Rust mínimo; tests de `medidas-core` en Windows) y `release.yml` (manual o etiqueta `v*`; artefactos y, con etiqueta, GitHub Release).
- **Probado en local**: el script del AppImage, el arranque del AppImage (Wayland y Xvfb), el cargador GIF empaquetado, `build.rs` contra el destino Windows con `windres` cruzado, `cargo check -p medidas-core --target x86_64-pc-windows-gnu`, actionlint y shellcheck. En GitHub ya pasan CI entero (incluido `medidas-core` en Windows) y el AppImage del workflow Release; el paquete de Windows sigue pendiente de una ejecución con éxito.

## Arquitectura

Hexagonal, **sin exceso de abstracciones**. Regla práctica: un trait (puerto) solo existe si hay una frontera real de E/S o más de una implementación prevista; lo demás son funciones y tipos concretos.

- **Dominio** — medidas, unidades, escalas, herramientas de medición y su geometría. Rust puro, sin GTK ni E/S. Aquí vive casi toda la lógica y casi todos los tests.
- **Aplicación** — casos de uso (abrir/guardar documento, aplicar herramienta, deshacer/rehacer) y los pocos puertos necesarios (p. ej. persistencia del documento).
- **Adaptadores** — lectura/escritura del formato `.lum`; la UI GTK como adaptador de entrada.

La dependencia va siempre hacia dentro: la UI y la persistencia conocen al dominio, nunca al revés. El dominio y la aplicación deben poder compilarse y testearse sin GTK instalado (separarlos en un crate propio dentro de un workspace lo garantiza).

Puntos del núcleo que no se ven leyendo un solo archivo:

- **Toda modificación pasa por `app::Editor`** (los mutadores del dominio son `pub(crate)`): así todo entra en el historial de deshacer. El historial guarda diferencias (`Change` y su inverso), nunca copias del documento; los bytes de imagen se comparten con `Arc` (`ImageBytes`).
- **El núcleo no decodifica imágenes**: guarda los bytes PNG/JPEG originales; la UI decodifica solo la imagen activa.
- **Calibración = conjunto de referencias por imagen** (segmento o camino + longitud real con tolerancia). La escala se combina al vuelo y todo resultado lleva margen ± (`Quantity`, `Estimate`). Unidades personalizadas («cabezas») y unidad de visualización son por imagen.
- **Herramientas = enum `Shape`**, un módulo por herramienta en `domain/tools/`. Añadir una: módulo nuevo + variante + brazos de `match` (incluido el códec `.lum`, con un tipo de registro nuevo). Hoy: distancia, polilínea, ángulo, altura, anchura, rectángulo, regla de cabezas (coronilla, mentón, suelo → cabezas, estatura y canon más parecido), ficha (`Sheet`: puntos del cuerpo con nombre, `Landmark`; coronilla y suelo obligatorios, el resto opcionales → estatura, cabezas, hombros, torso, brazo, pierna y proporciones; con el punto más alto `Top` y la planta `Sole` da además altura total y extras de arriba y de abajo, y el cuerpo se mide de la coronilla a la base, que es la planta si está y si no el suelo), contorno (`Girth`: dos bordes del cuerpo + zona `GirthZone` + enlace opcional a otra medida de longitud que da la profundidad → perímetro estimado como elipse; sin enlace la profundidad se supone por zona y el resultado lo dice) y proporción. Regla y ficha cuentan como longitud por su estatura (en la ficha, la del cuerpo); el contorno solo cuenta como longitud en proporciones. Una medida puede depender de otras (proporción, contorno): si la otra se borra queda pendiente con error hasta que se deshaga, y `Shape::raw` recibe la imagen para comparar escalas. `Landmark::ALL` es el orden de almacenamiento (sus bits van al archivo: solo se añade al final); el orden en que la guía pide los puntos es `Landmark::GUIDE`.
- **Comparativa = lista ordenada del documento** (`Document::lineup`, hasta `MAX_LINEUP` medidas que cuentan como longitud, sin repetidos; la primera es la referencia). No es una herramienta ni pertenece a una imagen. `Document::compare` da cada altura en una unidad real común (la de la imagen de la referencia, o cm) con su diferencia y su razón respecto a la referencia: dos medidas de la misma imagen comparten la escala, las de imágenes distintas se tratan como independientes. Borrar una medida o una imagen no toca la lista: la entrada queda pendiente con error, igual que en proporciones y contornos. En la UI es una ventana secundaria (`compare.rs`) que se crea al abrirla por primera vez, no decodifica imágenes y solo se actualiza si está visible.
- **`.lum`**: mágico + versión + registros `tipo+longitud+carga` + CRC-32. Versión actual: 6. Desde la 6, tras las imágenes van registros de documento (el primero, la comparativa), y la 6 solo se exige si la comparativa no está vacía. Un tipo de registro nuevo exige subir la versión: un único lector (`adapters/lum/body.rs`) lee todas, con una tabla (`shape_since`) que dice desde qué versión existe cada registro. Una forma puede exigir además una versión según su contenido (`shape_version`: la ficha pide la 4 solo si usa `Top` o `Sole`). Al guardar se escribe la versión mínima que el documento necesita (`min_version`), para que lo abran versiones anteriores de la app si no usa nada nuevo. Solo si una versión cambiara la disposición del cuerpo haría falta ramificar por versión. `tests/fixtures/v1-completo.lum` … `v5-completo.lum` son archivos reales escritos por versiones anteriores: no los regeneres con el código actual; al subir de versión, añade el de la versión que se deja atrás.

## Forma de trabajo: orquestador + subagentes

La sesión principal es **solo orquestadora**: planifica, reparte, integra y decide; escribe muy poco código por sí misma. El código lo hacen los subagentes definidos en `.claude/agents/`:

| Subagente | Modelo | Para qué |
|---|---|---|
| `codificador-opus` | Opus 5.5 | Trabajo difícil: diseño del dominio, formato de archivo, geometría de herramientas, rendimiento/memoria, piezas que cruzan capas. |
| `codificador-sonnet` | Sonnet 5.5 | Implementación bien acotada: widgets y vistas GTK, herramientas que siguen un patrón ya establecido, refactors mecánicos. |
| `puntual-haiku` | Haiku 5.5 | Tareas muy concretas y pequeñas: renombrar, ajustar un texto, un cambio de una línea, buscar un dato. |
| `verificador-opus` | Opus 5.5 | Revisa lo que entregan los codificadores y escribe/ejecuta tests. No implementa funcionalidades. |

Commits y pull requests:

- Mensaje de commit `área: descripción`, en español. Termina con la etiqueta del kernel de Linux para commits asistidos por IA, una línea por modelo que haya escrito código: `Assisted-by: Claude:<id-del-modelo>` (p. ej. `Assisted-by: Claude:claude-opus-5-5`). Sin `Co-Authored-By` y sin `Signed-off-by` (ese solo lo añade una persona).
- Sin URL de la sesión, ni en los commits ni en la descripción de los pull requests.
- Un pull request por función de `TAREAS.md`, en borrador hasta que esté completa.

Pautas de orquestación:

- Cada encargo debe ser autosuficiente: objetivo, archivos implicados, capa a la que pertenece, criterio de terminado. El subagente no ve la conversación.
- Tareas independientes se lanzan en paralelo, pero nunca dos codificadores sobre los mismos archivos.
- Todo cambio no trivial pasa por `verificador-opus` antes de darse por terminado.
