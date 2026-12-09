# Tareas: herramientas para medir personajes

Plan de trabajo de las funciones nuevas. Sirve para retomar el trabajo entre
sesiones y para ver de un vistazo qué falta.

**Reglas**

- Una función = un pull request. No se empieza la siguiente hasta abrir el PR
  de la anterior.
- Una función está terminada cuando todas sus casillas están marcadas, pasan
  `fmt`, `clippy -D warnings`, `cargo test` y `scripts/gui-tests.sh`, y el
  verificador la ha dado por apta.
- Al marcar una casilla se hace en el mismo commit que el código que la
  cumple. Si al implementar aparece una subtarea nueva, se añade aquí.
- Las subtareas de las funciones aún no empezadas son una previsión: se
  afinan al empezarlas.

**Estado**

| # | Función | Estado | PR |
|---|---------|--------|----|
| 1 | Regla de cabezas | En revisión | #3 |
| 2 | Ficha guiada del personaje | Pendiente | — |
| 3 | Altura con y sin extras | Pendiente | — |
| 4 | Contorno estimado (busto, cintura, cadera) | Pendiente | — |
| 5 | Comparativa entre personajes | Pendiente | — |
| 6 | Líneas guía y niveles | Pendiente | — |
| 7 | Círculo/elipse y división de segmentos | Pendiente | — |
| 8 | Exportar la ficha | Pendiente | — |

Fuera de esta lista, ya previsto en `CLAUDE.md`: corrección de perspectiva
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
- [x] `CLAUDE.md` al día (herramientas, versión del formato).
- [x] Pull request abierto.

---

## 2. Ficha guiada del personaje

La app pide los puntos en orden (coronilla, mentón, hombros, cintura, cadera,
entrepierna, rodilla, suelo) y saca de una vez altura, ancho de hombros,
largo de torso, pierna y brazo, y sus proporciones.

- [ ] Diseño: ¿una sola forma «ficha» con puntos con nombre o un asistente
      que crea medidas normales agrupadas? Decidir antes de codificar.
- [ ] Núcleo: lista de puntos de referencia con nombre, medidas derivadas y
      proporciones (pierna/estatura, hombros/cabeza…), con margen.
- [ ] Núcleo: puntos opcionales (se puede saltar uno y la ficha da lo que
      pueda).
- [ ] Núcleo: un solo paso de deshacer para toda la ficha (`Editor::group`).
- [ ] `.lum`: registro nuevo y subida de versión, con tests.
- [ ] Interfaz: modo guiado con el nombre del punto que toca, saltar y
      retroceder.
- [ ] Interfaz: esqueleto dibujado sobre el personaje y tiradores.
- [ ] Interfaz: tabla de la ficha en el inspector.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 3. Altura con y sin extras

Altura con dos topes: la coronilla real y el punto más alto (pelo, cuernos,
sombrero), y lo mismo abajo con tacones o plataformas.

- [ ] Diseño: forma nueva o ampliación de la regla de cabezas / la altura.
- [ ] Núcleo: altura «cuerpo» y altura «total», y la diferencia, con margen.
- [ ] Núcleo: cuál de las dos se usa al calibrar por altura del personaje.
- [ ] `.lum`: registro nuevo y subida de versión, con tests.
- [ ] Interfaz: herramienta, trazos (dos topes), tiradores, inspector.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 4. Contorno estimado (busto, cintura, cadera)

Estima un perímetro a partir del ancho de frente y, si existe, la
profundidad de perfil, tratándolo como una elipse. Con solo la vista frontal
supone la profundidad y lo indica con un margen amplio.

- [ ] Diseño: de dónde sale la profundidad (segunda medida, segunda imagen
      de perfil, o proporción supuesta) y cómo se enlazan.
- [ ] Núcleo: perímetro de elipse (aproximación de Ramanujan) con
      propagación de error.
- [ ] Núcleo: proporciones profundidad/ancho supuestas por zona (busto,
      cintura, cadera) y su tolerancia; el resultado dice si es supuesto.
- [ ] Núcleo: etiqueta de zona para poder mostrar «B-C-C».
- [ ] `.lum`: registro nuevo y subida de versión, con tests.
- [ ] Interfaz: herramienta (ancho + zona), enlace con la medida de perfil.
- [ ] Interfaz: resultado con aviso claro de que es una estimación.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 5. Comparativa entre personajes

Varios personajes, incluso de imágenes distintas, lado a lado a la misma
escala, con suelo común y la diferencia de altura.

- [ ] Diseño: qué identifica a un «personaje» (una medida de altura o regla
      de cabezas por imagen) y dónde vive la comparativa en el documento.
- [ ] Núcleo: alturas en una unidad común y diferencias, con margen; error
      claro si alguna imagen no está calibrada.
- [ ] `.lum`: lo que haga falta guardar y subida de versión, con tests.
- [ ] Interfaz: vista de comparativa (siluetas o barras a escala) sin
      decodificar más de una imagen a la vez.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 6. Líneas guía y niveles

Horizontal o vertical que cruza toda la imagen para comparar niveles (ojos,
hombros) y línea de suelo.

- [ ] Diseño: guía como elemento propio de la imagen (no es una medida).
- [ ] Núcleo: guías por imagen, mover y borrar por `Editor`.
- [ ] Núcleo: lectura de la altura de una guía sobre el suelo.
- [ ] `.lum`: registro nuevo y subida de versión, con tests.
- [ ] Interfaz: crear, arrastrar y borrar guías; ajuste de puntos a guías.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 7. Círculo/elipse y división de segmentos

- [ ] Núcleo: círculo/elipse (diámetros, perímetro, área) con margen.
- [ ] Núcleo: división de un segmento en N partes iguales.
- [ ] `.lum`: registros nuevos y subida de versión, con tests.
- [ ] Interfaz: herramientas, trazos, tiradores, inspector.
- [ ] Tests de núcleo y de interfaz.
- [ ] Verificación, `CLAUDE.md`, pull request.

## 8. Exportar la ficha

- [ ] Diseño: formatos (CSV, texto, imagen anotada) y qué incluye.
- [ ] Núcleo: tabla de medidas de una imagen en texto, sin E/S.
- [ ] Adaptador: escritura del archivo (puerto si hace falta).
- [ ] Interfaz: acción «Exportar…» y copia al portapapeles.
- [ ] Imagen anotada sin duplicar la imagen en memoria.
- [ ] Tests.
- [ ] Verificación, `CLAUDE.md`, pull request.
