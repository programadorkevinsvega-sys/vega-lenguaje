# Suite obligatoria de seguridad de Vega

Esta suite se ejecuta en CI y está diseñada para crecer junto con el lenguaje.
Una prueba que falla bloquea el job de CI.

## Cobertura activa

- **Rust:** \`cargo test --all-targets\`, \`cargo check\` y Clippy con warnings como errores.
- **Frontend/ownership:** los casos de \`negativos/\` deben ser rechazados por el compilador.
- **Ejemplos Vega:** cada \`ejemplos/*.lang\` debe compilar; los programas finitos se ejecutan.
- **Código C generado:** los ejemplos finitos se vuelven a emitir como C y se compilan con AddressSanitizer y UndefinedBehaviorSanitizer.
- **Runtime C:** \`runtime.c\` comprueba operaciones de cadenas, copia, propiedad, liberación y aritmética protegida bajo ASan/UBSan.

## Contrato de cada fixture

- Un archivo en \`positivos/\` debe compilar y ejecutarse con éxito.
- Un archivo en \`negativos/\` debe ser rechazado por Vega (código de salida distinto de cero).
- No se permite convertir una prueba negativa en positiva ni excluir una prueba para silenciar una regresión sin revisar la regla del lenguaje y documentar el cambio.

## Garantías aún no implementadas o no demostrables

La suite no debe fingir que verifica garantías que el lenguaje todavía no ofrece:

- **Referencias colgantes / préstamos:** la gramática inicial documenta reglas de vistas y ownership, pero se deben añadir fixtures positivos y negativos específicos a medida que el checker las implemente por completo.
- **Accesos fuera de límites:** deben probarse para cada colección/indexación cuando exista una API de acceso definida; ASan no detecta todos los errores lógicos de límites.
- **Concurrencia / data races:** el runtime actual es monohilo y no existe una API de hilos Vega. TSan se incorporará en el mismo CI cuando exista concurrencia; antes de eso no hay un programa Vega concurrente válido que pueda probarse.
- **Option / Result:** añadir casos de ausencia/presencia, propagación y destrucción al completar las operaciones del lenguaje.
- **Genéricos y colecciones:** los ejemplos actuales se compilan y ejecutan bajo ASan/UBSan; hacen falta casos de estrés y de límites para cada operación pública.

ASan, UBSan y TSan son detectores dinámicos, no una prueba formal de ausencia de errores. No sustituyen al análisis estático de ownership ni a las reglas del lenguaje. La seguridad también depende de que el compilador nunca emita C que viole esas reglas y de que el runtime mantenga invariantes de propiedad y límites.

## Política de integración

El workflow \`.github/workflows/ci.yml\` ejecuta esta suite en cada push a \`main\` y en cada pull request dirigido a \`main\`. Para impedir realmente la integración de PRs sin CI verde, el administrador del repositorio debe configurar el job **\`quality\`** como verificación requerida en las reglas de protección de \`main\` y desactivar el bypass de esa regla.
