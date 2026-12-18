# CRAPy en español

[README en inglés](../README.md) · [Referencia técnica](reference.md) · [Migración desde crap4ts](migration.md)

CRAPy analiza un archivo o directorio y señala qué funciones necesitan revisión. Indica el archivo, la línea, la métrica y el límite que se ha superado. El análisis se ejecuta en local y no necesita compilar ni ejecutar el proyecto que revisas.

**CRAPy sustituye a [crap4ts](https://github.com/danibram/crap4ts).** Si usabas `--fail-regression`, ten en cuenta que CRAPy evalúa todas las funciones de la ruta elegida. Una función antigua puede hacer fallar la primera ejecución aunque nadie la haya modificado.

## Instalar y probar

Para instalar sin Rust, descarga el archivo de la [última versión](https://github.com/danibram/CRAPy/releases/latest) para tu sistema y arquitectura. Comprueba la suma SHA-256, extrae el ejecutable y cópialo a una carpeta del `PATH`. La [guía de instalación](releases.md) incluye comandos para macOS, Linux y Windows. Prueba `crapy --version` y luego `crapy src --functions` en tu proyecto.

### Compilar desde el código fuente

Necesitas [Rust con rustup](https://rustup.rs/) y un compilador de C y C++. El repositorio fija Rust 1.94.0. En macOS puedes usar las herramientas de línea de comandos de Xcode. En Ubuntu puedes instalar `build-essential`.

```sh
git clone https://github.com/danibram/CRAPy.git
cd CRAPy
cargo install --path . --locked
crapy examples/mixed --functions
```

El ejemplo analiza ocho archivos y termina con código 0. Si tu terminal no encuentra `crapy`, comprueba que `$HOME/.cargo/bin` esté en el `PATH`. También puedes ejecutar `cargo run --locked --release -- examples/mixed --functions` sin instalar el binario.

## Interpretar un resultado

Ejecuta `crapy examples/review/shipping.ts --explain`. En la [línea 2](../examples/review/shipping.ts#L2) las dos ramas del condicional calculan el mismo precio. CRAPy muestra `identical_branches` y termina con código 1. Si el envío urgente debe costar 10, la [versión corregida](../examples/review/shipping-fixed.ts) aplica esa tarifa. Compruébalo con `crapy examples/review/shipping-fixed.ts --functions`.

| Código | Veredicto | Qué hacer |
| ---: | --- | --- |
| 0 | `continue` | Las funciones cumplen los límites. Puede haber avisos opcionales. |
| 1 | `review` | Revisa las infracciones en `findings`. |
| 2 | `unverified` | Consulta `errors`. Puede faltar cobertura, haber errores de análisis o no haberse encontrado funciones. |

La puntuación de salud estructural va de 0 a 100. Una cifra alta indica una estructura más sencilla según el modelo. El veredicto depende de los límites que hayas configurado. Una función puede tener buena puntuación y superar uno de esos límites.

## Ejemplos en pull requests

Los [seis PR de demostración](../README.md#live-pull-requests) muestran el cambio, los informes de ambas versiones y el resultado en GitHub Actions. Tres comprobaciones fallan a propósito. Puedes ver qué ocurre al [perder cobertura en JavaScript](https://github.com/danibram/CRAPy/pull/2), [superar el límite de parámetros en Python](https://github.com/danibram/CRAPy/pull/4) o [añadir una función de Rust sin datos de cobertura](https://github.com/danibram/CRAPy/pull/5).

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

CRAPy se distribuye con [licencia MIT](../LICENSE).
