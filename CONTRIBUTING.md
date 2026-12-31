# Reglas de desarrollo

Antes de cada commit, desde Linux o, en Windows, desde WSL:

```sh
./revisar.sh
```

Si solo cambiaste documentos, basta `./revisar.sh documentos`, que revisa los commits y los secretos.

Si algo falla, el trabajo no está terminado: se corrige, o se dice qué quedó pendiente y por qué. No hace falta saber Rust para usarlo, porque dice qué archivo y qué línea arreglar. El resultado queda en `reportes/`, que no se versiona.

## Qué revisa

| Paso | En simple | Límite | Herramienta |
| --- | --- | --- | --- |
| Commits | El asunto sigue el formato de abajo. | Todos desde que existen estas reglas | `git log` |
| Secretos | Que no haya llaves ni contraseñas, ni ahora ni en el historial. | 0 | `gitleaks` |
| Duplicado | Que no haya código copiado y pegado. | 3 % | `jscpd` |
| Formato | Todo el código se ve igual, sin discutir estilos. | 120 letras por línea | `rustfmt` |
| Calidad | Errores probables, código confuso, sin usar o funciones enredadas. | 0 avisos, complejidad 15, 7 parámetros | `clippy` |
| Librerías | Que lo de terceros no tenga fallas conocidas, venga de la fuente oficial y tenga licencia compatible. | 0 | `cargo-deny` |
| Pruebas | Que lo que funcionaba siga funcionando, incluida una transcripción completa con voces sintéticas. | Todas | `cargo test` |
| Cobertura | Cuánto de la lógica recorren las pruebas. | 80 % o más | `llvm-cov` |

La cobertura no cuenta la barrita, la terminal ni lo que habla directo con Windows. Eso se prueba a mano, y se anota qué se probó. Las pruebas que transcriben usan las voces Sabina (español) y Zira (inglés) de Windows: en Linux se saltan, y con ellas la cobertura.

## Reglas del código

1. **Nada sale de la compu.** Donna no abre conexiones; `deny.toml` bloquea las librerías de red más comunes. Cualquier excepción se decide antes de programarla, viene apagada y se explica en el README.
2. **Nada privado en el repo ni en los mensajes de error.** Ni transcripciones, ni audio, ni nombres de personas en pruebas o documentos. Para probar se usan voces sintéticas.
3. **Sin caídas a media reunión.** Un error se maneja o se muestra; no se usa `unwrap`, `expect` ni `panic` fuera de las pruebas.
4. **`unsafe` solo en `src/windows.rs`.** Es el código donde Rust no puede protegernos. Cada uso explica por qué es correcto.
5. **Las excepciones se justifican.** Primero se reescribe el código. Si no hay de otra, se silencia solo ese aviso, en ese lugar y con la razón escrita.
6. **Pocas librerías.** Cada una nueva es código ajeno que hay que cuidar: se agrega solo si hace falta, si tiene mantenimiento y después de revisar su versión y su licencia en la fuente oficial. Lo mismo aplica a los modelos.
7. **Cada arreglo trae su prueba.**
8. **Subir un límite es una decisión aparte**, no parte del cambio que no lo cumple.

## Cómo se trabaja

- Una rama por tarea, con nombre `tipo/descripcion-corta`. Nunca directo en `main`.
- Los commits son locales. No se hace `push`, ni se abre un PR, ni se borra nada sin que el responsable lo pida.
- Si un cambio modifica cómo se usa Donna, el README se actualiza en el mismo cambio, en español y en inglés, junto con la fecha de su última línea.
- Al terminar se reporta qué se hizo, qué se probó, qué reglas no se cumplieron y qué falta.

## Publicar una versión

1. En una rama, cambia `version` en `Cargo.toml` y escribe `notas/versiones/<versión>.md`, que será el texto de la versión.
2. Abre el PR. GitHub lo revisa, arma el `.zip` y lo prueba en un Windows limpio.
3. **Al hacer merge a `main`, GitHub publica esa versión sola.** Si la versión no cambió, o algo falla, no publica nada.

**Cambiar solo documentos no compila ni publica nada.** Cuentan como documentos los README, este archivo, `AGENTS.md`, `CLAUDE.md`, `notas/plan.md` y los textos de `notas/versiones/`. En esos PR, GitHub solo revisa los commits y los secretos, y no se sube la versión.

Sí compila lo que parece documento pero llega a quien usa Donna: `src/guia.md`, `notas/LEEME.txt`, `LICENSE`, `NOTICE` y `licencias/`. La lista está en `solo-documentos.sh`; lo que no esté ahí, compila.

En GitHub no hay voces en español, así que ahí no corren las pruebas que transcriben ni la cobertura. Por eso `./revisar.sh` se corre completo, en Windows con WSL, antes de publicar.

## Commits

`tipo(alcance): descripción`

- **Tipo:** `feat` (algo nuevo), `fix` (corrección), `docs`, `style` (formato), `refactor`, `perf` (rendimiento), `test`, `chore` (mantenimiento), `revert`, `build` (compilación) o `ci`.
- **Alcance:** opcional, en minúsculas y sin acentos. Por ejemplo `audio`, `idioma`, `barrita`.
- **Descripción:** de 10 a 100 caracteres, en español, en presente y sin punto final. Dice qué cambia; no vale `cambios` ni `arreglo`.

Por ejemplo: `fix(audio): evita cortes de silencio a media palabra`

Los commits anteriores a estas reglas se quedan como están.
