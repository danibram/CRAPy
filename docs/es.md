# CRAPy en español

**Tu agente pasa las pruebas. CRAPy le dice cuándo el código es una chapuza.**

Un agente para cuando las pruebas pasan. La función de 60 líneas que acaba de empeorar se queda ahí hasta que la encuentras tú al revisar. CRAPy se la señala antes al agente, con archivo, línea, medida y límite, y termina con código 1 hasta que la arregla.

[Web, en inglés](https://crapy.konae.app) · [README en inglés](../README.md) · [Todo lo que hace, en inglés](features.md) · [Referencia técnica](reference.md) · [Migración desde crap4ts](migration.md)

## ¿Funciona?

Le pedimos a Claude Sonnet 5.6 los mismos 12 cambios en archivos de Python y TypeScript, con y sin los avisos de CRAPy en el script de comprobación que ejecutaba. Hizo cada cambio tres veces de cada forma, 36 ejecuciones por opción. Todas pasaron todas las pruebas.

| | Solo pruebas | Pruebas y CRAPy |
| --- | ---: | ---: |
| Dejó una función por encima del límite de complejidad | 33 de 36 | **0 de 36** |
| Complejidad mediana de la peor función | 29,5 | **9** |
| Tareas ganadas a ciegas según otros dos modelos | 0 de 12 | **12 de 12** |
| Coste medio por ejecución | 0,08 $ | 0,10 $ |

Eran archivos pequeños que escribimos para la prueba, y todos partían de una función que ya superaba el límite. Pedir código fácil de mantener en una frase también ayudó, pero 13 de 36 resultados siguieron por encima. [Lee el estudio](../research/feedback.md) o [comprueba las cifras](../research/feedback.json).

## Dáselo a tu agente

[Instala el comando `crapy`](#instalar-y-probar) y añade la Skill a tu proyecto. Funciona con Claude Code, Codex, Cursor y [otros agentes](https://github.com/vercel-labs/skills).

```sh
npx skills add danibram/CRAPy
```

En Claude Code también puedes instalar el [plugin](agents.md#claude-code) en lugar de la Skill.

```text
/plugin marketplace add danibram/CRAPy
/plugin install crapy@crapy
```

Si tu agente no admite Skills, copia [estas instrucciones](../examples/agents/AGENTS.md) en tu `AGENTS.md` o `CLAUDE.md`. El agente ejecutará un comando antes y después de cada cambio.

```sh
crapy . --diff=HEAD --ratchet
```

- **Solo responde por lo suyo.** Los problemas antiguos no hacen fallar la comprobación. Añadir uno o empeorarlo, sí.
- **Sabe por dónde empezar.** `gallery.ts:23 searchGallery  cognitive 22 -> 29 (limit 20)` indica la función, el cambio y el límite.
- **No aprueba por accidente.** Si CRAPy no puede leer un archivo, termina con código 2 y explica por qué.
- **No necesita nada más.** No hay servidor, cuenta ni clave, y tu código no sale de tu ordenador.

## Instalar y probar

En macOS o Linux con glibc, puedes instalar CRAPy desde el [tap de Homebrew](https://github.com/danibram/homebrew-tap).

```sh
brew install danibram/tap/crapy
```

El siguiente script instala la última versión en `$HOME/.local/bin` después de comprobar su suma SHA-256. En Windows, sigue las [instrucciones para PowerShell](releases.md#windows-x64).

```sh
curl -fsSL https://raw.githubusercontent.com/danibram/CRAPy/main/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
crapy src
```

Con Rust 1.94 y compiladores de C y C++ también puedes usar `cargo install crapy --locked`.

CRAPy imprime un resumen y una línea por problema. En [este ejemplo](../examples/review/shipping.ts), las dos ramas de una condición devuelven el mismo precio.

```text
examples/review/shipping.ts:2 shippingCost  identical_branches 1.00 (max 0)
```

| Comando | Qué muestra |
| --- | --- |
| `crapy src --functions` | Todas las funciones con sus medidas |
| `crapy src --explain` | Por qué pierde puntos cada función |
| `crapy src --context` | Funciones copiadas, ciclos de importación en JS/TS y módulos que nadie importa |
| `crapy src --coverage coverage/lcov.info` | Código complejo que tus pruebas apenas tocan |
| `crapy src --json` | Un informe para scripts |

El código de salida 0 indica que puedes continuar, el 1 pide revisión y el 2 avisa de que CRAPy no ha podido verificar el código.

## Qué hace fallar la comprobación

- Una complejidad cognitiva superior a 20, es decir, un flujo de control difícil de seguir
- Más de 80 líneas de código, si además la complejidad cognitiva supera 5
- Más de 4 niveles de anidamiento
- Una condición cuyas ramas hacen lo mismo

Todo lo demás es un aviso. Puedes [cambiar cualquier límite](reference.md#configure-a-decision) en un archivo TOML o copiar [`examples/strict.toml`](../examples/strict.toml) para conservar los límites de CRAPy 0.2.

Probamos estos límites en proyectos públicos. Los revisores de IA habrían cambiado [76 de 100](https://github.com/danibram/CRAPy/blob/main/research/recalibration.md) funciones señaladas en una muestra de diez proyectos y [73 de 100](https://github.com/danibram/CRAPy/blob/main/research/release-confirmation.md) en otra de diez distintos. Solo 2 de esas últimas 100 eran de JavaScript, demasiado pocas para confirmar los límites en ese lenguaje.

CRAPy mide la mantenibilidad. No determina si el código es correcto, y ninguna persona que mantenga esos proyectos ha revisado todavía los resultados.

## Revisar cada pull request

Guarda el [flujo de ejemplo](../README.md#use-in-github-actions) en `.github/workflows/crapy.yml` y elige el directorio con `path`. Con `comment: per-commit`, el bot comenta en cada cambio qué ha mejorado y qué ha empeorado. Añade `fail-on-review: false` para empezar sin bloquear a nadie.

En las [pull requests de ejemplo](../README.md#live-pull-requests) puedes leer la conversación completa, desde el primer aviso hasta el arreglo.

### Fijar el instalador y la versión en otros sistemas de CI

Ejecuta solo el comando `curl` y revisa `install-crapy.sh` antes de añadir este bloque a CI. La URL fija el instalador a un commit concreto. El comando `sh` selecciona CRAPy `v1.0.0` y requiere que los archivos de esa versión estén disponibles.

```sh
set -e
curl -fsSLo install-crapy.sh https://raw.githubusercontent.com/danibram/CRAPy/5818ea362b41241b1622015cfe1a905a45567560/install.sh
sh install-crapy.sh v1.0.0
export PATH="$HOME/.local/bin:$PATH"
crapy --version
```

## Sugerencias experimentales de extracción

CRAPy puede sugerir qué líneas mover a otra función. Todavía no las recomendamos. En [nuestra prueba](../research/feedback.md) perdieron 9 de 12 tareas frente a los avisos sin sugerencias. Para probarlas, añade `hints = true` al principio de `policy.toml` y ejecuta `crapy src --config policy.toml`.

CRAPy se distribuye con [licencia MIT](../LICENSE).
