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
| 0 | `continue` | Las funciones cumplen los límites. Puede haber avisos opcionales. |
| 1 | `review` | Revisa las infracciones en `findings`. |
| 2 | `unverified` | Consulta `errors`. Puede faltar cobertura, haber errores de análisis o no haberse encontrado funciones. |

La puntuación de salud estructural va de 0 a 100. Una cifra alta indica una estructura más sencilla según el modelo. El veredicto depende de los límites que hayas configurado. Una función puede tener buena puntuación y superar uno de esos límites.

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

## Configurar los límites

Por defecto, cada función admite hasta 10 puntos de complejidad ciclomática, 15 de complejidad cognitiva, 5 parámetros, 60 líneas de código, 4 niveles de anidamiento y 3 operadores booleanos por expresión. Las ramas idénticas activan la revisión.

Guarda este ejemplo en `crapy.toml` y ejecuta `crapy src --config crapy.toml`.

```toml
parameters = 4
code_lines = 60

[warn]
code_lines = 40
```

Si la función cumple los demás límites, entre 41 y 60 líneas recibe un aviso. A partir de 61 líneas o de 5 parámetros se pide revisión. Los avisos dejan intactos la puntuación y el código de salida.

El [perfil por lenguaje](../profiles/advisory-v2/length.toml) avisa desde 41 líneas en JavaScript, TypeScript y Python, 42 en Go y 47 en Rust. Puedes copiarlo a tu proyecto y pasarlo con `--config`.

## Añadir cobertura

Genera la cobertura con tus pruebas y ejecuta, por ejemplo, `crapy src --coverage coverage/lcov.info --functions`. CRAPy admite LCOV, Istanbul JSON, los perfiles de Go y el JSON de coverage.py. Puedes repetir `--coverage` para informes que cubran archivos distintos.

El índice CRAP combina complejidad ciclomática y cobertura. Si falta cobertura, el informe muestra `n/a` o `null`. Para exigirla en todas las funciones, añade `max_crap = 50` al principio del TOML, antes de cualquier tabla. Consulta la [fórmula y las condiciones de uso](reference.md#add-coverage).

## Cómo se evaluó

Los [estudios](../research/README.md) distinguen los resultados de revisores humanos de los votos de IA. En el [estudio de avisos](../research/warning-calibration.md), 12 revisores de IA evaluaron a ciegas 420 funciones. El perfil eliminó 7 de 99 falsos positivos y conservó 54 de 55 avisos útiles en las muestras finales. Queda pendiente la validación humana independiente de estos avisos.

[CRAPy sustituye a crap4ts](migration.md). Revisa la diferencia entre analizar una ruta completa y bloquear solo regresiones antes de cambiar tu CI.

CRAPy se distribuye con [licencia MIT](../LICENSE).
