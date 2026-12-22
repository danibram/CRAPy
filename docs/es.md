# CRAPy en español

[README en inglés](../README.md) · [Referencia técnica](reference.md) · [Migración desde crap4ts](migration.md)

CRAPy analiza un archivo o directorio y señala qué funciones necesitan revisión. Indica el archivo, la línea, la métrica y el límite que se ha superado. El análisis se ejecuta en local y no necesita compilar ni ejecutar el proyecto que revisas.

## Instalar y probar

En macOS o Linux con glibc puedes instalar CRAPy sin Rust. El instalador comprueba la suma SHA-256 del archivo antes de instalar la última versión en `$HOME/.local/bin`.

```sh
curl -fsSL https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

Añade la línea `export` al perfil de tu shell para que las nuevas terminales encuentren `crapy`. En Windows, sigue las [instrucciones para PowerShell](releases.md#windows-x64).

Ejecuta este comando desde tu proyecto. Cambia `src` por la ruta que quieras analizar. Si omites la ruta, CRAPy analiza el directorio actual.

```sh
crapy src
```

### Fijar el instalador y la versión en CI

Ejecuta solo el comando `curl` y revisa `install-crapy.sh` antes de añadir este bloque a CI. La URL fija el instalador a un commit concreto. El comando `sh` selecciona CRAPy `v0.2.1`.

```sh
set -e
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/97e2977b4b37af4ff657515ba1e1958c2985fb4b/install.sh
sh install-crapy.sh v0.2.1
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

### Instalar con Cargo

Si tienes Rust y compiladores de C y C++, puedes instalar CRAPy con Cargo.

```sh
cargo install crapy --locked
```

Con Cargo también puedes usar `cargo crapy src` aunque tu proyecto no tenga un archivo `Cargo.toml`. Consulta los requisitos de compilación y otras opciones en la [guía de instalación](releases.md).

## Revisar cada pull request

Guarda el [flujo de ejemplo](../README.md#use-in-github-actions) en `.github/workflows/crapy.yml`. Elige el directorio con `path`. La acción descarga el binario, comprueba su suma SHA-256 y añade anotaciones a GitHub Checks. Con `comment: per-commit` y el permiso `pull-requests: write`, el bot deja un comentario por cada revisión de la PR. Si prefieres que actualice un único comentario, usa `comment: true`. En las PR desde forks solo aparecen las comprobaciones. Si quieres empezar solo con avisos, añade `fail-on-review: false`. Los análisis incompletos seguirán fallando.

## Interpretar un resultado

Desde el repositorio de CRAPy, ejecuta `crapy examples/review/shipping.ts --explain`. En la [línea 2](../examples/review/shipping.ts#L2) las dos ramas del condicional calculan el mismo precio. CRAPy muestra `identical_branches` y termina con código 1. Si el envío urgente debe costar 10, la [versión corregida](../examples/review/shipping-fixed.ts) aplica esa tarifa. Compruébalo con `crapy examples/review/shipping-fixed.ts --functions`.

| Código | Veredicto | Qué hacer |
| ---: | --- | --- |
| 0 | `continue` | Puedes continuar. Las funciones que pasan la revisión pueden tener avisos. |
| 1 | `review` | Al menos una función supera un límite que bloquea. Consulta `findings`. |
| 2 | `unverified` | Consulta `errors`. Puede faltar cobertura, haber errores de análisis o no haberse encontrado funciones. |

La puntuación de salud estructural va de 0 a 100. Una cifra alta indica una estructura más sencilla según el modelo. El veredicto depende de los límites que hayas configurado. Una función puede tener buena puntuación y superar uno de esos límites.

### Cuándo extraer un bloque

Ejecuta `cargo run --locked -- tests/acceptance/cr064.py` desde la raíz del repositorio de CRAPy. El informe incluye esta sugerencia para [`draw`](../tests/acceptance/cr064.py#L84-L105).

```text
tests/acceptance/cr064.py:84 draw  cognitive 22.00 (max 20)
  Lines 100-102 contribute 5 cognitive points.
  Extract lines 97-102 with 4 inputs [per_language, queues, seen, taken]. This leaves cognitive 9.
  The caller keeps 15 code lines and nesting 2.
  The block has no outputs and no early return.
  The extracted function has cognitive 7, nesting 2, 6 code lines.
  Both functions meet the cognitive, nesting and length limits. Stop here.
```

Las líneas 100 a 102 suman cinco puntos de complejidad cognitiva. CRAPy propone extraer [el bucle entero](../tests/acceptance/cr064.py#L97-L102). Así, la complejidad de `draw` bajaría de 22 a 9 y la nueva función tendría 7 puntos.

Extrae el bloque solo si puedes darle un nombre que describa lo que hace. Aquí encaja `take_one_per_project` porque el bucle toma como máximo una muestra por proyecto. Revisa las [entradas y salidas](reference.md#extraction-hints). Aunque el informe dice "no outputs", el bucle quita elementos de las colas y modifica `seen` y `taken`. Conserva esos cambios, ejecuta las pruebas y vuelve a pasar CRAPy. Cuando ambas funciones cumplan los límites, deja de dividirlas.

## Ejemplos en pull requests

En la PR #2, la [primera revisión](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838257669) señaló que `discount` superaba el límite de 10 puntos de CRAP. Tras añadir tres casos de prueba, el [segundo comentario](https://github.com/danibram/CRAPy/pull/2#issuecomment-7838296875) mostró el cambio.

![La PR #2 pasó la revisión de CRAPy. El índice CRAP de discount bajó de 12 a 3 y la cobertura de líneas subió del 0% al 100%.](images/discount.png)

Si antes faltaban datos, el bot indica `n/a`, como en la [PR de Rust](https://github.com/danibram/CRAPy/pull/5#issuecomment-7838299088).

En la [PR de Python](https://github.com/danibram/CRAPy/pull/4), el bot [detecta seis parámetros](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838256289). El siguiente commit agrupa los campos de dirección y el bot [confirma que quedan cuatro](https://github.com/danibram/CRAPy/pull/4#issuecomment-7838296341). Las [seis PR de demostración](../README.md#live-pull-requests) conservan los dos comentarios y enlazan el cambio que resolvió cada aviso.

## Analizar tu proyecto

Desde tu proyecto, cambia `src` por la ruta que quieras analizar. Si omites la ruta, se analiza el directorio actual. Las pruebas que estén dentro de esa ruta también cuentan.

```sh
crapy src
crapy src --functions
crapy src --context
crapy src --json > crapy-report.json
```

La opción `--context` busca cuerpos de función duplicados y ciclos de importación en JavaScript y TypeScript. Estos datos no cambian el veredicto. Para integrar el análisis en CI, conserva el código de salida al [guardar el JSON](migration.md#run-in-ci).

## Límites por defecto

CRAPy mide la mantenibilidad de cada función. Por defecto, cualquiera de estas condiciones activa `review` y el código de salida 1.

- La complejidad cognitiva supera 20.
- El cuerpo tiene más de 80 líneas de código y la complejidad cognitiva supera 5.
- El flujo de control supera los 4 niveles de anidamiento.
- Un condicional tiene ramas idénticas.

En las funciones que pasan la revisión, CRAPy avisa si la complejidad cognitiva está entre 16 y 20, la ciclomática supera 10, hay más de 5 parámetros o una expresión tiene más de 3 operadores booleanos. También avisa si hay más de 80 líneas y la complejidad cognitiva es de 5 o menos. Los avisos no cambian el código de salida.

En la [segunda ronda de recalibración](https://github.com/danibram/CRAPy/blob/main/research/recalibration.md) con diez proyectos nuevos, los modelos de IA hicieron todas las revisiones y consideraron que 76 de las 100 funciones señaladas merecían un cambio.

Para conservar los límites anteriores, guarda [`examples/strict.toml`](../examples/strict.toml) en tu proyecto y ejecuta `crapy src --config examples/strict.toml`. En Rust, usa `Policy::strict()`.

## Configurar los límites

Guarda este ejemplo en `crapy.toml` y ejecuta `crapy src --config crapy.toml`.

```toml
parameters = 4

[warn]
code_lines = 40
```

Con 5 parámetros ya se pide revisión. La tabla `[warn]` sustituye la lista de avisos por defecto. Las funciones que pasan la revisión reciben un aviso si superan las 40 líneas de código. La longitud solo bloquea si hay más de 80 líneas y la complejidad cognitiva supera 5.

El [perfil por lenguaje](../profiles/advisory-v2/length.toml) avisa desde 41 líneas en JavaScript, TypeScript y Python, 42 en Go y 47 en Rust. Puedes copiarlo a tu proyecto y pasarlo con `--config`. Consulta [todos los ajustes](reference.md#configure-a-decision).

## Reglas opcionales

Todas empiezan desactivadas. Añade `[rules]` a `crapy.toml`, copia debajo los ajustes que quieras y ejecuta `crapy src --config crapy.toml --json`. Para desactivar una regla, usa `"off"` o borra su línea.

| Ajuste en `[rules]` | Avisa | No avisa | Lenguajes |
| --- | --- | --- | --- |
| `swallowed_error = "warn"` | `try { guardar() } catch {}` | `try { guardar() } catch (e) { throw e }` | JavaScript, MozJS, TypeScript, TSX, Python, Go, Rust |
| `stub = "warn"` | `function pagar() { /* TODO */ }` | `function pagar() { /* TODO */ return cobrar() }` | JavaScript, MozJS, TypeScript, TSX, Python, Go, Rust |
| `unsafe_cast = "warn"` | `x as any` | `x as unknown` | TypeScript, TSX |
| `redundant_wrapper = "warn"` | `const total = x => sumar(x); export const importe = total(precios);` | `export const total = x => sumar(x); export const importe = total(precios);` | JavaScript, MozJS, TypeScript, TSX, Python |

Estas [reglas](reference.md#optional-syntax-rules) solo avisan. No cambian la puntuación, el veredicto ni el código de salida. Consulta los avisos en `diagnostics` y los lenguajes que cada regla omite en `rules_unavailable`. Aún no hemos medido su precisión en proyectos reales. El estudio [CR-034](plans/tickets.md#v04--ast) sigue pendiente.

## Añadir cobertura

Genera la cobertura con tus pruebas y ejecuta, por ejemplo, `crapy src --coverage coverage/lcov.info --functions`. CRAPy admite LCOV, Istanbul JSON, los perfiles de Go y el JSON de coverage.py. Puedes repetir `--coverage` para informes que cubran archivos distintos.

El índice CRAP combina complejidad ciclomática y cobertura. Si falta cobertura, el informe muestra `n/a` o `null`. Para exigirla en todas las funciones, añade `max_crap = 50` al principio del TOML, antes de cualquier tabla. Consulta la [fórmula y las condiciones de uso](reference.md#add-coverage).

## Cómo se evaluó

Los [estudios](../research/README.md) distinguen los resultados de revisores humanos de los votos de IA. En el [estudio de avisos](../research/warning-calibration.md), 12 revisores de IA evaluaron a ciegas 420 funciones. El perfil eliminó 7 de 99 falsos positivos y conservó 54 de 55 avisos útiles en las muestras finales. Queda pendiente la validación humana independiente de estos avisos.

[CRAPy sustituye a crap4ts](migration.md). Revisa la diferencia entre analizar una ruta completa y bloquear solo regresiones antes de cambiar tu CI.

CRAPy se distribuye con [licencia MIT](../LICENSE).
