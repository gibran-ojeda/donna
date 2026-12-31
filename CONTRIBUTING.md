# Reglas de desarrollo

Antes de cada commit, desde WSL:

```sh
./revisar.sh
```

Si algo falla, se corrige; no se integra "para después". No hace falta saber Rust para usarlo: dice qué archivo y qué línea arreglar.

## Qué revisa

| Paso | En simple | Herramienta |
| --- | --- | --- |
| Formato | Todo el código se ve igual, sin discutir estilos. | `rustfmt` |
| Calidad | Busca errores probables, código confuso, repetido o sin usar. Va en modo estricto, y cualquier aviso cuenta como error. | `clippy` |
| Librerías | Que lo de terceros no tenga fallas de seguridad conocidas, venga de la fuente oficial y tenga una licencia compatible. | `cargo-deny` |
| Pruebas | Que lo que ya funcionaba siga funcionando. | `cargo test` |

## Reglas

1. **Nada sale de la compu.** Emily no abre conexiones; `deny.toml` bloquea las librerías de red más comunes. Cualquier excepción se decide antes de programarla, viene apagada y se explica en el README.
2. **Nada privado en el repo.** Ni transcripciones, ni audio, ni nombres reales en pruebas. Para probar se usan voces sintéticas.
3. **Sin caídas a media reunión.** Un error se maneja o se muestra; no se usa `unwrap`, `expect` ni `panic` fuera de las pruebas.
4. **`unsafe` solo en `src/windows.rs`.** Es el código donde Rust no puede protegernos. Cada uso explica por qué es correcto.
5. **Las excepciones se justifican.** Silenciar un aviso exige escribir la razón ahí mismo.
6. **Pocas librerías.** Cada una nueva es código ajeno que hay que cuidar: se agrega solo si ahorra trabajo de verdad.
7. **Cada arreglo trae su prueba**, cuando se puede probar sin micrófono ni bocinas. Lo que toca audio real se prueba a mano y se anota qué se probó.
8. **Commits pequeños**, en español, que digan qué cambia.
