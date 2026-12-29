# Política de implementación y migración Rust → Vega

> **Decisión arquitectónica aprobada.** Rust es la plataforma de implementación inicial del compilador y de las herramientas del ecosistema cuando resulte apropiado. Self-hosting significa que Vega puede compilar su propio compilador; no obliga a reescribir todo el ecosistema en Vega.

## Principios

1. La implementación inicial prioriza estabilidad, herramientas maduras, integración con el sistema operativo y capacidad de probar cada subsistema sin bloquear el cierre de P0.
2. Rust es una elección de implementación, no una parte de la semántica de Vega ni una dependencia que deba exponerse al usuario.
3. Lean 4 es el kernel inicial seleccionado para comprobar certificados VFV. Su uso no demuestra por sí mismo que el kernel, su binario, toolchain o plataforma estén formalmente verificados; permanecen en la base de confianza definida en [VEGA_TRUST_CHAIN.md](VEGA_TRUST_CHAIN.md).
4. No se migra un componente a Vega por uniformidad estética. La migración se justifica por control del lenguaje, integración semántica, mantenibilidad o reducción demostrable de la base de confianza.
5. Una migración no puede reducir garantías, cobertura, reproducibilidad ni compatibilidad. Antes de reemplazar una implementación se exigen equivalencia de comportamiento, pruebas y, cuando corresponda, certificados formales.
6. Los componentes pueden permanecer escritos en Rust, Lean, C, ASM u otro lenguaje de implementación cuando exista una razón técnica documentada. La semántica de los programas Vega sigue siendo única.
7. Los protocolos LSP y MCP son adaptadores externos; su implementación en Rust no los hace parte del lenguaje ni obliga a que los consumidores usen Rust.

## Asignación inicial y evolución

| Componente | Implementación inicial prevista | Evolución después de self-hosting |
|---|---|---|
| Compilador/frontend/typeck/ownership/IR | Rust, como en la implementación actual | Migración incremental de componentes seleccionados a Vega tras equivalencia y gates |
| Generadores C/ASM y backend nativo futuro | Rust inicialmente; salida específica por backend/target | Pueden permanecer en Rust o migrar por módulos con contratos equivalentes |
| Servicios canónicos DX/AX y registro de capacidades | Rust, integrados con metadata real del compilador | Migración selectiva; pueden seguir como herramientas host |
| LSP | Rust como servidor host inicial | Puede permanecer en Rust; no hay requisito de self-hosting |
| Servidor MCP | Rust como adaptador host inicial | Puede permanecer en Rust; debe seguir opcional y neutral al proveedor |
| Generador de obligaciones y tooling de pruebas | Rust inicialmente para orquestación y conexión con el compilador | Migración selectiva si VFV puede preservar/verificar sus contratos |
| Kernel formal inicial | Lean 4 fijado por versión, imports y política de axiomas | Se mantiene como raíz de confianza salvo que se diseñe y demuestre una sustitución independiente |
| Optimizador y planificación de paralelismo | Rust inicialmente, conectado a Verified IR/Resource SSA | Migración por componentes solo después de demostrar preservación |
| Integración de toolchains SIMD/GPU | Rust inicialmente para descubrimiento de target, invocación y control | Puede permanecer como host tooling; kernels/device code usan el backend y toolchain seleccionados |
| Runtime y bibliotecas | Según ABI, target y perfil; Rust/C/ASM cuando se justifique | Migración selectiva con ABI estable y contratos verificados |

Esta tabla es la política de implementación prevista, no afirma que esos componentes futuros ya existan.

## Gate de migración a Vega

Un componente solo puede migrarse cuando:

- La versión actual tiene pruebas reproducibles y su alcance está identificado.
- La implementación Vega cubre el mismo contrato y el mismo dominio.
- La equivalencia está comprobada con pruebas diferenciales y, si la garantía lo reclama, con una demostración VFV.
- El proceso de bootstrap puede reconstruir ambas versiones y registrar procedencia.
- No se elimina la implementación anterior hasta que la nueva supere todos los gates.
- La migración queda documentada con componentes que permanecen fuera de Vega y por qué.

## Lo que self-hosting no significa

Self-hosting no significa:

- Reescribir automáticamente LSP, MCP, Lean, ensambladores, linkers, drivers o toolchains.
- Eliminar Rust como lenguaje de implementación del ecosistema.
- Reemplazar el kernel formal por código Vega sin una ruta de confianza independiente.
- Afirmar que un binario bootstrap es correcto solo porque se recompila a sí mismo.

## Secuencia

Durante P0 se conserva la implementación Rust actual. Una vez cerrado P0 se siguen los roadmaps VFV y DX/AX. La primera versión self-hosted del compilador se desarrolla después de que la ruta actual pueda compilar y validar el subconjunto necesario. La migración de tooling es posterior, selectiva y subordinada a Verified Bootstrap.

Fuentes relacionadas: [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md), [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md), [ROADMAP_DX_AX.md](ROADMAP_DX_AX.md), [VEGA_AI_INTEGRATION.md](VEGA_AI_INTEGRATION.md) y [VEGA_VERIFIED_BOOTSTRAP.md](VEGA_VERIFIED_BOOTSTRAP.md).
