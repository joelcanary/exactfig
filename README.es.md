<p align="center"><img src="docs/logo/logo.svg" width="500" alt="El logo de exactfig: una campana de Gauss dibujada sobre una rejilla de píxeles, con su máximo leído en los dos ejes, junto a la palabra EXACTFIG."></p>

# exactfig

**Figuras científicas que comprueban sus datos antes de dibujarlos, y que cualquiera puede volver a ejecutar bit a bit.**

[![tests](https://github.com/joelcanary/exactfig/actions/workflows/tests.yml/badge.svg)](https://github.com/joelcanary/exactfig/actions/workflows/tests.yml)
[![release](https://img.shields.io/github/v/release/joelcanary/exactfig)](https://github.com/joelcanary/exactfig/releases)
[![python](https://img.shields.io/badge/python-3.10%E2%80%933.14-blue)](#inicio-rápido)
[![dependencies](https://img.shields.io/badge/dependencies-none-brightgreen)](#arquitectura)
[![licence](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)

[Read in English](README.md)

Una figura de un artículo afirma algo. exactfig hace que la figura **demuestre la parte de la afirmación que se puede
comprobar**, y **se niega a dibujar** cuando los datos no la sostienen:

- un catálogo de vidas quietas solo se dibuja si cada patrón es quieto con su regla, estricto, del tamaño declarado, y
  hay exactamente tantos como dice el término de la secuencia;
- una coloración de un resolvedor SAT solo se dibuja si ningún color tiene una progresión o una suma prohibida, y la
  figura guarda el hash de la prueba de la otra mitad del teorema;
- una segmentación por instancias solo se dibuja si no hay máscaras vacías ni instancias que se solapen, el
  emparejamiento es uno a uno y el PQ, TP, FP y FN declarados son los exactos; su pie tiene que cuadrar con los
  metadatos de los datos.

Cada figura sale de una pequeña *receta* JSON (un generador, sus parámetros, una semilla y, para datos, un fichero de
entrada fijado por su huella) y queda apuntada en un *manifiesto*. `exactfig verify` vuelve a ejecutar cada receta y
compara el resultado con el fichero en disco, **píxel a píxel, fotograma a fotograma, byte a byte**, en cualquier
máquina; publicar un solo valor (`manifest_sha256`) fija la figura, sus datos y el código que la dibujó. Python puro, sin
dependencias, en Linux, macOS y Windows.

<table>
<tr><td width="33%" align="center" valign="top"><img src="gallery/still-lifes-a175001.png" width="250" alt="vidas quietas"><br><sub>Las 49 vidas quietas estrictas de 14 células con B368/S245, el término A175001(14) = 49 de la OEIS, cada una simulada antes de dibujarla</sub></td><td width="33%" align="center" valign="top"><img src="gallery/instances-compare.png" width="250" alt="segmentación"><br><sub>Verdad frente a predicción, emparejadas uno a uno y puntuadas con exactitud: PQ = 21153891139/45297262530 ≈ 0,4670, como dice la receta</sub></td><td width="33%" align="center" valign="top"><img src="gallery/life-conway.gif" width="250" alt="Vida"><br><sub>La Vida de Conway desde una sopa con semilla, células coloreadas por edad</sub></td></tr>
<tr><td width="33%" align="center" valign="top"><img src="gallery/wave-double-slit.gif" width="250" alt="doble rendija"><br><sub>La ecuación de ondas a través de una doble rendija (leapfrog, borde absorbente)</sub></td><td width="33%" align="center" valign="top"><img src="gallery/franke-linear.png" width="250" alt="reconstrucción"><br><sub>La función de Franke a partir de 256 muestras dispersas (Delaunay exacto)</sub></td><td width="33%" align="center" valign="top"><img src="gallery/domain-wegert.png" width="250" alt="retrato de fase"><br><sub>Retrato de fase de una función compleja con líneas de módulo</sub></td></tr>
</table>

<p align="center"><img src="gallery/vdw-2-3-3-3.png" width="780" alt="testigo de van der Waerden"></p>

Una coloración de 1..39 hallada por un resolvedor SAT sin ninguna progresión prohibida, así que w(4; 2,3,3,3) > 39; la
receta nombra la prueba DRAT, comprobada por drat-trim y cake_lpr, de que 1..40 no tiene ninguna: w(4; 2,3,3,3) = 40.

## Contenido

- [Qué se garantiza](#qué-se-garantiza)
- [Inicio rápido](#inicio-rápido)
- [Galería](#galería)
- [Usarlo para investigar](#usarlo-para-investigar)
- [Recetas: semillas, paletas, parámetros, edición](#recetas-semillas-paletas-parámetros-edición)
- [Tus propios datos](#tus-propios-datos)
- [Tablas, registros y medidas](#tablas-registros-y-medidas)
- [Los bytes de un fichero](#los-bytes-de-un-fichero)
- [Programas, flujos y otros formatos](#programas-flujos-y-otros-formatos)
- [Catálogos de patrones](#catálogos-de-patrones)
- [Coloraciones y testigos SAT](#coloraciones-y-testigos-sat)
- [Máscaras de instancias y segmentación](#máscaras-de-instancias-y-segmentación)
- [Secuencias, números congruentes y pilas de arena](#secuencias-números-congruentes-y-pilas-de-arena)
- [Animaciones y vídeo](#animaciones-y-vídeo)
- [Capas y edición](#capas-y-edición)
- [Lean](#lean)
- [Conversión de imágenes](#conversión-de-imágenes)
- [Matemáticas por área](#matemáticas-por-área)
- [Verificación](#verificación)
- [Cuando algo falla](#cuando-algo-falla)
- [API de Python](#api-de-python)
- [Reproducibilidad numérica](#reproducibilidad-numérica)
- [Límites](#límites)
- [Arquitectura](#arquitectura)
- [Port a Rust](#port-a-rust)
- [Referencias](#referencias)

## Qué se garantiza

| Afirmación | Cómo se comprueba |
|---|---|
| El fichero es exactamente lo que calcula la receta | `verify` vuelve a ejecutarla y compara los píxeles decodificados (cada fotograma de una animación) o los bytes MIDI |
| Los datos de entrada son los que se apuntaron | la receta fija cada fichero por su SHA-256; un byte cambiado hace fallar `verify`, que nombra el fichero |
| El código es el que se apuntó | cada entrada guarda un hash del código del generador; un cambio es un aviso, y un fallo con `--strict` |
| Los colores son de una paleta declarada | los generadores dibujan *índices* de paleta; `verify` comprueba cada píxel opaco contra la paleta apuntada |
| Los mismos bits en cualquier plataforma | las funciones trascendentes salen de `exactfig.fmath` (solo aritmética básica IEEE 754); comprobado en x86-64 y ARM64 |
| El conjunto entero queda fijado | `manifest_sha256` cubre todas las entradas: basta con firmar o publicar ese valor |
| Una receta no puede colar una imagen | esquemas de parámetros cerrados (valores con tipo y rango, nada de matrices de píxeles); los datos solo entran como un fichero con nombre y hash |
| La descripción dice lo que se comprobó | cada fichero apuntado lleva un texto alternativo escrito después de que sus datos pasaran las comprobaciones, con las propias cifras comprobadas (recuentos, tamaños, la función que calcula un circuito, la calidad panóptica exacta); `verify` avisa si un texto ya no coincide |
| La figura solo enseña lo que prueban los datos | `data.catalog`, `data.dependent`, `data.coloring`, `data.refutation`, `data.instances`, `data.sequence`, `data.bits`, `data.triangle`, `data.rank`, `data.pratt`, `data.circuit`, `data.circuit_refutation`, `data.bounds`, `data.enclosures`, `data.table`, `data.bytes` y `math.sandpile` comprueban los datos contra lo que dice la receta (regla, tamaño, término de la secuencia, progresiones, sumas, solapes, puntuaciones exactas, pies, primalidad, las casillas de una tabla de cotas, que una bola certificada deja fuera el 0, los máximos, medias y recuentos de un registro) y si no, no dibujan |
| Los errores acaban en un mensaje claro | una línea que dice qué y por qué, nunca un traceback; se prueban 150 errores reales, un proceso cada uno |

Lo que no prueba: quién escribió el código o eligió la receta (para eso, firma el resumen del manifiesto), ni que un modelo o
unos datos sean correctos. Prueba que *esta salida es lo que este código calcula a partir de estas entradas*.

## Inicio rápido

Hace falta Python 3.10 o posterior. No hay nada que instalar.

```sh
python -m exactfig selftest                                # ¿esta máquina reproduce exactfig bit a bit? (segundos)
python -m exactfig list                                    # generadores y sus esquemas de parámetros
python -m exactfig verify --manifest gallery/manifest.json --strict
python -m exactfig render examples/recipes/franke-linear.json --data-dir gallery --out-dir out
python -m unittest discover tests
```

`pip install -e .` también instala la orden `exactfig`.

## Galería

Cada fichero sale de una receta de [`examples/recipes`](examples/recipes) y está apuntado en
[`gallery/manifest.json`](gallery/manifest.json). Las pruebas los verifican todos.

### Datos

| | | |
|---|---|---|
| ![placa](gallery/plate-temperature.png) | ![Franke lineal](gallery/franke-linear.png) | ![Franke vecino](gallery/franke-nearest.png) |
| Temperatura estacionaria de una placa, la solución exacta de la ecuación de Laplace (`.npy`), curvas cada 0,1 | La función de Franke a partir de 256 muestras de Halton (CSV), interpolación lineal sobre Delaunay, con las muestras marcadas | Las mismas muestras, reconstrucción por la muestra más cercana (celdas de Voronoi) |
| ![relieve](gallery/dem-relief.png) | ![sombreado](gallery/dem-hillshade.png) | ![difusión](gallery/dem-diffusion.gif) |
| Modelo de elevación (PGM de 16 bits, celdas de 60 m): tinte hipsométrico con sombreado y curvas cada 200 m | Solo el sombreado (gradiente de Horn, luz del noroeste a 45°), tramado Bayer | La ecuación del calor sobre la misma rejilla: su propia difusión, fotograma a fotograma |

### Dinámica

| | | |
|---|---|---|
| ![Conway](gallery/life-conway.gif) | ![B37/S2378](gallery/life-b37s2378.gif) | ![dos fuentes](gallery/wave-two-sources.gif) |
| La Vida de Conway (B3/S23) desde una sopa aleatoria con semilla, células coloreadas por edad | La regla B37/S2378 desde la **misma** sopa (misma semilla): una comparación controlada de dos reglas | Dos fuentes puntuales coherentes: interferencia y líneas nodales |

### Comprobadas antes de dibujarlas

| | |
|---|---|
| ![vidas quietas](gallery/still-lifes-a175001.png) | `data.catalog`: las 49 vidas quietas estrictas de 14 células de la regla Move B368/S245, el término A175001(14) = 49 de la OEIS. Antes de dibujar, exactfig simula cada patrón y rechaza la figura si alguno no es una vida quieta, es una pseudo vida quieta, no tiene 14 células, repite otro salvo simetría, o si no son exactamente 49. La imagen no puede enseñar más de lo que prueban los datos. |
| ![van der Waerden](gallery/vdw-2-3-3-3.png) | `data.coloring`: la coloración de 1..39 con 4 colores que halló un resolvedor SAT, el primero nunca usado dos veces y los otros tres sin progresión aritmética monocolor de 3 términos, así que w(4; 2,3,3,3) > 39. exactfig la comprueba antes de dibujar; la receta guarda además el SHA-256 de la prueba DRAT, comprobada por drat-trim y cake_lpr, de que 1..40 no tiene coloración así: w(4; 2,3,3,3) = 40 (OEIS A217008). |
| ![Schur](gallery/schur-3.png) | `data.coloring` con `check: "schur"`: 1..13 repartido en tres conjuntos sin sumas (ninguno contiene x, y y x + y), así que el número de Schur S(3) es al menos 13. |
| ![refutación de Schur](gallery/schur-3-refutation.png) | `data.refutation`: la otra mitad, una prueba de CaDiCaL (311 cláusulas, LRAT) de que 1..14 no se puede repartir así, comprobada paso a paso contra la fórmula que exactfig escribe desde la afirmación. Con el testigo de arriba, cuya receta nombra esta prueba por su SHA-256: S(3) = 13. |
| ![instancias](gallery/instances-truth.png) | `data.instances`, `mode: "instances"`: una escena de segmentación sintética, seis instancias con forma de filamento en COCO RLE comprimido, cada una en su tono. Se rechaza si una máscara está vacía o si dos instancias comparten un píxel. |
| ![naves](gallery/conway-ships.png) | `data.catalog` con `check: "ship"`: las naves ligera, media y pesada de Conway, cada una comprobada: vuelve desplazada (−2, 0) tras exactamente 4 generaciones, y antes no es ninguna traslación de sí misma. |
| ![congruentes](gallery/congruent-triangles.png) | `data.triangle`: triángulos rectángulos de lados racionales para los números congruentes 5, 6, 7 y 157; el último tiene lados con numeradores de hasta 48 cifras. a² + b² = c² y a·b/2 = n se comprueban con fracciones exactas antes de dibujar. |
| ![rangos](gallery/congruent-ranks.png) | `data.rank`: cotas inferiores del rango de las curvas de los números congruentes y² = x³ − n²x, rango ≥ 2 para n = 34 y 41 y rango ≥ 3 para n = 1254. Una fila por cada suma de los puntos y una columna por cada punto de torsión; cada celda dice qué coordenada (x, x − n o x + n) no es un cuadrado y su testigo, un signo o un primo. Cada celda se comprueba con fracciones exactas antes de dibujar, así que la figura es la demostración. |
| ![rangos exactos](gallery/exact-ranks.png) | `data.rank` con `exact: true`: los puntos dan una cota inferior y un 2-descenso completo, que calcula exactfig, el mismo número como cota superior, así que el rango se sabe exacto: 1 para n = 5 y 6, 2 para n = 41, 3 para n = 1254. Una curva con dos cotas distintas se rechaza. |
| ![peticiones](gallery/requests-status.png) | `data.table`: 1473 peticiones a un servidor web simulado, contadas cada diez minutos según su estado. Los errores 503 caen todos en cuatro intervalos seguidos. |
| ![latencia](gallery/requests-latency.png) | `data.table`, el mismo registro filtrado con `where: "status=200"`: el tiempo medio de respuesta por ruta. La receta afirma que ninguna media pasa de 100 ms, la línea discontinua; con un registro que lo incumpla no hay figura. |
| ![AES-ECB](gallery/aes-ecb.png) ![AES-CTR](gallery/aes-ctr.png) | `data.bytes`: la misma imagen de 16 KiB cifrada con AES en dos modos. ECB (arriba) cifra igual los bloques iguales: 992 de sus 1024 bloques repiten uno anterior y la imagen se transparenta. CTR (abajo) no repite ninguno, con 7,989 bits de entropía por byte. |
| ![Pratt](gallery/pratt-m127.png) | `data.pratt`: el certificado de Pratt de que 2^127 − 1 es primo, como árbol: bajo cada primo, los primos de p − 1, hasta llegar a 2; el disco crece con los bits. Cada una de las 19 líneas se comprueba antes de dibujar (p − 1 factorizado, un testigo de orden p − 1). Un número compuesto no tiene certificado, así que ningún fichero puede hacer que esta figura mienta. |
| ![circuito MOD3](gallery/mod3-circuit.png) | `data.circuit`: un circuito de 9 puertas de dos entradas que da 1 exactamente cuando x1 + … + x5 deja resto 1 al dividir entre 3, el tamaño mínimo para esta función (Knuth, TAOCP 7.1.2). Las entradas arriba, cada puerta en la fila de su profundidad y con el color de su operación; abajo, la salida en cada una de las 32 entradas. Antes de dibujar, exactfig evalúa el circuito en las 32 y lo rechaza si alguna no coincide, si sobra una puerta o si no tiene 9 puertas. |
| ![cota inferior MOD3](gallery/mod3-n3-refutation.png) | `data.circuit_refutation`: la prueba (CaDiCaL, LRAT, 677 cláusulas) de que ningún circuito de 3 puertas da 1 exactamente cuando una de x1, x2, x3 vale 1, comprobada contra la fórmula que exactfig escribe desde la afirmación; una fila por puerta, en el orden de la prueba. Con [el circuito de 4 puertas](gallery/mod3-n3-circuit.png), cuya receta nombra esta prueba por su SHA-256, el tamaño es exactamente 4. |
| ![números de van der Waerden](gallery/vdw-numbers.png) | `data.bounds`: lo que se sabe de los números de van der Waerden W(r, k) (filas k = 3–6, columnas r = 2–6 colores): 7 valores exactos y 13 cotas inferiores, tal como los da la literatura (las fuentes, en la cabecera del fichero de datos). Antes de dibujar, exactfig comprueba que los valores no bajan a lo largo de una fila ni de una columna, que la tabla tiene 7 casillas exactas y 13 cotas, y que los siete valores exactos son los que dice la receta; los tests recalculan W(2, 3) = 9 por fuerza bruta. |
| ![residuos certificados](gallery/hodge-residues.png) | `data.enclosures`: seis encierros certificados de dos preprints sin arbitrar sobre la conjetura de Hodge para variedades de Fermat (los funcionales de residuo de la familia de Peterson en grado 35 y de las cinco de Bhattacharjee en grados 44, 51 y 52), recalculados por separado con aritmética de intervalos. Cada barra va, en escala log10, del radio de la bola a la distancia de su centro al 0; el número del final dice por cuántas cifras decimales se libra del 0 (de 9 a 69). Antes de dibujar, exactfig comprueba de forma exacta que ninguna bola contiene el 0, que las cotas inferiores que dan los artículos valen para todo valor de la bola y que cada bola queda dentro de las cifras impresas de los valores publicados. |
| ![A175001](gallery/oeis-a175001.png) | `data.sequence`: el b-file de A175001 de la OEIS en escala logarítmica, con los términos desde n = 11 (6, 10, 18, 49, 103, 228, 376, 745) resaltados y comprobados contra el fichero. |
| ![reyes](gallery/kings-a101201.png) | `data.dependent`: para n = 3 a 10, un conjunto de a(n) casillas del toro n × n en el que cada casilla tiene como mucho 4 de sus 8 vecinas, con a(n) = 5, 9, 15, …, 60 los términos de A101201 de la OEIS. Cada tablero se dibuja entero y con marco: en un toro sus filas vacías forman parte del periodo. Antes de dibujar, exactfig cuenta las vecinas de cada punto con las filas y columnas cerradas, y comprueba los ocho números de puntos contra la receta. |
| ![reyes 3D](gallery/kings3d-even.png) | `data.dependent3d`: el retículo par del toro de 4×4×4 (todas las coordenadas pares), dibujado dos veces en cada eje y con las capas separadas: ningún cubo toca a otro, ni por una esquina (k = 0, 26 vecinos en el grafo de reyes en 3D), comprobado en el toro antes de dibujar. [`anim.dependent3d`](gallery/kings3d-even-turn.gif) lo gira por cuartos de vuelta, capa a capa. |
| ![peines binarios](gallery/oeis-a402278-bits.png) | `data.bits`: los cocientes parciales a(2) a a(8) de A402278 de la OEIS en binario, las unidades a la derecha. En decimal parecen ruido (a(7) tiene 121 cifras); en binario cada uno es un peine, con los unos a pasos iguales, por un teorema de Adams y Davison (1977). La receta dice el principio, el paso y el número de unos de cada uno, y exactfig comprueba todos los bits. |
| ![pila de arena](gallery/sandpile-identity.png) | `math.sandpile`: la identidad del grupo de la pila de arena de una rejilla de 96 × 96, calculada con la fórmula de Creutz y comprobada: estable, y e ⊕ e = e. Con n ≤ 14, un orden del grupo declarado se compara con el número de árboles generadores. |
| ![comparación](gallery/instances-compare.png) | `mode: "compare"`: la misma verdad contra seis predicciones, emparejadas una a una por IoU > 1/2 y puntuadas de forma exacta: los píxeles en que coinciden, los que solo tiene un lado (gris), los falsos positivos (cálidos) y los falsos negativos (fríos). La receta declara TP 4, FP 2, FN 2 y PQ 0,4670; el PQ exacto es 21153891139/45297262530, y una receta que dijera otra cosa no se dibujaría. |

### Capas y Lean

| | | |
|---|---|---|
| ![figura placa](gallery/figure-plate.png) | ![figura Franke](gallery/figure-franke.png) | ![planeador Lean](gallery/lean-glider.gif) |
| `compose`: el campo de la placa, sus curvas de nivel y una capa de anotaciones (texto, flecha, marco) | `compose`: fondo de papel, la reconstrucción en una rampa divergente con las muestras marcadas, y etiquetas | `anim.frames`: los 33 fotogramas que imprimió un programa Lean después de que su núcleo comprobara que el planeador vuelve en 32 generaciones |

### Matemática clásica

| | | |
|---|---|---|
| ![Wegert](gallery/domain-wegert.png) | ![raíces](gallery/domain-roots.png) | ![logística](gallery/logistic.png) |
| Retrato de fase mejorado de (z²−1)(z−2−i)²/(z²+2+2i): ceros y polos están donde se juntan todos los colores | z³ − 1: las tres raíces cúbicas de la unidad | Diagrama de bifurcación de la aplicación logística, r de 2,8 a 4 |
| ![Ulam](gallery/ulam-primes.png) | ![cardioide](gallery/modmult-cardioid.png) | ![k34](gallery/modmult-k34.png) |
| La espiral de Ulam de los primos hasta 40 401 | Cuerdas j → 2j mod 200: la cardioide | Cuerdas j → 34j mod 300 |
| ![Fourier cuadrada](gallery/fourier-square.png) | ![epiciclos](gallery/epicycles-heart.gif) | ![epiciclos cuadrado](gallery/epicycles-square.gif) |
| Sumas parciales de Fourier de la onda cuadrada con 1, 3, 9 y 27 términos: el sobrepico junto al salto se queda cerca del 9 % (Gibbs) | Una curva cerrada dibujada por sus 24 mayores coeficientes de Fourier discretos, como círculos que giran | Un cuadrado necesita más círculos (aquí 40): en las esquinas la serie converge despacio |

### Estructuras matemáticas

| | | |
|---|---|---|
| ![julia](gallery/julia.png) | ![helecho](gallery/tree-fern.png) | ![terreno](gallery/terrain-0-0.png) ![terreno](gallery/terrain-1-0.png) |
| Un conjunto de Julia por tiempo de escape, tramado ordenado entre tonos | Un sistema L estocástico (Lindenmayer) con racimos de hojas en espiral de Vogel | fBm con deformación de dominio en coordenadas de mundo: dos teselas vecinas encajan sin costura |
| ![Voronoi](gallery/stone-slabs.png) | ![cielo](gallery/sky-dusk.png) | ![cielo mono](gallery/sky-mono.png) |
| Celdas de Voronoi (distancia F2 − F1), periódicas | Difusión de error de Floyd–Steinberg a una paleta fija, muestreo de disco de Poisson | El mismo degradado con 4 colores y Bayer 8×8 |

**Sonificación.** `music.piece` lee una sucesión matemática (57 fuentes: periodos de Pisano, el ángulo áureo, Thue–Morse, la
ecuación de Kepler, ceros de la función zeta de Riemann, pilas de arena, la órbita en ocho de tres cuerpos…) como melodía, la
armoniza por programación dinámica (Viterbi) y la reparte entre voces con el mínimo movimiento. Ejemplos:
[periodo de Pisano de 7](gallery/music-pisano.mid), [copo de Packard](gallery/music-packard.mid),
[un sistema L](gallery/music-lsystem.mid), [un planeador de Vida](gallery/music-life-night.mid).

## Usarlo para investigar

Cada ejemplo se reproduce con este repositorio; las cifras citadas se midieron con las órdenes que se muestran.

**1. Comparar dos reglas desde la misma condición inicial.** La semilla fija la sopa aleatoria, así que cambiar solo `rule`
es un experimento controlado ([Conway](examples/recipes/life-conway.json) y [B37/S2378](examples/recipes/life-b37s2378.json)
en la galería solo difieren en ese campo):

```sh
python -m exactfig render examples/recipes/life-b37s2378.json --out-dir out
```

Para barrer reglas o densidades, escribe una receta por valor y apúntalas todas; el manifiesto documenta el barrido entero:

```python
import json
for b in ("3", "36", "37", "38"):
    r = {"generator": "anim.life", "seed": "soup-1", "palette": "sci", "size": [96, 64], "scale": 3,
         "params": {"rule": f"B{b}/S23", "frames": 150}, "output": f"sweep/B{b}.gif"}
    json.dump(r, open(f"sweep-B{b}.json", "w"))
# python -m exactfig record sweep-*.json --manifest study/manifest.json
```

**2. Medir la precisión de una reconstrucción.** La interpolación lineal a trozos tiene error O(h²), con h ~ n^(−1/2) para n
muestras bien repartidas. Con la función de Franke en los n primeros puntos de Halton, en 128 × 128 píxeles dentro del casco
convexo:

| muestras | error RMS | píxeles dentro del casco |
|--:|--:|--:|
| 64 | 0,0246 | 84,3 % |
| 128 | 0,0151 | 91,1 % |
| 256 | 0,0084 | 94,8 % |

```python
from exactfig.data import io, scatter
p = io.read_points_csv("gallery/data/franke-halton-256.csv")
z = scatter.linear(p.xs[:64], p.ys[:64], p.vs[:64], 128, 128, (0.0, 1.0, 0.0, 1.0))   # NaN fuera del casco
```

**3. Sensibilidad a las condiciones iniciales.** Dos órbitas de Lorenz que empiezan a 10⁻⁹ de distancia (RK4, dt = 0,005) se
separan exponencialmente: ajustar el logaritmo de la distancia frente al tiempo (para t > 14, mientras la distancia está entre
10⁻⁸ y 10⁻²) da una pendiente de 0,88, cerca del mayor exponente de Lyapunov del sistema (unos 0,906); la distancia llega a 1
en t ≈ 32,6. Como la aritmética es reproducible al bit, esta divergencia es la misma en cualquier máquina:

```python
from exactfig.forge.motion import lorenz_path
a = lorenz_path(8000, 0.005, 10.0, 28.0, 8 / 3, (1.0, 1.0, 1.0))
b = lorenz_path(8000, 0.005, 10.0, 28.0, 8 / 3, (1.0 + 1e-9, 1.0, 1.0))
```

**4. Óptica de ondas.** `anim.wave` resuelve u_tt = c²∇²u; cambia `separation` (separación de las rendijas, d) o `period`
(longitud de onda λ = speed × period celdas) y las franjas se mueven según sen θ = mλ/d. El campo de la doble rendija es
exactamente simétrico, bit a bit (una prueba lo comprueba), así que cualquier asimetría que veas en una variante sale de tu
geometría, no del redondeo.

**5. Publicar una figura con sus datos.** Pon los datos junto al manifiesto, escribe una receta que los nombre, `record`, y
publica la figura, los datos, el manifiesto y su `manifest_sha256`. Quien lo lea ejecuta `verify`: vuelve a leer tus datos,
comprueba su hash y recalcula la figura.

## Recetas: semillas, paletas, parámetros, edición

```json
{"generator": "data.scatter", "seed": "franke", "palette": "sci", "size": [256, 256], "scale": 1,
 "input": {"path": "data/franke-halton-256.csv"},
 "params": {"method": "linear", "contours": 9, "points": "dot"}, "output": "franke-linear.png"}
```

| Clave | Significado |
|---|---|
| `generator` | un generador registrado (`exactfig list`) |
| `seed` | texto o entero (≤ 64 caracteres). Se convierte por SHA-256 en los flujos aleatorios del generador: la misma semilla da el mismo resultado en cualquier máquina y en cualquier proceso, y otra semilla da una tirada independiente. Los generadores sin azar (datos, ondas, Lorenz, Julia, gema) la ignoran |
| `palette` | un nombre incluido (`mf32`, `mono4`, `sci`; `exactfig palettes` lista sus rampas) o la tuya: `{"name": "mia", "colors": ["#rrggbb", …], "ramps": {"seq": [0, 1, 2], …}}` (1–256 colores) |
| `size`, `scale` | tamaño nativo en píxeles y ampliación entera por vecino más cercano (1–16) |
| `params` | se comprueban contra el esquema cerrado del generador: claves desconocidas y valores fuera de rango son errores |
| `input` | solo generadores de datos: `{"path", "format", "sha256"}`; ver [Tus propios datos](#tus-propios-datos) |
| `output` | nombre del fichero, relativo a la carpeta del manifiesto; no forma parte de la identidad de la receta |

**Forma normal.** Al apuntar una receta se escribe cada parámetro con su valor (los de por defecto incluidos) y se añade el
hash de la entrada. Así, un cambio posterior de un valor por defecto nunca puede cambiar lo que significa un manifiesto antiguo.

**Edición.** Cambia la receta y vuelve a apuntarla: la entrada del manifiesto se sustituye y `verify` comprueba la nueva. Un
generador cuyo cambio de código mueve algún píxel de salida recibe una `version` nueva; un asset apuntado con la anterior
falla entonces en `verify` hasta que se vuelve a apuntar, así que un cambio silencioso es imposible. La paleta `sci` tiene una
rampa secuencial de luminosidad OKLab estrictamente creciente (12 pasos), una divergente simétrica en luz alrededor de un gris
neutro (11), grises, tinta, papel y un color de marca.

## Tus propios datos

| Formato | Rejilla (`data.field`, `anim.diffuse`) | Puntos (`data.scatter`) |
|---|---|---|
| CSV, TSV, TXT | una fila por línea, la de arriba primero; `,` `;` tabulador o espacios; comentarios con `#`; vacío, `nan`, `NA` = sin dato | tres columnas x, y, valor; cabecera opcional |
| PGM de Netpbm | P2 o P5, 8 o 16 bits | — |
| `.npy` de NumPy | formato 1.0–3.0, 2-D, orden C o Fortran; float16/32/64, enteros, bool; cualquier orden de bytes | — |
| JSON | `{"values": [[…], …]}` o una lista de filas; `null` = sin dato | `{"points": [[x, y, v], …]}` o `{"x": […], "y": […], "value": […]}` |
| Rejilla ASCII de Esri `.asc` | ArcGIS, QGIS, GDAL, GRASS: relieve y clima, con `nodata_value` | — |
| Matrix Market `.mtx` | SciPy, Julia, MATLAB, SuiteSparse: dispersa o densa, real, entera o de patrón, general o simétrica | — |
| FITS `.fits` | astronomía y misiones espaciales: la primera imagen 2-D, entera o de coma flotante, con `BSCALE`, `BZERO` y `BLANK` | — |

La ruta de entrada es relativa a la carpeta del manifiesto y no puede salir de ella; `record` rellena su SHA-256. Los ficheros
son solo datos: no se evalúa nada, se rechazan las matrices de objetos, los tamaños tienen límite (64 MiB, 4096 × 4096
celdas, 200 000 puntos) y cada rechazo dice el motivo. Un `.dat` o un `.xyz` se lee como CSV. Lo que un fichero no deja
claro se rechaza en vez de adivinarlo: una matriz compleja, un cubo de imágenes, una entrada repetida. Los lectores coinciden con NumPy y Pillow en los mismos ficheros (se
prueba cuando están instalados).

`data.field` dibuja una rejilla por valor, por sombreado o por ambos (`mode`), con curvas de nivel (`contours` o `interval`), el
rango de color de los datos o de `range`, y tramado opcional entre tonos de la paleta. `data.scatter` reconstruye muestras
dispersas por interpolación lineal sobre Delaunay (`linear`) o por la muestra más cercana (`nearest`); los píxeles fuera del
casco convexo no tienen valor y quedan transparentes salvo que se dé `nodata_ramp`. Listas completas de parámetros:
`python -m exactfig list`.

## Tablas, registros y medidas

`data.table` dibuja una tabla de registros: un CSV con cabecera o JSON Lines (`.jsonl`, `.ndjson`), un objeto por línea, que es
lo que escriben casi todos los servidores, sensores y programas de experimentos. La receta dice qué registros cuentan, cómo
agruparlos y qué tiene que cumplirse:

| Parámetro | Qué hace |
|---|---|
| `where` | se queda con los registros que cumplen todas las condiciones: `status>=500; host=db1; time>=2026-03-01; path~login` (`~` es «contiene») |
| `x` | una columna de números o de fechas ISO 8601; vacío = el número del registro |
| `y`, `by` | una serie por columna de `y`, o una por cada valor de la columna `by` (8 como mucho) |
| `bin`, `agg` | agrupa los registros en intervalos de x (segundos, si son fechas) y dibuja de cada uno el recuento, la suma, la media, el mínimo o el máximo (`count`, `sum`, `mean`, `min`, `max`) |
| `mark`, `scale`, `limits` | línea, escalones, barras o puntos; escala lineal o logarítmica; líneas discontinuas en los valores que se den |
| `claims` | lo que tiene que cumplirse en los valores dibujados; si no, no se dibuja nada: `max(ms)<=250; count(errors)>=3; rows=1440` |

```json
{"generator": "data.table", "seed": "requests", "palette": "sci", "size": [720, 280],
 "input": {"path": "data/requests.jsonl", "format": "jsonl"},
 "params": {"where": "status=200", "x": "time", "y": "ms", "by": "path", "bin": 600, "agg": "mean",
            "limits": "100", "claims": "max(/login)<=100; max(/api)<=100", "text_size": 2},
 "output": "latency.png"}
```

Las condiciones forman parte de la receta, así que el hash de la figura y su texto alternativo dicen qué registros se dejaron
fuera y cuántos. Una afirmación falsa se rechaza con el valor que la contradice. Las afirmaciones se leen sobre los valores
*dibujados* (aquí, las medias), no sobre los registros sueltos. Por eso una receta sirve también de prueba automática: `render`
termina con código 2 cuando los datos ya no sostienen la figura.

## Los bytes de un fichero

`data.bytes` (`"format": "raw"`) dibuja cualquier fichero, una celda por byte, en filas o sobre una curva de Hilbert: sus
valores, su clase (cero, control, imprimible, alto, 0xff) o, con `color_by: "repeat"`, los bloques de `block` bytes que salen
más de una vez. Antes de dibujar calcula los datos que la receta puede afirmar: `size`, `distinct`, `blocks`, `repeats`,
`entropy` (bits por byte) y `chi2` (el estadístico de Pearson frente a 256 valores igual de probables).

```json
{"generator": "data.bytes", "seed": "aes-ecb", "palette": "sci", "size": [256, 256],
 "input": {"path": "data/aes-ecb.bin", "format": "raw"},
 "params": {"color_by": "repeat", "order": "rows", "ramp": "cat", "claims": "size=16384; repeats>900"}}
```

Describe bytes y no prueba nada sobre la fortaleza de un cifrado: los datos comprimidos también tienen mucha entropía.

## Programas, flujos y otros formatos

**Desde cualquier programa, línea a línea.** `exactfig stream` lee JSON Lines por la entrada estándar y contesta a cada línea con
otra en cuanto esa figura está escrita, así que puede manejarlo una simulación, un sensor o un guion en cualquier lenguaje. Una
línea es una receta, o `{"name", "recipe", "data"}`, donde `data` es el texto del fichero de entrada: se escribe junto a la figura
y queda fijado por su SHA-256, como cualquier otro.

```sh
printf '%s\n' '{"name": "t0", "recipe": {"generator": "data.field", "seed": 0, "palette": "sci", "size": [64, 64], "input": {"format": "csv"}}, "data": "1 2 3\n4 5 6\n"}' | python -m exactfig stream --out-dir out
```

Una línea que falla contesta `"ok": false` con el motivo y el flujo sigue; el código de salida es 1 si falló alguna.

**Hacia otros programas.** `exactfig export RECETA.json --out FICHERO` escribe los píxeles exactos, nunca una copia reescalada:

| Extensión | Para |
|---|---|
| `.csv` | el índice de paleta de cada píxel y los colores en comentarios: hojas de cálculo, R, Julia, gnuplot; exactfig lo vuelve a leer |
| `.npy` | los mismos índices como matriz int16 de NumPy |
| `.ppm` | RGB de 8 bits: ImageMagick, GIMP, OpenCV (sin transparencia: una figura transparente se rechaza) |
| `.txt` | un carácter por píxel y una leyenda: un terminal, un correo |
| `.tex` | rectángulos de TikZ, para un documento LaTeX sin fichero de imagen |

**Un solo fichero que se prueba a sí mismo.** `exactfig bundle RECETA.json --out figura.pyz` empaqueta la receta, sus datos y solo la
parte de exactfig que necesita esa figura. Quien tenga Python 3.10 o posterior ejecuta `python figura.pyz CARPETA`, sin instalar
nada: vuelve a dibujar la figura, la compara con el hash apuntado y la escribe. La misma receta da el mismo paquete, byte a byte,
desde Python o desde Rust.

## Catálogos de patrones

`data.catalog` lee un catálogo de patrones de células (lo que lista un programa de búsqueda: todas las vidas quietas,
osciladores u otros objetos de un autómata celular) y lo dibuja como mosaico **solo después de comprobarlo** contra lo
que dice la receta:

| Parámetro | La figura se rechaza salvo que |
|---|---|
| `check: "still"` + `rule` | todo patrón quede igual tras una generación de la regla (simulada en el plano infinito) |
| `strict: true` | ningún patrón se parta en grupos de sus islas que sean quietos por separado (vidas quietas estrictas, no pseudo) |
| `check: "oscillator"` + `period` | todo patrón vuelva a sí mismo tras exactamente `period` generaciones, y no antes |
| `check: "ship"` + `period` + `shift` | todo patrón vuelva desplazado `shift` (`dx,dy`, la y crece hacia abajo) tras exactamente `period` generaciones, y antes no sea nunca una traslación de sí mismo |
| `population` | todo patrón tenga exactamente ese número de células vivas |
| `count` | el catálogo tenga exactamente ese número de patrones: el término de la secuencia que ilustra la figura |
| `distinct` (activado por defecto) | no haya dos patrones iguales salvo giro o reflexión |

El formato es un patrón por línea, con las filas separadas por espacios, `O` o `*` viva y `.` muerta, y opcionalmente
`WxH:` delante (entonces se comprueba); `#` y `!` empiezan líneas de comentario. En la receta va `"format": "catalog"`
dentro de `input`. Las reglas con B0 se rechazan para estas comprobaciones: con ellas cambia hasta el fondo vacío. La
simulación tiene un presupuesto, 2·10^7 células-generación para todo el catálogo (una generación de n células vivas
cuenta n + 1), porque con algunas reglas un patrón crece sin fin; pasado ese límite, la figura se rechaza. El rechazo
nombra el primer patrón que falla y por qué, así que un catálogo, una regla o un término equivocados nunca
llegan a ser imagen.

Ejemplo en la galería: [las 49 vidas quietas estrictas de 14 células de Move](gallery/still-lifes-a175001.png) (regla
B368/S245), el término A175001(14) = 49 de la OEIS, con su receta en
[`examples/recipes/still-lifes-a175001.json`](examples/recipes/still-lifes-a175001.json).

## Coloraciones y testigos SAT

Un resolvedor SAT contesta preguntas como *¿se puede colorear 1..n sin que ningún color tenga una progresión aritmética de
su longitud?* (números de van der Waerden) o *¿se puede partir 1..n en k conjuntos sin sumas?* (números de Schur). El
"sí" viene con un **testigo**, una coloración que cualquiera comprueba en un momento; el "no" viene con una **prueba**
(DRAT, LRAT) que necesita un comprobador. Un teorema como w(4; 2,3,3,3) = 40 es las dos cosas: un testigo para 39 y una
prueba para 40.

`data.coloring` dibuja testigos y antes los comprueba:

| Parámetro | La figura se rechaza salvo que |
|---|---|
| `check: "ap"` + `lengths` | ningún color tenga una progresión aritmética de su longitud (`"3"` para todos, o `"2,3,3,3"`, una por color) |
| `check: "schur"` (+ `distinct`) | ningún color tenga x, y y x + y (con `distinct`, solo x < y: números de Schur débiles) |
| `colors`, `length`, `count` | los colores estén por debajo de `colors`, cada coloración cubra exactamente 1..`length` y el fichero tenga `count` coloraciones |
| `proof_sha256` | (aquí no se comprueba) el SHA-256 de la prueba de que 1..`length`+1 no se puede colorear, que queda en el manifiesto para que la figura nombre la otra mitad del teorema; esa prueba la comprueba `data.refutation` |

El formato es una coloración por línea, o un dígito por número (`0112…`, colores 0–9) o números separados por espacios
o comas; `#` y `!` empiezan comentarios; en la receta va `"format": "coloring"`. El rechazo nombra la coloración, el
color y la progresión o la suma que rompe la regla. Las comprobaciones se prueban contra W(2;3) = 9, S(2) = 4 y el número
de Schur débil WS(2) = 8, cada uno decidido por fuerza bruta sobre todas las coloraciones.

`data.refutation` dibuja la otra mitad: una prueba, en el formato LRAT que escriben los resolvedores SAT (CaDiCaL
`--lrat`, drat-trim `-L`), de que 1..n no se puede colorear. exactfig no saca la fórmula del fichero: la escribe él a
partir de la receta (`check`, `lengths`, `colors`, `distinct`, `length` = n), con variables x(i, c) = (i − 1)·r + c + 1 y
el orden de cláusulas que da su documentación, así que una prueba de otra cosa no pasa. Cada cláusula añadida se comprueba
por propagación unitaria inversa siguiendo sus pistas, y la prueba tiene que llegar a la cláusula vacía; los pasos RAT se
rechazan, y `steps` fija cuántas cláusulas añade. La figura: una fila por número, la prueba en orden de izquierda a
derecha, cada celda del color que la prueba más menciona ahí, y a la derecha la columna de la cláusula vacía. La fórmula
se prueba contra la propia comprobación de `data.coloring` en todas las coloraciones de casos pequeños, y el comprobador
contra pruebas de CaDiCaL que también acepta el comprobador verificado cake_lpr. El comprobador en Python puro es para
pruebas de hasta unos pocos millones de pasos (W(3;3) = 27, 7945 cláusulas, tarda una décima de segundo); las más grandes
son trabajo de cake_lpr.

Ejemplos en la galería: [el testigo SAT de w(4; 2,3,3,3) = 40](gallery/vdw-2-3-3-3.png), con el SHA-256 de la prueba DRAT
que comprobaron drat-trim y cake_lpr (OEIS A217008), y [una partición de 1..13 en tres conjuntos sin sumas](gallery/schur-3.png)
(S(3) ≥ 13) junto a [la refutación de 1..14](gallery/schur-3-refutation.png), una prueba de CaDiCaL de 311 cláusulas que
exactfig comprueba paso a paso: con las dos, S(3) = 13.

## Máscaras de instancias y segmentación

`data.instances` dibuja máscaras de instancias (una imagen de una segmentación: la verdad y, si se quiere, una predicción)
y antes las comprueba. Cada comprobación viene de un error que las evaluaciones reales castigan o, peor, premian:

| Comprobación | Por qué |
|---|---|
| ninguna máscara vacía | una máscara vacía no es una instancia; los evaluadores que las aceptan se pueden engañar |
| ninguna pareja de instancias de una imagen comparte un píxel (`partition`, activado por defecto) | un evaluador panóptico rechaza ese envío; y con solapes, duplicar una predicción cuyo IoU supera el PQ actual *sube* una nota ingenua |
| emparejamiento por IoU > 1/2, con enteros exactos | entre dos particiones es uno a uno por construcción: cada predicción empareja con como mucho una anotación y al revés |
| `tp`, `fp`, `fn`, `pq` declarados | PQ = Σ IoU / (TP + FP/2 + FN/2) como fracción exacta; un decimal tiene que coincidir redondeado a sus cifras, una fracción tiene que ser igual |
| `expect: "date=…;panel=…"` | el pie tiene que cuadrar con el `meta` de los datos: una figura no puede decir 2020 de una imagen de 2019 |

La entrada (`"format": "instances"`) es `{"width": W, "height": H, "truth": [máscara, …], "prediction": [máscara, …],
"meta": {…}}`; una máscara es codificación por longitudes de COCO, `{"size": [H, W], "counts": […] o "cadena comprimida"}`
tal como la escribe pycocotools (los tests lo comparan con pycocotools), o `{"cells": [[x, y], …]}`. `mode: "instances"`
dibuja un conjunto, cada instancia en su tono (ahí `partition: false` deja dibujar detecciones en bruto que se solapan);
`mode: "compare"` dibuja verdad y predicción en un solo panel. `exactfig.data.io.rle_string_from_counts` escribe RLE
comprimido.

Ejemplos en la galería: [la escena sintética](gallery/instances-truth.png) y [su comparación](gallery/instances-compare.png),
cuya receta declara TP 4, FP 2, FN 2 y PQ 0,4670 (el PQ exacto es 21153891139/45297262530).

## Secuencias, números congruentes y pilas de arena

**`data.sequence`** lee un b-file de la OEIS (`n a(n)` por línea, `"format": "bfile"`) y dibuja sus términos como barras,
en escala logarítmica o lineal, con los términos desde `new_from` en su propio color. Rechaza un fichero cuyos índices no
sean consecutivos, y una receta cuyos `terms` (los términos nuevos, separados por comas), `first`, `last` o `count` no
coincidan con el fichero: lo resaltado en la figura es exactamente lo que dice la contribución. Se leen términos de hasta
4000 cifras (Python 3.10.7, 3.11 y posteriores se niegan a convertir más largos); sus logaritmos salen de los propios enteros.

**`data.dependent`** lee tableros de casillas (`"format": "boards"`, un tablero por línea, `WxH: fila fila …` con
`O` un punto y `.` vacía; el tamaño es obligatorio, porque en un toro el borde vacío forma parte del conjunto) y comprueba
que cada punto tiene como mucho `k` de sus 8 vecinas (el grafo de los reyes), con las filas y columnas cerradas
(`topology: "torus"`, por defecto; en un lado de 1 o 2 una vecina puede ser la misma casilla varias veces) o no
(`"plane"`). `population` o `populations` (una lista separada por comas, en el orden del fichero, como los términos de una
secuencia) fijan los números de puntos, `count` el número de tableros, y `distinct` (activo por defecto) rechaza dos
tableros iguales salvo las simetrías del tablero, con las traslaciones del toro. Distinguir los tableros cuesta, por
tablero, sus simetrías × sus puntos (× sus puntos otra vez en el toro); más de 10⁸ pasos en total se rechaza antes de
comparar nada: para conjuntos más grandes, pon `distinct` en false. Cada tablero se dibuja entero y con marco.

**`data.dependent3d`** y **`anim.dependent3d`** hacen lo mismo en tres dimensiones: cajas de cubos
(`"format": "boards3d"`, una caja por línea, `WxHxD: capa | capa | …`, empezando por la capa de abajo), cada punto con
como mucho `k` de sus 26 vecinos, en el toro 3D o dentro de la caja. `distinct` rechaza dos cajas iguales salvo las
simetrías de la caja (las permutaciones de los ejes que conservan sus lados, con las 8 reflexiones: 48 para un cubo) y las
traslaciones del toro. Cada punto es un cubo unidad en vista isométrica, dibujado solo con desigualdades enteras y pintado
en orden creciente de x + y + z; `explode` separa las capas, porque en isométrica (x, y, z) y (x + 1, y + 1, z + 1) caen en
el mismo sitio, y `repeat` dibuja varios periodos. La animación gira una caja por cuartos de vuelta, construyéndola capa a
capa. Distinguir las cajas tiene el mismo límite que los tableros (10⁸ pasos en total), los cubos que pintar por los
píxeles de un cubo no pasan de 4 × 10⁷, y los fotogramas de la animación (cuartos × capas) cuentan en el presupuesto de
píxeles de toda animación; los tres se comprueban antes de hacer nada.

**`data.bits`** dibuja los términos de un b-file en binario, uno por fila, con las unidades a la derecha. `combs`
(`n:principio,paso,cuántos; …`) dice que los unos de a(n) están exactamente en principio, principio + paso, …, y cuántos son, y
`ones` (`n:k; …`) que hay k; se comprueban todos los bits con enteros exactos antes de dibujar nada. Un término dibujado sin su
peine se rechaza, salvo con `complete` en false. `scale` es `each` (cada fila a su ancho) o `common`; si una columna de píxeles
lleva varios bits, es un uno cuando lo es alguno.

**`data.triangle`** lee triángulos rectángulos de lados racionales (`n a b c` por línea, enteros o fracciones p/q,
`"format": "triangles"`), los certificados de los números congruentes, y comprueba a² + b² = c², a·b/2 = n, lados
positivos, n libre de cuadrados y sin repetidos, con fracciones exactas; el rechazo da la diferencia exacta. Los decimales
se rechazan: no serían exactos.

**`data.rank`** lee puntos racionales de las curvas y² = x³ − n²x (`"format": "ecpoints"`, una curva por línea,
`n x1 y1 x2 y2 …`, enteros o fracciones p/q, como mucho 8 puntos) y demuestra que el rango es al menos el número de
puntos. Comprueba que cada punto está en la curva con y ≠ 0 (luego tiene orden infinito: la torsión es O, (0, 0) y
(±n, 0)), y que ninguna de las (2^k − 1) · 4 sumas de una elección no vacía de los puntos y un punto de torsión es el doble
de un punto racional: para un doble, x, x − n y x + n serían cuadrados, así que basta con uno que no lo sea, lo que
muestra su signo o un primo impar p para el que no es un cuadrado módulo p (criterio de Euler), el primero hasta
`max_prime`. Entonces los puntos son independientes módulo 2E(Q) y la torsión, y el rango es al menos k. Una combinación
que cae en la torsión o en 2E, un punto fuera de la curva o un testigo que falta se rechazan con su nombre. Solo se
demuestra una cota inferior. La torsión y el criterio de duplicación están demostrados en Lean 4 en
[congruent-number-curves-lean](https://github.com/joelcanary/congruent-number-curves-lean). `rank`, `curves` y
`squarefree` atan la receta al fichero.

Con `exact: true` la figura afirma el rango. exactfig calcula el rango de 2-Selmer de la curva con un 2-descenso completo (las
matrices de Monsky sobre F₂), que acota el rango por arriba, y solo dibuja la curva si los puntos llegan a esa cota. En los 915
n sin cuadrados menores que 1500 se comparó esa cota con PARI/GP 2.19 (`ellrank`): coinciden en todas las curvas. En 779 es igual
al rango que demuestra PARI; en las demás los puntos no pueden alcanzarla y la figura se rechaza.

**`data.pratt`** lee un certificado de primalidad de Pratt (`"format": "pratt"`): un primo por línea, `p g q1^e1 q2^e2 …`,
un testigo g y la factorización de p − 1; la primera línea es el primo que se prueba y cada factor mayor que 2 tiene su
propia línea. Antes de dibujar comprueba, con aritmética entera exacta, que los factores multiplican p − 1, que
g^(p−1) ≡ 1 y g^((p−1)/q) ≢ 1 (mód p) para cada q (Lucas), que ningún factor se queda sin su línea y que no sobra ninguna
línea; `prime` y `primes` fijan el número probado y el número de líneas. Encontrar el certificado exige factorizar p − 1
y se hace fuera; comprobarlo cuesta unas pocas exponenciaciones modulares por línea. Un número compuesto no tiene
certificado, así que ningún fichero puede hacer que esta figura mienta.

**`data.circuit`** lee un circuito booleano (`"format": "circuit"`): `inputs n`, luego una puerta por línea
`nombre = op a b` (op es and, or, xor, nand, nor, xnor, andnot = a ∧ ¬b, notand = ¬a ∧ b, ornot, notor, o una tabla como
`t0110` con op(0,0), op(0,1), op(1,0), op(1,1)), con argumentos x1..xn o puertas anteriores, y `output nombre` al final.
Antes de dibujar evalúa todas las puertas en las 2^n entradas a la vez (un bit por entrada, n ≤ 20) y compara la salida
con `function` (`mod M R`, `threshold K`, `parity` o `table HEX`, con el bit m = el valor en la entrada m y x_i = el bit
i − 1 de m); el rechazo dice la primera entrada en la que no coinciden. `inputs`, `gates` y `strict` (ninguna puerta sin
usar) fijan el tamaño. Un circuito es una cota superior; que no exista uno más pequeño necesita una refutación, que
`proof_sha256` puede nombrar.

**`data.circuit_refutation`** comprueba esa refutación: una prueba LRAT (como en `data.refutation`) contra una fórmula
que exactfig escribe a partir de `function`, `inputs` y `gates` = s, y que dice que algún circuito de s puertas de dos
entradas (cualquiera de las 16 operaciones) tiene su última puerta igual a la función en todas las entradas. Un circuito
más pequeño se completa hasta s puertas con puertas que copian un argumento, así que la fórmula se puede satisfacer
exactamente cuando el tamaño es como mucho s, y una prueba comprobada demuestra que es al menos s + 1. El orden de las
variables y las cláusulas está documentado en el módulo, para que cualquier herramienta de pruebas pueda apuntar a él.

**`data.bounds`** dibuja una tabla de lo que se sabe de una familia de números (números de Ramsey, de van der Waerden, de
Schur, tamaños de circuitos mínimos): `"format": "bounds"`, filas de casillas separadas por comas, puntos y coma o
tabuladores, la primera fila la esquina y las etiquetas de columna, y luego la etiqueta y las casillas de cada fila. Una
casilla es un entero (`9`, cifras ASCII),
una cota (`>170`, `>=171`, `<46`, `<=45`; también `≥` y `≤`), un intervalo (`43..46`), `?` o
`-`. Cada una se lee como los enteros que admite, y antes de dibujar exactfig comprueba que ningún intervalo está vacío,
el número de casillas exactas y de cotas (`exact`, `bounded`), que los valores no bajan a lo largo de las filas, las
columnas o ambas (`monotone`: rechaza cuando lo menos que admite una casilla está por encima de lo más que admite otra
posterior), que la tabla es simétrica (`symmetric`, para R(s, t) = R(t, s)), y que las casillas que cita un pie
(`claims`, `fila,columna:casilla; …`) admiten exactamente los enteros dichos. Las casillas se colorean por tipo
(Okabe–Ito por defecto) y llevan su valor escrito en la fuente de 3×5, así que la tabla se lee sin el color.

**`data.enclosures`** dibuja encierros certificados, los números que una prueba asistida por ordenador solo conoce dentro de una bola
|z − c| ≤ r (un test de Krawczyk, una cuadratura validada): `"format": "enclosures"`, una línea `etiqueta, re, im, radio` por bola,
con decimales exactos en cifras ASCII (`-6.7688`, `3.88e-46`) leídos como fracciones. Antes de dibujar, exactfig comprueba de forma exacta que ninguna
bola contiene el 0, que se libra de él por al menos `min_digits` cifras decimales, que las cotas que cita un pie (`claims`,
`etiqueta:>=30.35; …`) valen para todo valor de la bola y que cada bola queda a menos de una tolerancia de un valor publicado
(`agrees`, `etiqueta:re,im,tol; …`). Cada bola es una barra en escala log10 de r a |c|, con las cifras por las que se libra del 0.

**`math.sandpile`** calcula la identidad del grupo de la pila de arena de una rejilla n × n (Creutz:
e = estab(2·m − estab(2·m)), con m = 3 en todas partes) y comprueba e ⊕ e = e antes de dibujar; un `order` declarado
(n ≤ 14) tiene que ser el determinante del laplaciano reducido, calculado exacto por eliminación sin fracciones: el número
de árboles generadores (teorema de la matriz-árbol).

**Naves** (`data.catalog`, `check: "ship"`, `period`, `shift: "dx,dy"`): cada patrón tiene que volver desplazado (dx, dy)
tras exactamente `period` generaciones, y no ser una traslación de sí mismo antes.

Ejemplos en la galería: [las naves de Conway](gallery/conway-ships.png), [los triángulos de 5, 6, 7 y 157](gallery/congruent-triangles.png)
(el de 157 con numeradores de hasta 48 cifras), [el b-file de A175001](gallery/oeis-a175001.png) con los términos desde n = 11,
[la identidad de la pila de arena de 96 × 96](gallery/sandpile-identity.png), [el árbol de Pratt de 2^127 − 1](gallery/pratt-m127.png) y [un circuito de 9 puertas para MOD_3 con 5 entradas](gallery/mod3-circuit.png), el tamaño mínimo (Knuth, TAOCP 7.1.2).

## Animaciones y vídeo

| Generador | Qué calcula |
|---|---|
| `anim.life` | autómatas celulares tipo Vida con cualquier regla `B…/S…`, en toro o tablero acotado, desde una sopa aleatoria o un patrón clásico (planeador, R-pentominó, bellota, diehard, parpadeador); células vivas coloreadas por edad |
| `anim.wave` | la ecuación de ondas 2-D por leapfrog: doble rendija, una rendija, una fuente puntual, dos fuentes; paredes reflectantes, borde absorbente; estable para número de Courant ≤ 1/√2 (se impone) |
| `anim.lorenz` | el sistema de Lorenz por RK4, con un calentamiento que pasa el transitorio inicial, dibujado como una estela que se apaga |
| `anim.diffuse` | la ecuación del calor sobre una rejilla de datos (FTCS, bordes reflectantes: el total se conserva), estable para α ≤ 1/4 (se impone) |

El nombre de salida elige el contenedor: `.gif` (GIF89a) o `.png` (APNG). Los dos los escribe y los lee el propio exactfig,
mantienen el bloqueo de paleta y se repiten en bucle. El hash de contenido apuntado cubre el tamaño, el número de fotogramas y
el retardo y los píxeles de cada uno, y no depende del contenedor. GIF guarda los retardos en centésimas de segundo, así que
`delay` es múltiplo de 10 ms.

Para compartir, `python -m exactfig video RECETA.json --out clip.mp4 --scale 4` codifica los fotogramas en H.264 con
[FFmpeg](https://ffmpeg.org/) si está instalado. Un MP4 tiene pérdida y **no es verificable**: verifica el GIF/APNG del que sale
(la orden imprime el hash de sus fotogramas).

## Capas y edición

Una receta `compose` apila capas sobre un mismo lienzo. Cada capa es una receta de cualquier generador de imagen, también los
de datos, sin paleta, tamaño ni escala (los hereda), y con un `blend`: `over` (sus píxeles opacos tapan lo de abajo), `under`
(solo rellena lo que sigue transparente) o `mask` (lo de abajo sobrevive solo donde la capa es opaca):

```json
{"generator": "compose", "seed": "fig-plate", "palette": "sci", "size": [256, 256], "layers": [
  {"generator": "data.field", "input": {"path": "data/plate-129.npy"}, "params": {"interval": 0.1}},
  {"generator": "draw.annotate", "params": {"shapes": [
    {"type": "text", "points": [[6, 6]], "text": "U = 1 ON TOP", "r": 2},
    {"type": "arrow", "points": [[128, 200], [128, 120]], "r": 6, "ramp": "paper"}]}}],
 "output": "figure-plate.png"}
```

`draw.annotate` dibuja líneas, polilíneas, polígonos, rectángulos, círculos, marcas, flechas, barras de escala y texto (una
fuente de mapa de bits de 3 × 5 definida en el código), en píxeles o en coordenadas unitarias del lienzo. Como mucho 64 formas
de como mucho 64 puntos, así que una anotación no puede llevar una imagen. La versión y el hash de código de una composición
cubren el generador de cada capa.

Para editar, cambia la receta a mano o con `exactfig edit`, que comprueba el resultado contra el esquema antes de escribirlo:

```sh
python -m exactfig edit examples/recipes/figure-plate.json --set layers.0.params.interval=0.05 --set seed=v2
python -m exactfig record examples/recipes/figure-plate.json --manifest gallery/manifest.json
```

Al volver a apuntar un asset cuya receta o contenido cambió, su entrada guarda lo que era en `history` (hashes de receta y
de contenido, versión del generador, el más reciente primero): el manifiesto documenta sus propias ediciones, y `verify`
comprueba la entrada actual.

## Lean

[`lean/`](lean) contiene Lean 4 puro (solo el núcleo, sin Mathlib), usado de dos formas:

- **Demostrar propiedades de los algoritmos que usa exactfig.** `Line.lean` reescribe la recta de Bresenham de
  `pxmath.line` y demuestra, para todo par de extremos en 0..4, que la recta empieza y acaba en sus extremos, es
  8-conexa y tiene max(|Δx|, |Δy|) + 1 puntos. Su salida para las 2401 rectas con extremos en −3..3 se compara, punto a
  punto, con lo que dibuja exactfig.
- **Calcular datos cuyas propiedades están demostradas, y dibujarlos.** `Life.lean` demuestra que un planeador avanza una
  casilla en diagonal en cuatro generaciones y vuelve tras 32 en un toro de 8 × 8, y que el parpadeador tiene periodo
  exactamente 2; `anim.frames` anima los fotogramas que imprime, fijados por SHA-256. La Vida de exactfig los reproduce
  fotograma a fotograma.

Los teoremas los comprueba el núcleo de Lean (`decide +kernel`), de forma exhaustiva sobre los casos enunciados.
`tests/test_lean.py` no necesita Lean: compara las salidas guardadas con el código de exactfig y rechaza `sorry`, `axiom` o
`native_decide`. Detalle: [lean/README.md](lean/README.md).

El mismo patrón sirve para cualquier cálculo en el que confíes más en Lean que en Python: escríbelo en Lean, demuestra lo que
importe, imprime JSON y dibújalo con `anim.frames` (una sucesión de rejillas) o `data.field` (una rejilla).

## Matemáticas por área

Las áreas de [awesome-math](https://github.com/rossant/awesome-math) y lo que este repositorio ya calcula y dibuja en cada
una. Cada entrada es un generador o una receta de la galería.

| Área | En exactfig | Galería |
|---|---|---|
| Análisis complejo | retratos de fase mejorados (Wegert): ceros, polos y su orden, singularidades esenciales (`math.domain`) | [Wegert](gallery/domain-wegert.png), [z³ − 1](gallery/domain-roots.png) |
| Sistemas dinámicos y caos | bifurcaciones de la aplicación logística (`math.logistic`); atractor de Lorenz por RK4 (`anim.lorenz`); sensibilidad a las condiciones iniciales | [logística](gallery/logistic.png), [Lorenz](gallery/lorenz.gif) |
| Teoría de números | espiral de Ulam de primos o restos (`math.ulam`); círculos de multiplicación modular (`math.modmult`); periodos de Pisano, Thue–Morse, ceros de zeta como sonido (`music.piece`) | [Ulam](gallery/ulam-primes.png), [cardioide](gallery/modmult-cardioid.png) |
| Ecuaciones en derivadas parciales | Laplace (solución exacta de la placa), ecuación de ondas por leapfrog (`anim.wave`), ecuación del calor sobre datos (`anim.diffuse`) | [placa](gallery/plate-temperature.png), [doble rendija](gallery/wave-double-slit.gif), [difusión](gallery/dem-diffusion.gif) |
| Análisis numérico | libm portable (`fmath`: ≤ 1 ulp de sin a log2, 2 ulp en cbrt), predicados de Delaunay exactos, interpolación O(h²), RK4 de orden 4, estabilidad CFL impuesta | [Franke](gallery/franke-linear.png) |
| Geometría computacional | triangulación de Delaunay (giros de Lawson), celdas de Voronoi, campos de distancia con signo, curvas de Bézier, Bresenham | [Voronoi](gallery/stone-slabs.png), [vecino](gallery/franke-nearest.png) |
| Combinatoria y matemática discreta | autómatas celulares tipo Vida con cualquier regla B/S (`anim.life`); catálogos de vidas quietas y osciladores comprobados antes de dibujarlos (`data.catalog`); coloraciones de van der Waerden y Schur, testigos SAT comprobados antes de dibujarlos (`data.coloring`); sistemas L; pilas de arena como sonido | [Vida](gallery/life-conway.gif), [B37/S2378](gallery/life-b37s2378.gif), [vidas quietas](gallery/still-lifes-a175001.png), [helecho](gallery/tree-fern.png) |
| Probabilidad y procesos estocásticos | muestras cuasialeatorias de Halton, muestreo de disco de Poisson, sopas aleatorias con semilla, superficies brownianas fraccionarias (fBm) | [terreno](gallery/terrain-0-0.png) |
| Análisis de Fourier | sumas parciales y fenómeno de Gibbs (`math.fourier`); la transformada discreta de una curva cerrada dibujada como epiciclos (`anim.epicycles`) | [Gibbs](gallery/fourier-square.png), [epiciclos](gallery/epicycles-heart.gif) |
| Señales e información | tramado ordenado (Bayer) y por difusión de error, cuantización a paleta, LZW (GIF), sonificación | [cielo](gallery/sky-dusk.png), [mono](gallery/sky-mono.png) |
| Procesamiento de imagen | remuestreo por área en luz lineal, paletas por median cut y k-medias, bordes de Sobel (`data.image`); segmentación por instancias comprobada y puntuada con exactitud (`data.instances`) | [conversión](gallery/convert-kmeans16-edges.png) |
| Fractales | conjuntos de Julia por tiempo de escape | [Julia](gallery/julia.png) |
| Geografía y superficies | sombreado de relieve (Horn), tinte hipsométrico, curvas de nivel (marching squares) | [relieve](gallery/dem-relief.png), [sombreado](gallery/dem-hillshade.png) |
| Ciencia del color | paletas OKLab: secuencial de luz creciente, divergente simétrica en luz, cíclica a igual luz | todas las figuras |
| Matemática formal | demostraciones en Lean 4 del algoritmo de la recta y de hechos de autómatas, con sus salidas dibujadas y contrastadas | [planeador Lean](gallery/lean-glider.gif) |

**Siguientes pasos evidentes, aún sin hacer.** Cada uno sería un generador puro con una prueba contra un hecho conocido:
el conjunto de Mandelbrot y animaciones de zoom (fractales); agregados de
percolación y su umbral (probabilidad); un tablero de Galton que converge a la binomial (estadística); figuras de Chladni y
modos propios de una membrana (EDP, álgebra lineal); grafos de Cayley de grupos pequeños (teoría de grupos); árboles de
expansión mínima y caminos más cortos (grafos); geodésicas en una esfera o un toro (geometría diferencial).

## Conversión de imágenes

`data.image` convierte una imagen en color real (PNG de cualquier tipo de color de 8 bits, o PPM de Netpbm) en píxeles de
paleta. La imagen es una entrada como cualquier fichero de datos: se nombra en la receta, se fija por SHA-256 y `verify` la
vuelve a leer.

1. **Remuestreo** al tamaño de salida: `area` toma la media exacta, ponderada por área, de los píxeles de origen que cubre
   cada píxel de destino, **en luz lineal** (promediar valores sRGB oscurece todos los bordes entre dos colores: mitad negro
   y mitad blanco tiene que dar sRGB 188, no 128); `nearest` toma el píxel de origen bajo el centro de cada píxel de destino.
2. **Cuantización** a la paleta, color más cercano en OKLab: directamente, tras un desplazamiento de Bayer 8 × 8 (`spread`) o
   con difusión de error de Floyd–Steinberg. `ramp` limita los colores que puede tomar un píxel.
3. **Contorno opcional**: el gradiente de Sobel de la luminosidad OKLab por encima de `edge_threshold`, dibujado en
   `edge_ramp`.

Se puede sacar una paleta de la propia imagen, por median cut (Heckbert) o k-medias en OKLab arrancando de median cut
(determinista: la misma imagen da siempre la misma paleta):

```sh
python -m exactfig palette gallery/data/testcard-480x320.png --k 16 --method kmeans --out testcard-k16.json
```

La salida es un objeto de paleta (colores de oscuro a claro, rampas `all`, `ink`, `paper`) para pegar en el `palette` de una
receta. La imagen de origen de la galería también sale de código (`examples/data/make_data.py`): una rueda de color OKLCh,
cuatro degradados y dos figuras con bordes suavizados.

| | | | |
|---|---|---|---|
| ![origen](gallery/data/testcard-480x320.png) | ![sci](gallery/convert-sci-floyd.png) | ![mono4](gallery/convert-mono4-bayer.png) | ![k16](gallery/convert-kmeans16-edges.png) |
| El origen, 480 × 320 en color real | 120 × 80, paleta `sci`, Floyd–Steinberg | 120 × 80, 4 colores (`mono4`), Bayer 8 × 8 | 120 × 80, 16 colores por k-medias, contorno de Sobel |

## Verificación

```sh
python -m exactfig verify --manifest gallery/manifest.json            # avisos si cambió el código o se recomprimió un fichero
python -m exactfig verify --manifest gallery/manifest.json --strict   # …que entonces son fallos
python -m exactfig verify --json                                       # un informe para máquinas
python -m exactfig crate --manifest gallery/manifest.json --date 2026-11-22 --license CC-BY-4.0   # RO-Crate
python -m exactfig alt --manifest gallery/manifest.json               # el texto alternativo exacto de cada fichero
python -m exactfig cvd --manifest gallery/manifest.json               # pares de colores que un daltónico puede confundir
```

Para cada entrada, en orden: el hash y la forma normal de la receta, el generador y su versión, el hash del código, el hash de
cada fichero de entrada, el hash de contenido de la nueva ejecución, el fichero en disco (píxeles decodificados en PNG, cada
fotograma en GIF/APNG, bytes en MIDI), el bloqueo de paleta, los bytes del fichero (informativos salvo con `--strict`) y, al
final, `manifest_sha256`. Un fallo dice qué difiere: cuántos píxeles y el primero, el primer fotograma distinto, el primer byte
distinto o qué entrada cambió. Código de salida 0 si todo pasa. Especificación: [docs/MANIFEST.md](docs/MANIFEST.md); esquema
JSON: [exactfig/provenance/manifest.schema.json](exactfig/provenance/manifest.schema.json).

**Empaquetar para un repositorio (RO-Crate).** `exactfig crate` escribe `ro-crate-metadata.json` junto al manifiesto, y
la carpeta pasa a ser un [RO-Crate 1.3](https://www.researchobject.org/ro-crate/specification/1.3/) (el empaquetado que lee WorkflowHub y que Zenodo
puede archivar), con el
perfil [Process Run Crate](https://w3id.org/ro/wfrun/process/0.6) (procedencia alineada con W3C PROV): cada figura y cada
fichero de entrada con su tamaño y su SHA-256, y cada figura como una `CreateAction` cuyo instrumento es su generador
(nombre, versión, hash del código), cuyo objeto son sus entradas y los parámetros de la receta, y cuyo resultado es la
figura; `--author` (un nombre o una URL de ORCID) queda como el agente. Antes se lee cada fichero, que tiene que tener
el tamaño y el SHA-256 que apunta el manifiesto, así que el crate nunca describe un fichero que falta o que ha cambiado.
Solo repite lo que dice el manifiesto, sin añadir nada; el mismo manifiesto y ficheros, fecha, licencia, autor y nombre
dan los mismos bytes.

**Texto alternativo, exacto.** Cada fichero apuntado lleva un texto `alt` en el manifiesto, para lectores de pantalla,
el `alt` de una página web o la descripción de figura de una revista. Las herramientas que lo añaden después solo pueden
adivinar qué enseña una imagen; exactfig lo escribe cuando los datos ya han pasado las comprobaciones que declara la
receta, con las propias cifras comprobadas (el texto va en inglés, como los nombres de los generadores). Para el circuito
de la galería: *"A Boolean circuit of 9 two-input gates on 5 inputs that outputs 1 exactly when x1 + … + x5 leaves
remainder 1 on division by 3, checked on all 32 inputs […] 1 on 10 of the 32."* Los generadores que no comprueban nada
llevan su propio resumen, su nombre y su tamaño, y no afirman nada más. `python -m exactfig alt --manifest
gallery/manifest.json` los lista (`--json` para una página); `verify` avisa, y con `--strict` falla, si el texto que
escribe esta versión no coincide con el apuntado; el RO-Crate lo usa como descripción de cada fichero.

**SVG, con la procedencia dentro.** Una receta cuyo `output` acaba en `.svg` se escribe en SVG en vez de PNG: los
mismos píxeles (cada color un `<path>` de rectángulos, `crispEdges`, escalado por el `viewBox`, así que sigue nítido a
cualquier tamaño y decodifica a exactamente los píxeles y el `content_sha256` del PNG), con el texto alternativo exacto
como `<title>` y `<desc>`, y en `<metadata>` la receta en forma normal y su SHA-256, el nombre, la versión y el hash del
código del generador, la versión de exactfig y el SHA-256 de cada fichero de entrada. Quien solo tenga el fichero tiene
lo necesario para volver a hacerlo. `verify` lo decodifica, compara los píxeles y rechaza un SVG cuya procedencia
incrustada no sea la del manifiesto; el decodificador solo acepta lo que escribe exactfig, así que un elemento añadido a
mano o un color cambiado falla. El [`mod3-circuit.svg`](gallery/mod3-circuit.svg) de la galería es el circuito de
arriba, en SVG. El SVG de una figura de píxeles pesa más que su PNG (de diez a veinte veces): es para imprimir, para
diapositivas y para páginas que se amplían, no para ahorrar bytes.

**Lectores daltónicos.** `python -m exactfig cvd --manifest gallery/manifest.json` simula la protanopia, la
deuteranopia y la tritanopia (Machado, Oliveira y Fernandes 2009, severidad completa, en sRGB lineal) sobre los colores
que de verdad usa cada imagen apuntada, y da para cada visión el par más cercano (distancia OKLab; unos 0,02 apenas se
nota, 0,1 se ve claro) y cuántos pares quedan por debajo de `--min` (0,06 por defecto). Informa y no juzga: una rampa
secuencial tiene vecinos cercanos a propósito, mientras que los colores que significan cosas distintas deberían quedar
separados. Pasado por esta galería encontró dos de los cuatro colores del testigo de van der Waerden a 0,017 para una
persona con deuteranopia, máscaras de instancias a 0,008, y las celdas 0 de las figuras de circuitos casi del color del
fondo (0,027 para cualquier visión). Desde la 0.12.0 esas figuras usan la rampa `cat` (los siete colores categóricos de
Okabe e Ito, todos los pares a 0,076 o más en las cuatro visiones) y `data.circuit` 2 colorea las operaciones que usa
el circuito y dibuja sus celdas 0, cables y entradas en grises que no chocan con `cat`: ningún par suyo baja de 0,06 en
ninguna visión, y una prueba lo vigila.

## API de Python

```python
from exactfig.render import render                      # receta → Rendered (bytes, hash de contenido, tamaño, fotogramas)
from exactfig.data import io, field, scatter              # lectores, muestreo, sombreado, curvas de nivel, Delaunay
from exactfig import fmath                                # sin, cos, atan2, exp, log, pow, cbrt, hypot portables
from exactfig.forge.motion import lorenz_path, life_step  # las simulaciones de las animaciones

out = render({"generator": "anim.life", "seed": 7, "palette": "sci", "size": [64, 48],
              "params": {"rule": "B36/S23", "frames": 60}, "output": "highlife.gif"})
open("highlife.gif", "wb").write(out.data)
tris = scatter.delaunay([0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0])     # tríos de índices en sentido antihorario
```

## Reproducibilidad numérica

`sin`, `pow` y compañía de la biblioteca del sistema pueden diferir en el último bit entre bibliotecas de C, y código C como
`math.hypot` puede compilarse con multiplicación y suma fusionadas (FMA); cualquiera de las dos cosas puede mover un píxel que
esté en un umbral. Por eso los generadores usan `exactfig.fmath`, que construye `sin`, `cos`, `atan`, `atan2`, `exp`, `log`,
`log2`, `pow`, `cbrt`, `hypot` y las distancias solo con `+ − × ÷` y `sqrt` (todas con redondeo correcto en IEEE 754), según
fdlibm. Precisión frente a la biblioteca del sistema: 1 ulp como mucho en sin, cos, atan, atan2, exp, log y log2; 2 ulp en cbrt;
error relativo de pow menor que 2·10⁻¹⁴. Los argumentos fuera de la reducción exacta se rechazan, nunca dan un resultado
erróneo en silencio. Las pruebas fijan resultados de fmath como patrones de bits y fallan si el código del paquete llama a las
funciones trascendentes del sistema o a `**` con decimales. Los predicados de Delaunay son exactos (aritmética entera) y los
números de los ficheros de entrada los lee el `float` de Python, con redondeo correcto. La galería se reproduce exacta en
x86-64 y ARM64, en dos sistemas operativos.

## Cuando algo falla

exactfig nunca responde a un error con un traceback de Python. Todo rechazo es una línea, `exactfig: qué y por qué`, y el
código de salida dice de qué tipo fue:

| Código | Significado |
|---|---|
| 0 | hecho (en `verify`: todo se reproduce exactamente) |
| 1 | `verify` encontró una obra que no se reproduce; el informe dice cuál y cómo |
| 2 | se rechazó tu entrada o tu entorno (una receta, un fichero de datos, una ruta, una herramienta que falta) |
| 3 | error interno: un fallo de exactfig, no de tu entrada. Repite con `EXACTFIG_DEBUG=1` para ver el traceback y avísalo |
| 130 | interrumpido (Ctrl+C) |

Lo que suele pasar y qué hacer:

| Ves | Por qué | Haz |
|---|---|---|
| `not UTF-8 text (byte …)` | el fichero se guardó con otra codificación (Latin-1, Windows-1252) | guárdalo en UTF-8. El BOM de UTF-8 (Bloc de notas) y UTF-16 con BOM (`>` en Windows PowerShell 5) se leen tal cual |
| `'1,5' is not a number (decimal commas …)` | comas decimales, como las escriben las hojas de cálculo en español | exporta con punto decimal |
| `input '…' changed: sha256 …` | el fichero de datos no es el que fijó la receta | si los datos nuevos son los buenos, vuelve a grabar la receta; si no, recupera el fichero |
| `output '../x.png' must … stay inside its folder` | un nombre de salida que escribiría en otro sitio (una receta ajena no puede sobrescribir tus ficheros) | usa un nombre relativo normal |
| `input path '…': no control, line-separator or bidirectional characters` (o `output '…': …`) | el nombre lleva un carácter de control (un tabulador, un salto de línea), un separador de línea o de párrafo o un cambio de dirección del texto, que llegaría tal cual a los mensajes y al nombre del fichero escrito | cambia el nombre del fichero |
| `output 'x.bmp': an image is written as .png` | la extensión no corresponde a lo que se escribe | imágenes `.png`; animaciones `.gif`, `.png` o `.apng`; MIDI `.mid` |
| `… frames of … is more than 64000000 pixels` / `… cell-steps` | la animación o la simulación sería demasiado grande o tardaría horas; se rechaza antes de calcular nada | menos fotogramas, menor tamaño o escala, menos pasos por fotograma |
| `no such manifest` / `not in …manifest.json` | a `verify` se le dio una ruta que no existe | revisa la ruta: comprobar nada nunca cuenta como aprobado |
| `damaged PNG …` / `truncated PNG …` | la imagen está cortada o corrupta | vuelve a exportarla |
| `generator source changed since recording` | el código de un generador no es el que hizo la obra | es un aviso; con `--strict`, un fallo. Si el cambio es intencionado, vuelve a grabar |
| `ffmpeg is not installed` | `video` necesita FFmpeg | instálalo, o comparte el GIF/APNG, que `verify` sí puede comprobar |

**Dónde funciona.** Python 3.10 o posterior, solo la biblioteca estándar, en Linux, macOS y Windows (los tres en
integración continua, con Python 3.10 a 3.14), en x86-64 y ARM64 con los mismos bits; `exactfig selftest` comprueba
una máquina en segundos. Las rutas con espacios y tildes funcionan; la consola de Windows se pasa a UTF-8 para los
mensajes. exactfig nunca usa la red.

**Cómo se prueba.** [`tests/misuse_bench.py`](tests/misuse_bench.py) lanza la línea de comandos, un proceso por caso, con
150 errores que un usuario puede cometer de verdad (codificaciones equivocadas, ficheros truncados y corruptos,
tamaños absurdos, rutas que intentan salir de su carpeta, manifiestos rotos, FFmpeg ausente…) y falla si algún caso acaba
en traceback, se cuelga, sale bien cuando no debía o se rechaza sin mensaje. Corre con la batería de tests.

## Límites

- **Velocidad.** El paquete de Python: un campo de 256 × 256 tarda de uno a dos segundos; las animaciones de la galería, de segundos a un
  minuto. Los tamaños tienen límite (2048 px por lado en figuras de datos; 1000 fotogramas y 64 millones de píxeles por
  animación).
- **La compresión PNG y GIF** puede cambiar entre implementaciones; `verify` compara píxeles decodificados y los bytes del
  fichero son informativos salvo con `--strict`.
- **El MP4** es solo para compartir (tiene pérdida).
- **Elegir se permite.** Quedarse con la semilla más bonita es curaduría, y la semilla está en la receta.

## Arquitectura

```
exactfig/
  fmath.py       funciones trascendentes portables (algoritmos de fdlibm, solo operaciones básicas IEEE 754)
  data/          io (qué lector toma cada formato), readers/ (un módulo por familia: rejillas, ciencia, imágenes, tableros,
                 instancias, números, lógica, tablas, registros), exact (fracciones exactas), values (condiciones y
                 afirmaciones), field (muestreo, sombreado, marching squares), scatter (Delaunay exacto)
  pixel/         pxmath (tramado, ruido, Worley, autómatas, fractales, Bézier, Bresenham, SDF, disco de Poisson), paletas
                 (OKLab), cuantización con paleta bloqueada, lienzo de índices, escritores y lectores PNG, SVG y GIF/APNG, export
  forge/         generadores: datavis (data.field, data.scatter, data.image), catalog, coloring, refutation, instances,
                 sequence, bits, triangle, rank, descent, pratt, table, rawbytes, circuit, circuit_refutation, sandpile (los data.* que comprueban antes de
                 dibujar), motion (anim.*), mathviz (math.*), annotate (draw.annotate), tiles, flora, skies, icons, sprites;
                 describe (el texto alternativo exacto de cada figura)
  music/         sucesiones, armonía (Viterbi), conducción de voces, compositor, escritor de MIDI estándar
  provenance/    record, verify, esquema JSON del manifiesto, crate (exportación a RO-Crate), bundle (.pyz)
  registry.py    los generadores, sus versiones y sus esquemas cerrados de parámetros
  render.py      receta → forma normal → salida
  cli.py         la línea de órdenes; stream.py recetas por una tubería; selftest.py la prueba de la máquina; rng.py el generador con semilla
lean/            demostraciones y programas Lean 4 cuyas salidas exactfig dibuja y contrasta
examples/        recetas y el código que hace los conjuntos de datos de ejemplo
gallery/         las salidas apuntadas, sus datos y manifest.json
```

El núcleo (todo lo que calcula una figura) es puro y la capa exterior (ficheros, línea de órdenes, manifiesto) es fina; una
prueba lo impone. Ver [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): capas, invariantes y cómo añadir un generador.

## Port a Rust

exactfig se está portando a Rust en este mismo repositorio (`rust/`), módulo a módulo, hasta que sea solo Rust. Un módulo
cuenta como portado cuando reproduce el de Python bit a bit: el paquete de Python escribe los casos (entradas y salidas como
patrones de bits IEEE 754, imágenes por el hash de sus píxeles) y los tests de Rust se comparan con ellos, en Linux, macOS y
Windows en la CI. Portado hasta ahora: `fmath` (7.124 casos, todos idénticos), `sha256` y `rng` (1.102 casos, secuencia a
secuencia), `png` (con su propio deflate e inflate; cada PNG de la galería da los píxeles que guardó el manifiesto, y 311
ficheros fabricados o dañados dan los mismos píxeles o el mismo error que en Python), `anim` (los escritores y lectores
de GIF y APNG, LZW incluido: 300 animaciones aleatorias dan los bytes GIF y los fotogramas de Python, y 1.227 ficheros,
fabricados o dañados, los mismos fotogramas o el mismo error), `palette` (OKLab en los dos
sentidos, las tres paletas incluidas reconstruidas hasta el hexadecimal, el color más cercano: 2.320 casos), y `pxmath` y
`canvas` (ruido, Worley, autómatas, fractales, curvas, tramado, disco de Poisson, todas las primitivas de dibujo, el
sombreado y el contorno: 4.203 casos, entre ellos 120 dibujos al azar comparados píxel a píxel). Cuarenta y cuatro
generadores ya van de la receta al PNG, al GIF o al MIDI: `render` con los esquemas cerrados de `registry`, los ocho de `forge.*`
(baldosas de piedra, terreno y cueva, bichos, gemas, árboles, cielos, Julia), seis de `math.*` (`domain`, `logistic`,
`ulam`, `modmult`, `fourier`, y `sandpile` con el orden exacto de su grupo, sobre enteros de cualquier tamaño de
`bigint`), los dos que dibujan datos, `data.field` y `data.scatter`, con sus ficheros de entrada fijados por SHA-256,
`data.dependent` y `data.dependent3d` (tableros de casillas y cajas de cubos comprobados antes de dibujarlos),
`data.sequence` y `data.bits` (los términos de b-files de la OEIS en barras o en binario, sobre enteros de cualquier
tamaño, redondeados correctamente donde se vuelven píxeles), `data.triangle` y `data.coloring` (triángulos rectángulos
de lados racionales y coloraciones de 1..n, comprobados en fracciones exactas y contra sus progresiones o sumas antes de
dibujarlos), `data.rank` (cotas inferiores del rango de las curvas de los números congruentes: cada suma de los puntos
con la torsión, comprobada fuera de 2E con su testigo), `data.pratt` (un certificado de primalidad comprobado línea a
línea, con potencias modulares sobre enteros de cualquier tamaño, y dibujado como árbol), `data.catalog` (un catálogo
de patrones de células simulado en el plano infinito antes de dibujarlo: vidas quietas, estrictas o no, osciladores y
naves), `data.image` (una imagen PNG o PPM remuestreada en luz lineal y tramada a la paleta, con un contorno de
Sobel), `data.instances` (máscaras de instancias, en RLE de COCO o en celdas, comprobadas antes de dibujarlas: ninguna
vacía, ninguna solapada, los TP, FP, FN y PQ declarados iguales a los exactos y el pie de figura igual al `meta` de los
datos), `data.circuit` (un circuito booleano comprobado en cada una de sus 2^n entradas contra la función
declarada, 64 entradas por palabra de máquina, y dibujado por profundidad), `data.refutation` (una prueba LRAT de que
1..n no se puede colorear, comprobada por propagación unitaria inversa contra la fórmula que exactfig escribe desde la
afirmación), `data.circuit_refutation` (una prueba LRAT de que ningún circuito de s puertas calcula una
función, comprobada igual contra la fórmula de la afirmación), `data.bounds` (una tabla de valores exactos y cotas
sobre enteros de cualquier tamaño, comprobada en orden, simetría y las casillas que cita un pie), `data.enclosures`
(bolas certificadas |z − c| ≤ r en fracciones exactas, comprobadas: que excluyen el 0 por las cifras declaradas, y
contra las cotas y los valores publicados que cita un pie), `data.table` (tablas y registros: condiciones, intervalos de
tiempo, afirmaciones) y `data.bytes` (los bytes de cualquier fichero, sus bloques repetidos y su entropía), con el rango exacto
de `data.rank` por 2-descenso (3.061 valores de n comparados), los lectores de `dataio` (CSV, PGM, NPY y JSON, secuencias de rejillas, tableros, cajas, b-files, triángulos,
coloraciones, puntos de curvas, certificados de Pratt, catálogos de patrones, imágenes PNG y PPM, máscaras de
instancias, circuitos, pruebas LRAT, tablas de cotas, bolas certificadas, tablas y JSON Lines, rejillas de Esri, Matrix Market y FITS, a los mismos valores y con los mismos mensajes: 3.360 ficheros al azar o dañados) y la triangulación de Delaunay exacta de `scatter`, `draw.annotate` con `compose`, que apila cualquiera de
ellos en capas, y siete animaciones, `anim.life`, `anim.wave`, `anim.lorenz`, `anim.diffuse`, `anim.epicycles`,
`anim.frames` (rejillas calculadas fuera, por Lean por ejemplo) y `anim.dependent3d`, escritas en GIF (los mismos bytes que Python) o APNG,
y `music.piece` (sus 57 fuentes, la armonía de Viterbi, la conducción de voces y el fichero MIDI estándar, los mismos
bytes que Python). Sus 73 piezas de la galería dan los píxeles o los bytes del manifiesto, y 7.231 recetas al azar,
más de un tercio de ellas inválidas a propósito, dan los mismos píxeles o bytes o el mismo mensaje de error que Python.
Cada figura sale además con su texto alternativo exacto (`forge::describe`, con las comprobaciones que pasaron sus
datos), y las 2.435 recetas de esos fixtures que dibujan dan el texto de Python carácter a carácter. Una imagen
cuyo `output` acaba en `.svg` se escribe como la escribe Python, con ese texto y la procedencia dentro: las 2.058
recetas de imagen de esos fixtures dan el fichero de Python byte a byte, y el lector da la respuesta o el rechazo de
Python en 1.309 ficheros buenos y alterados. Los manifiestos se graban y se verifican como los graba y los verifica
Python (las mismas entradas, los mismos informes), y `cargo build --release` da un programa `exactfig` con todas las
órdenes del de Python y la misma salida: 87 líneas de órdenes comparadas (salida, errores, código de salida y los
ficheros que escriben), y la galería grabada por cualquiera de los dos pasa el `verify --strict` del otro. En las 68 figuras de la galería, el programa de Rust va de 5,9 a 41 veces más
rápido que Python, unas 12 veces en la figura mediana. Es la orden `exactfig render` entera para cada figura, arranque
incluido, el mejor de tres intentos en el mismo ordenador, medido en diciembre de 2026: las animaciones largas son las
que menos ganan, y el tratamiento de imágenes, los mapas de relieve y los coloreados de dominio los que más. Por sí
solo, un coloreado de dominio grande (`exp(1/z)` a 1024 × 1024) tarda 0,25 s frente a 24,6 s, unas 100 veces más
rápido. `cargo run --release --example render -- receta.json salida.png` dibuja una receta, con `--base DIR` para la
carpeta de los ficheros de entrada. Los bytes del
PNG no son los de Python (su zlib frente a nuestro deflate), y por eso `verify` compara píxeles. El port y las recetas al azar
encontraron además varios fallos del paquete de Python, arreglados en los dos (ver el CHANGELOG). El paquete de Python
sigue siendo la referencia: los fixtures salen de él, y el `code_sha256` de cada generador sigue siendo el hash de su
fuente en Python.

```sh
cd rust && cargo test --release
cargo run --release -- selftest --gallery ../gallery/manifest.json    # el programa de Rust, como python -m exactfig
```

## Referencias

La lista completa, con autores y años, está en la versión en inglés: [README.md#references](README.md#references).

## Citar

exactfig es software en fase alfa, y el formato de las recetas todavía puede cambiar. Si lo usas, nómbralo con su
versión y un enlace a este repositorio, para que las figuras se puedan reproducir; por ahora, no lo cites como referencia
formal. [CITATION.cff](CITATION.cff) recoge el nombre, el autor, la versión y la licencia. Si una publicación usa una
figura de exactfig, publica con ella su manifiesto (o su `manifest_sha256`): es lo que permite a quien la lea
comprobarla. Cambios por
versión: [CHANGELOG.md](CHANGELOG.md).

## Contribuir, seguridad, licencia

Ver [CONTRIBUTING.md](CONTRIBUTING.md) y [SECURITY.md](SECURITY.md). Licencia: [Apache License 2.0](LICENSE). Dos ficheros de datos de la galería vienen de otro repositorio con licencia MIT, como dicen sus cabeceras: `gallery/data/b175001.txt` y `gallery/data/A175001-n14.txt`.
