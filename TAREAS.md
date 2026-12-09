# Tareas: herramientas para medir personajes

Plan de trabajo de las funciones nuevas. Sirve para retomar el trabajo entre
sesiones y para ver de un vistazo qué falta.

**Reglas**

- Una función = un pull request. No se empieza la siguiente hasta abrir el PR
  de la anterior.
- Una función está terminada cuando todas sus casillas están marcadas, pasan
  `fmt`, `clippy -D warnings`, `cargo test` y `scripts/gui-tests.sh`, y se revisó la implementación.
- Al marcar una casilla se hace en el mismo commit que el código que la
  cumple. Si al implementar aparece una subtarea nueva, se añade aquí.
- Las subtareas de las funciones aún no empezadas son una previsión: se
  afinan al empezarlas.

**Estado**

| # | Función | Estado | PR |
|---|---------|--------|----|
| 1 | Regla de cabezas | Hecha | #3 |
| 2 | Ficha guiada del personaje | Hecha | #4 |
| 3 | Altura con y sin extras | Hecha | #6 |
| 4 | Contorno estimado (busto, cintura, cadera) | Hecha | #8 |
| 5 | Comparativa entre personajes | Hecha | #11 |
| 6 | Líneas guía y niveles | Hecha | #12 |
| 7 | Círculo/elipse y división de segmentos | Hecha | #13 |
| 8 | Exportar la ficha | Hecha | #14 |

Fuera de esta lista, ya previsto en `AGENTS.md`: corrección de perspectiva
(homografía, puntos de fuga, datos de cámara).

---

## 1. Regla de cabezas

Tres clics (coronilla, mentón, planta de los pies). La app dibuja las
divisiones cabeza a cabeza sobre el personaje, dice cuántas cabezas mide, su
estatura y el canon al que más se parece.

**Diseño**

- Herramienta nueva `ToolKind::HeadRuler` / `Shape::HeadRuler`, módulo
  `domain/tools/head_ruler.rs`. Puntos: `[coronilla, mentón, suelo]`.
- El eje es coronilla→suelo; la cabeza es la proyección del mentón sobre ese
  eje (sirve también con personajes inclinados).
- Resultado: `cabezas ± margen`, estatura y alto de cabeza en la unidad de la
  imagen.
- Registro `.lum` nuevo ⇒ versión de formato 2; los archivos de la versión 1
  se siguen abriendo y un documento sin reglas se sigue guardando como v1.

**Núcleo (`medidas-core`)**

- [x] `HeadRuler`: construcción, validación (mentón entre coronilla y suelo,
      cabeza de longitud > 0), `points`/`set_point`.
- [x] Cálculo: cabezas, estatura y cabeza en píxeles, con propagación del
      error de marcado (la coronilla es común a las dos longitudes).
- [x] `RawReading`/`Reading` para la regla y su texto
      (`7,2 cabezas ± 0,2 · 165 cm ± 3`).
- [x] La regla cuenta como longitud (su estatura) para proporciones,
      unidades personalizadas y transferencia de escala.
- [x] `Canon::nearest(cabezas)`: canon fijo más parecido.
- [x] `.lum` versión 2: registro de la regla, lectura de v1 intacta, un v1
      con el registro nuevo se rechaza.
- [x] Tests: geometría, errores, deshacer/rehacer por `Editor`, ida y vuelta
      `.lum` v2 y lectura de un archivo v1.
- [x] Al guardar se escribe la versión mínima que el documento necesita: sin
      reglas sigue saliendo como v1 y lo abre una versión anterior de la app.
- [x] Archivo v1 real (generado con el código anterior) como fixture de test.
- [x] `estimate_stature` y `height_in_heads` usan la cabeza de la regla, no
      su estatura, cuando la regla hace de «cabeza».

**Interfaz (`medidas-gtk`)**

- [x] Herramienta en la paleta: icono dibujado en `icons.rs`, atajo `K`,
      textos de ayuda por punto (coronilla, mentón, suelo).
- [x] Trazos en `shapes.rs`: eje, marca de cada cabeza, guía del mentón;
      ancla de la etiqueta. Con tests.
- [x] Pintado y tiradores: se selecciona y se arrastran sus tres puntos
      (`hit.rs`, `paint.rs`).
- [x] Inspector: fila con el resultado y, al seleccionarla, el canon más
      parecido.
- [x] Test de interfaz: tres clics crean la regla; deshacer la quita.

**Cierre**

- [x] Verificación independiente (verificador): apta; sus observaciones
      están aplicadas.
- [x] `AGENTS.md` al día (herramientas, versión del formato).
- [x] Pull request abierto.

---

## 2. Ficha guiada del personaje

La app pide los puntos del cuerpo uno a uno, por su nombre, y saca de una
vez la ficha: estatura, cabezas, ancho de hombros, torso, brazo, pierna y
sus proporciones.

**Diseño**

- Una sola medida: `ToolKind::Sheet` / `Shape::Sheet`, módulo
  `domain/tools/sheet.rs`. Se guarda, se deshace y se arrastra como una sola
  cosa.
- Puntos con nombre (`Landmark`), en el orden en que se piden: coronilla y
  suelo (obligatorios: definen el eje y la estatura); después, opcionales,
  mentón, un hombro, el otro hombro, codo y muñeca de ese brazo, cintura,
  entrepierna y rodilla. Cualquier opcional se puede saltar y la ficha da lo
  que pueda.
- Las alturas (mentón, hombros, cintura, entrepierna, rodilla) se miden
  proyectadas sobre el eje coronilla→suelo; el brazo es el camino
  hombro→codo→muñeca; el ancho de hombros es la distancia entre hombros.
- Cuenta como longitud por su estatura, igual que la regla de cabezas.
- Registro `.lum` nuevo ⇒ versión de formato 3.

**Núcleo (`medidas-core`)**

- [x] `Landmark` (nombre para mostrar, orden de la guía, cuáles son
      obligatorios) y `Sheet` con puntos opcionales; `points`/`set_point`.
- [x] Medidas derivadas con margen: estatura, cabeza, cabezas, ancho de
      hombros, altura de hombros, torso, brazo, pierna, muslo y pantorrilla.
- [x] Proporciones: pierna/estatura, brazo/estatura, hombros en cabezas.
- [x] `ToolInput` para herramientas guiadas y constructor de la ficha.
- [x] `RawReading`/`Reading` de la ficha y su texto resumido
      (`172 cm ± 3 · 7,2 cabezas ± 0,2`).
- [x] `.lum` versión 3: registro de la ficha (máscara de puntos + puntos);
      v1 y v2 se siguen abriendo; sin ficha se escribe la versión mínima.
- [x] Tests: geometría, puntos saltados, errores, deshacer/rehacer por
      `Editor`, ida y vuelta `.lum`, registros dañados.

**Interfaz (`medidas-gtk`)**

- [x] Herramienta en la paleta: icono, atajo `F`.
- [x] Modo guiado: el texto de ayuda nombra el punto que toca; botones y
      teclas para saltar, retroceder y terminar.
- [x] Trazos en `shapes.rs`: eje, marcas de nivel, línea de hombros, brazo;
      con tests.
- [x] Vista previa del esqueleto mientras se marcan los puntos.
- [x] Tiradores: se selecciona y se arrastra cada punto.
- [x] Inspector: tabla de la ficha al seleccionarla, actualizada en sitio al
      arrastrar.
- [x] Tests de interfaz: flujo completo, saltar puntos, retroceder, deshacer.
- [x] La barra del modo guiado no se monta sobre los controles de zoom y el
      panel derecho no cambia de ancho al seleccionar una ficha o una regla.
- [x] El texto de ayuda y el espacio junto a los botones dejan pasar los
      clics al lienzo; un clic repetido en el mismo sitio no marca otro punto.

**Cierre**

- [x] Verificación independiente (verificador): apta; sus observaciones
      están aplicadas.
- [x] `AGENTS.md` al día (herramientas, versión del formato).
- [x] Pull request abierto.

## 3. Altura con y sin extras

Dos lecturas de la altura: la del cuerpo (coronilla real a planta del pie) y
la total (con pelo, cuernos o sombrero por arriba y tacón o plataforma por
abajo), y cuánto añade cada extra.

**Diseño**

- Es una ampliación de la ficha, no una herramienta aparte: dos puntos
  opcionales nuevos, `Landmark::Top` («el punto más alto») y
  `Landmark::Sole` («la planta del pie, sin calzado»). Se piden justo después
  de la coronilla y el suelo, así que el camino corto es: coronilla, suelo,
  punto más alto, Intro.
- Con `Sole`, el cuerpo se mide de la coronilla a la planta: la estatura, las
  cabezas y todas las alturas de la ficha pasan a referirse a la planta, y el
  suelo solo aporta el extra del calzado.
- Valores nuevos: altura total, extra de arriba y extra de abajo.
- La ficha sigue contando como longitud por su estatura (la del cuerpo), y
  esa es la que se usa al calibrar a partir de la medida.
- El orden de la guía deja de coincidir con el orden canónico de los puntos
  (los bits del archivo no cambian).
- Una ficha que usa los puntos nuevos exige la versión 4 del `.lum`; las
  demás se siguen guardando como v3.

**Núcleo (`medidas-core`)**

- [x] `Landmark::Top` y `Landmark::Sole`; orden de la guía separado del
      orden canónico; textos de los puntos revisados.
- [x] Eje del cuerpo coronilla→planta cuando hay `Sole`; todo lo existente
      se mide sobre él.
- [x] Altura total, extra de arriba y extra de abajo, con margen; filas
      nuevas en la lectura y texto resumido con la altura total.
- [x] La referencia desde la medida y la transferencia de escala usan la
      estatura del cuerpo.
- [x] `.lum` versión 4: la versión mínima depende de los puntos usados;
      v1, v2 y v3 se siguen abriendo; fixture v3 real.
- [x] Tests: geometría con y sin cada extra, extras mal colocados, márgenes,
      `Editor`, ida y vuelta `.lum`, registros dañados.

**Interfaz (`medidas-gtk`)**

- [x] La guía pide los puntos nuevos en su sitio («Ficha · 3 de 12…») y se
      pueden saltar.
- [x] Trazos: prolongaciones del eje hasta el punto más alto y hasta el
      suelo, con sus marcas; vista previa incluida. Con tests.
- [x] La tabla del inspector muestra las filas nuevas.
- [x] Tests de interfaz: camino corto (coronilla, suelo, punto más alto,
      Intro) y ficha con los doce puntos.
- [x] El texto de ayuda más largo no se monta sobre los controles de zoom.
- [x] La fila de botones del modo guiado va por encima de la franja
      inferior y no se cruza con la barra de zoom en ventanas estrechas.

**Cierre**

- [x] Verificación independiente (verificador): apta; sus observaciones
      están aplicadas.
- [x] `AGENTS.md` al día.
- [x] Pull request abierto.

**Pendiente conocido**

- Una planta (o un suelo) marcada muy arriba deja vacíos casi todos los
  valores, pero brazo/estatura sigue saliendo con un número absurdo y sin
  aviso. Convendría avisar cuando un punto queda claramente fuera de sitio.

## 4. Contorno estimado (busto, cintura, cadera)

Estima un perímetro del cuerpo a partir de su ancho de frente, tratando la
sección como una elipse. Es una **estimación**: una imagen plana no contiene
el contorno.

**Diseño**

- Herramienta nueva `ToolKind::Girth` / `Shape::Girth` («Contorno»), módulo
  `domain/tools/girth.rs`. Dos clics: los dos bordes del cuerpo a esa altura.
- Cada contorno lleva una **zona** (`GirthZone`): busto, cintura, cadera o
  extremidad/cuello.
- La **profundidad** sale de una de dos fuentes:
  - por defecto, se **supone** como una proporción profundidad/ancho propia
    de la zona, con una tolerancia amplia; el resultado lo dice;
  - si se **enlaza** con otra medida de longitud (típicamente una anchura
    tomada en una vista de perfil, de la misma imagen o de otra calibrada),
    se usa esa profundidad real.
- Perímetro por la aproximación de Ramanujan, con margen: error de marcado,
  tolerancia de la profundidad supuesta y un término por no ser el cuerpo
  una elipse exacta.
- El contorno cuenta como longitud (su perímetro) en proporciones
  (cintura/cadera), pero no sirve de referencia ni de unidad.
- Resumen «B-C-C» de la imagen cuando hay busto, cintura y cadera.
- Registro `.lum` nuevo ⇒ versión de formato 5.

**Núcleo (`medidas-core`)**

- [x] `GirthZone` (nombre y proporción supuesta con su tolerancia) y `Girth`
      (dos puntos, zona, enlace opcional a una medida de profundidad).
- [x] Perímetro de elipse con propagación de error; el resultado indica si
      la profundidad es supuesta.
- [x] Profundidad enlazada: misma imagen o imagen distinta calibrada; errores
      claros si la medida enlazada falta, no es una longitud o no se puede
      comparar.
- [x] `Editor`: crear el contorno, cambiar su zona y su enlace de
      profundidad (deshacer incluido).
- [x] `RawReading`/`Reading` y su texto (`Cintura ≈ 68 cm ± 6 (profundidad
      supuesta)`); cuenta como longitud en proporciones.
- [x] Resumen B-C-C de una imagen.
- [x] `.lum` versión 5: registro del contorno; versiones anteriores intactas;
      fixture v4 real.
- [x] Tests: geometría, márgenes, enlace (misma y distinta imagen, borrado y
      deshecho), `Editor`, ida y vuelta `.lum`, registros dañados.

**Interfaz (`medidas-gtk`)**

- [x] Herramienta en la paleta: icono, atajo `N`, textos de ayuda.
- [x] Zona por defecto según lo que falte en la imagen (busto → cintura →
      cadera → extremidad), para sacar B-C-C con tres pares de clics.
- [x] Trazos: segmento del ancho y óvalo que sugiere el contorno; con tests.
- [x] Inspector: zona, origen de la profundidad (supuesta o medida
      enlazada), ancho y profundidad usados, y aviso de que es una
      estimación.
- [x] Línea B-C-C en el inspector.
- [x] Tests de interfaz: crear, cambiar zona, enlazar profundidad, deshacer.

**Cierre**

- [x] Verificación independiente (verificador): apta; sus observaciones
      están aplicadas.
- [x] `AGENTS.md` al día.
- [x] Pull request abierto.

**Pendiente conocido**

- Las proporciones profundidad/ancho supuestas son valores aproximados de
  un cuerpo adulto real; un personaje estilizado puede apartarse bastante.
  Convendría poder ajustarlas (por ejemplo, por canon).
- Los contornos se llaman «Contorno N»; podrían tomar el nombre de su zona.

## 5. Comparativa entre personajes

Varios personajes, incluso de imágenes distintas, lado a lado a la misma
escala, con suelo común y la diferencia de altura.

**Diseño**

- Un **personaje** de la comparativa es una medida que cuenta como longitud:
  altura, distancia, polilínea, o la estatura de una regla de cabezas o de
  una ficha. Puede estar en cualquier imagen; una imagen puede aportar
  varios (una lámina con varios personajes).
- La comparativa es una **lista ordenada del documento** (`Lineup`), sin
  repetidos. El primero de la lista es la **referencia**: las diferencias se
  dan respecto a él. Reordenar cambia la referencia.
- Se modifica solo por `Editor` (añadir, quitar, mover), con deshacer.
- Si la medida de una entrada se borra (o su imagen), la entrada **queda
  pendiente con error** hasta que se deshaga o se quite, igual que en
  proporciones y contornos.
- Las alturas salen en una **unidad real común**: la de visualización de la
  imagen de la referencia si es una unidad de longitud real; si no, cm. Una
  imagen sin calibrar no se puede comparar: su fila lo dice.
- Cada fila: nombre, altura ± margen, diferencia con la referencia ± margen
  y porcentaje. El margen de la diferencia tiene en cuenta que dos medidas
  de la misma imagen comparten la escala.
- Si la medida conoce la cabeza (regla de cabezas, ficha con mentón), la
  fila la lleva para dibujarla.
- `.lum`: registro nuevo de documento ⇒ versión de formato 6, que solo se
  exige si la comparativa no está vacía.
- Vista: ventana secundaria «Comparativa» con un dibujo (suelo común, una
  barra por personaje a escala, cabeza marcada, nombre, altura y diferencia)
  y la lista para reordenar y quitar. No decodifica ninguna imagen.

**Núcleo (`medidas-core`)**

- [x] `Lineup` en `Document`: lista ordenada de medidas, sin repetidos; solo
      admite medidas que cuentan como longitud (un contorno no).
- [x] `Editor`: añadir, quitar y mover entradas, con deshacer.
- [x] Lectura de la comparativa: unidad común, altura de cada entrada,
      diferencia y porcentaje respecto a la referencia, con margen (escala
      compartida en la misma imagen); cabeza cuando se conoce.
- [x] Errores por fila: medida borrada, imagen sin calibrar, medida
      degenerada. Una fila con error no impide las demás; si la referencia
      falla, no hay diferencias.
- [x] `.lum` versión 6: registro de la comparativa; versiones anteriores
      intactas; fixture v5 real.
- [x] Tests: lista (repetidos, tipos no admitidos), `Editor` (deshacer y
      rehacer), lectura (misma y distinta imagen, márgenes, sin calibrar,
      borrado y deshecho), ida y vuelta `.lum`, registros dañados.

**Interfaz (`medidas-gtk`)**

- [x] Inspector: «Añadir a la comparativa» / «Quitar de la comparativa» en
      las medidas que cuentan como longitud.
- [x] Botón «Comparativa» en la cabecera (icono propio) y atajo; abre la
      ventana secundaria.
- [x] Geometría del dibujo sin GTK (escala común, suelo, barras, cabeza,
      rótulos que no se pisan), con tests.
- [x] Ventana: dibujo en un único nodo cairo y lista con mover arriba/abajo
      y quitar; estado vacío que explica cómo añadir personajes; filas con
      error legibles.
- [x] La ventana se actualiza con cada cambio del documento (también
      deshacer) y se reconstruye al abrir otro documento.
- [x] Tests de interfaz: añadir desde el inspector, reordenar, quitar,
      deshacer, medida borrada.

**Cierre**

- [x] Verificación independiente (verificador): apta; sus observaciones
      están aplicadas.
- [x] `AGENTS.md` al día.
- [x] Pull request abierto.

**Pendiente conocido**

- El dibujo son barras a escala, no la silueta de cada personaje. Recortar
  cada personaje de su imagen exigiría decodificar las imágenes de una en
  una y guardar miniaturas.
- Si una imagen se calibró transfiriendo la escala desde otra, sus escalas
  están relacionadas, pero la comparativa las trata como independientes: el
  margen de la diferencia sale algo mayor de lo necesario.
- Una entrada cuya medida se borró se queda en la lista como «Medida
  borrada» hasta que se quita a mano o se deshace el borrado.

## 6. Líneas guía y niveles

Horizontal o vertical que cruza toda la imagen para comparar niveles (ojos,
hombros) y línea de suelo.

**Diseño**

- Una **guía** es un elemento propio de la imagen, no una medida: orientación
  (horizontal o vertical), posición en píxeles de imagen y nombre («Guía 1»,
  editable). Cruza la imagen entera.
- Una guía horizontal de la imagen puede marcarse como **suelo** (como mucho
  una). Con suelo, cada guía horizontal da su **nivel**: altura sobre el
  suelo en la unidad de visualización, con margen (error de marcado de las
  dos guías y escala). Sin suelo, o en una guía vertical, se muestra su
  posición.
- Se modifican solo por `Editor` (crear, mover, renombrar, borrar, elegir
  suelo), con deshacer. Arrastrar una guía es un solo paso de deshacer.
  Borrar la guía que es suelo deja la imagen sin suelo (y deshacer lo
  devuelve).
- **Ajuste**: al colocar o arrastrar un punto de una medida o de una
  referencia cerca de una guía, el punto se pega a ella (a su `y` si es
  horizontal, a su `x` si es vertical). Con Ctrl pulsado no se ajusta.
- Herramienta «Guía» (atajo `G`): un clic deja una guía horizontal a esa
  altura; con Mayús, vertical. Con la herramienta de selección se arrastran
  y se borran (Supr).
- `.lum`: registro nuevo de documento ⇒ versión de formato 7, que solo se
  exige si alguna imagen tiene guías.

**Núcleo (`medidas-core`)**

- [x] `Guide` (id, nombre, orientación, posición) por imagen y suelo opcional
      de la imagen (solo una guía horizontal).
- [x] `Editor`: crear, mover (un gesto = un paso de deshacer), renombrar,
      borrar y elegir o quitar el suelo.
- [x] Nivel de una guía sobre el suelo, con margen; posición cuando no hay
      suelo o la guía es vertical.
- [x] Ajuste de un punto a las guías de su imagen (función pura con
      tolerancia en píxeles de imagen).
- [x] `.lum` versión 7: registro de guías; versiones anteriores intactas;
      fixture v6 real.
- [x] Tests: validación, `Editor` (deshacer y rehacer, borrar el suelo),
      niveles y márgenes, ajuste, ida y vuelta `.lum`, registros dañados.

**Interfaz (`medidas-gtk`)**

- [x] Herramienta «Guía» en la paleta: icono, atajo `G`, textos de ayuda.
- [x] Pintado de las guías de lado a lado del lienzo, con su nombre y su
      nivel; el suelo se distingue. Todo en el mismo nodo cairo.
- [x] Selección, arrastre (solo en perpendicular) y borrado de guías;
      detección bajo el cursor con tests.
- [x] Ajuste a guías al colocar y arrastrar puntos; Ctrl lo desactiva.
- [x] Inspector: sección «Guías» con nombre editable, nivel o posición,
      marcar como suelo y quitar.
- [x] Tests de interfaz: crear horizontal y vertical, arrastrar, marcar
      suelo y leer niveles, ajuste de un punto, borrar y deshacer.

**Cierre**

- [x] Pruebas y revisión de la implementación.
- [x] `AGENTS.md` al día.
- [x] Pull request abierto.

## 7. Círculo/elipse y división de segmentos

- [x] Círculo por centro y radio, elipse por el recuadro. Lecturas de
      diámetros, perímetro y área con propagación de error.
- [x] División ajustable en 2 a 100 partes, con longitud total y por parte.
- [x] Registros `.lum` v8, escritura en la versión mínima y fixture v7.
- [x] Paleta, trazos, tiradores y opciones en el inspector.
- [x] Pruebas de núcleo, persistencia e interfaz.
- [x] Instrucciones de `AGENTS.md` actualizadas.

## 8. Exportar la ficha

- [x] CSV con columnas separadas de valor, margen y unidad, y texto legible.
      Ambos incluyen las filas detalladas de la ficha de la imagen activa.
- [x] Generación de la tabla en el núcleo y escritura atómica en archivos.
- [x] Menú de exportación y copia de la ficha al portapapeles.
- [x] SVG anotado con la imagen PNG incrustada por fragmentos desde la
      superficie Cairo activa. Conserva los trazos y guías.
- [x] Pruebas de la tabla, de la copia y del PNG incrustado.
- [x] Instrucciones de `AGENTS.md` actualizadas.
