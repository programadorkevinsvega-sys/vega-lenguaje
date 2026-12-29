# Modelo de propietarios de Resource SSA

La futura demostración matemática del modelo y sus transformaciones se rige por [VERIFICACION_FORMAL.md](VERIFICACION_FORMAL.md), [SEMANTICA_FORMAL_VEGA.md](SEMANTICA_FORMAL_VEGA.md) y [ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md). Ese trabajo formalizará este contrato canónico; no añade un segundo modelo de identidades.

## Alcance

Este documento define el contrato de la Fase 1.1. El modelo de propietarios es parte de Resource SSA y se construye desde el CFG de ownership del frontend. No sustituye al verificador semántico del frontend: añade identidades explícitas para poder seguir cada propietario a través de asignaciones, llamadas, retornos, campos y variantes.

Una operación que no pueda asociarse a una identidad y a una transición válida se rechaza. No se infiere una transferencia desde el backend C o ASM.

## Identidad de propietario

`OwnerId` es una identidad lógica distinta de `LocalId` y `ValueId`. Incluye:

- índice de función;
- índice de identidad;
- clase de identidad.

Clases admitidas:

- `Parameter`: índice ordinal del parámetro `own`; no deriva del índice del local.
- `SsaValue`: identidad de un valor SSA propietario.
- `Projection`: identidad derivada de un propietario para un payload o proyección.
- `Phi`: identidad estable creada al unir propietarios alternativos de ramas.

Una reasignación cambia la ubicación, no la identidad. Un `OwnerId` no se reutiliza para representar otro valor SSA.

## Ubicaciones

`OwnerLocation` separa la identidad de su ubicación actual:

- `Temporary(ValueId)`: temporal SSA sin slot local.
- `Local(LocalId)`: valor almacenado en un local.
- `Field { base, name }`: campo de una estructura.
- `VariantField { base, variant, index }`: payload de una variante activa.
- `GenericPayload { base, index }`: payload de un tipo genérico o contenedor.

Los movimientos entre ubicaciones conservan el `OwnerId`. Al transferir un agregado, las ubicaciones descendientes se rebasan junto con el propietario principal.

## Estados

El flujo mantiene estados explícitos:

- `Uninitialized`: todavía no se adquirió un propietario.
- `Valid`: existe un propietario utilizable.
- `InTransit`: se retiró de su ubicación de origen y espera el destino de la transferencia.
- `BorrowedShared` / `BorrowedMutable`: está sujeto a un préstamo.
- `PartiallyMoved`: uno o más campos ya fueron transferidos.
- `Moved`: identidad anterior reemplazada por una identidad de unión o transferida.
- `Transferred`: entregado a otra función o a un contenedor.
- `Returned`: entregado al llamador.
- `Destroyed`: destruido.
- `MaybeValid`: solo está disponible en algunos caminos; no se puede leer ni mover como si estuviera definitivamente inicializado.

Los estados incompatibles no se convierten silenciosamente en `Valid`.

## Transiciones representadas

| Acción | Contrato |
|---|---|
| `AcquireParameter` | Adquiere una identidad independiente para cada parámetro `own`. |
| `Materialize` | Introduce un valor SSA propietario en su ubicación temporal o local. |
| `Bind` | Transfiere la identidad a otro local inicialmente vacío. |
| `Replace` | Reemplaza un valor solo después de retirar/destruir el propietario anterior. |
| `Move` | Retira el propietario de la ubicación de origen y lo deja en tránsito. |
| `TransferCall` | Transfiere el argumento al parámetro `own` comprobado de la función destino. |
| `Return` | Transfiere el propietario al llamador. |
| `Propagate` | Transfiere el resultado de error en la ruta de propagación. |
| `UnwrapTry` | En la ruta exitosa de `Result`, consume el wrapper y transfiere el payload `Ok`. |
| `StoreField` | Transfiere el propietario a un campo, payload de variante o payload genérico. |
| `AssumeVariant` | Materializa identidades de payload solo para la variante demostrada por el CFG. |
| `Borrow` / `EndBorrow` | Vincula y finaliza préstamos asociados a una identidad. |
| `Drop` | Destruye el propietario y sus propietarios descendientes exactamente una vez en el modelo. |

Las llamadas directas se cotejan con la firma del destino. Una transferencia a una función desconocida o sin contrato verificable no se acepta como transferencia `own`.

## Estructuras, enums y genéricos

- Los constructores de estructuras usan los nombres de campo del layout verificado.
- Los movimientos y reemplazos de campos mantienen una ubicación proyectada.
- Los constructores de enums almacenan los argumentos propietarios en el payload de la variante.
- `AssumeVariant` crea el payload propietario únicamente cuando el CFG demuestra la variante activa.
- `Option[T]` y `Result[T,E]` usan sus argumentos concretos para determinar si el payload posee un recurso.
- Los enums definidos por el usuario obtienen los tipos de payload desde `FrontendTypeLayout`, incluidos sus parámetros genéricos.
- `List[T]` y `Map[K,V]` usan ubicaciones `GenericPayload` para representar transferencias de valores propietarios. La identidad física de cada elemento y su correspondencia con IDs dinámicos se completa en la Fase 1.6.

## Uniones de control de flujo

Cuando dos caminos llegan a una misma ubicación con identidades diferentes, se crea una identidad `Phi` determinista para esa ubicación y bloque. Si un propietario solo existe en algunos caminos, la unión queda `MaybeValid`. Las lecturas y movimientos de un propietario `MaybeValid` no se aceptan como si fuera válido en todos los caminos.

Los préstamos se unen conservando sus identidades; un `EndBorrow` no condicional que no pueda demostrarse en todos los caminos se rechaza.

Al reutilizar un slot temporal, el evento `Init` solo puede llegar desde un CFG ya verificado: retira la identidad `Phi` de la generación anterior antes de materializar el nuevo valor. `Materialize` nunca sustituye una identidad `Phi` que ya ocupa el slot; la identidad dinámica de la unión se conserva hasta que una transición verificada la mueva o destruya.

Para `Result?`, `UnwrapTry` se ejecuta después de los `EndBorrow` necesarios y antes del primer `Drop` del operando o de cualquiera de sus ancestros. Así el wrapper no se destruye antes de extraer el payload `Ok`; la ruta de error lo consume mediante `Propagate`.

## Limpieza terminal de temporales

Los temporales propietarios SSA no siempre pertenecen a un scope léxico. Por eso cada bloque terminal (`Return`, `Propagate` o `Unreachable`) recibe `DropLocation` condicionales para los slots temporales rastreados. Estas acciones se ejecutan después de las transferencias de retorno/propagación: si un temporal ya fue movido a un campo, payload genérico, contenedor o llamador, su slot está vacío y el Drop es un no-op. Si todavía conserva un propietario, se destruye en esa salida. Los Drops explícitos del CFG no se duplican.

## Pruebas de la fase

Las pruebas unitarias de `owner_model` cubren:

- conservación de identidad al cambiar de local;
- creación estable de identidad `Phi`;
- reubicación de campos descendientes;
- selección de una identidad SSA nueva cuando se reutiliza un slot temporal;
- destrucción recursiva de propietarios descendientes sin repetir la retirada.

Las pruebas de integración de Resource SSA ejercitan parámetros `own`, transferencias entre funciones, constructores, asignaciones indexadas, `Option`/`Result`, propagación `?`, y los ejemplos Vega existentes.

## Límites explícitos

La Fase 1.1 no declara terminados los IDs dinámicos de elementos, la semántica completa de todas las mutaciones de List/Map, el allocator físico, Drop glue de runtime ni los backends. Esos contratos pertenecen a las fases posteriores del roadmap y no deben simularse aquí. Este modelo proporciona las identidades y transferencias que esas fases deben consumir; no sustituye sus verificaciones.
