# Gramática inicial del lenguaje (v0)
Borrador histórico del subconjunto gramatical inicial para empezar el lexer y el parser en Rust. Las palabras `NEWLINE`, `INDENT` y `DEDENT` las genera el lexer. Para la norma vigente prevalecen [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md) y [contratos_tipos.md](contratos_tipos.md); este borrador no sustituye la gramática/parser actual ni determina por sí solo qué está implementado.
## Decisiones de diseño ya tomadas
- Un dueño por valor, con movimiento. Los tipos pequeños (`Int`, `Float`, `Bool`) se copian.
- Parámetros en modo lectura por defecto; `mut` y `own` explícitos.
- Las vistas (`str`, `Slice[T]`) son de segunda clase: se usan como variables locales, no se guardan en structs ni se devuelven, salvo con `from`.
- Compartir con `Shared[T]` (conteo de referencias) y `Weak[T]`; los hilos solo reciben valores `own` `Send` o `Shared` inmutables.
- Traits sencillos, generics con límites, monomorfización.
- Errores con `Result[T, E]` explícito, `?` con conversión `From`.
- Variables locales inmutables por defecto; se declaran mutables con `var`.

Estas líneas fijan decisiones de diseño, no certifican su implementación. En particular, `Shared[T]`, `Weak[T]`, `Send` y la transferencia segura entre hilos no están habilitados end-to-end; véase [concurrencia](../tests/seguridad/concurrencia/README.md). La presencia de un nombre en esta lista no equivale a soporte de frontend, runtime o backend.

## Gramática (EBNF)
```
programa   = { item } ;
item       = import | fn | struct | enum | trait | impl ;

import     = "import" ruta NEWLINE ;
ruta       = IDENT { "." IDENT } ;

# Declaraciones
fn         = { attr } [ "async" ] "fn" IDENT [ generics ]
             "(" [ params ] ")" [ "->" tipo [ "from" IDENT ] ]
             ":" bloque ;
params     = param { "," param } ;
param      = ( [ "mut" | "own" ] "self" )
           | ( IDENT ":" [ "mut" | "own" ] tipo ) ;

struct     = { attr } "struct" IDENT [ generics ] ":"
             NEWLINE INDENT { campo } DEDENT ;
campo      = IDENT ":" tipo NEWLINE ;

enum       = { attr } "enum" IDENT [ generics ] ":"
             NEWLINE INDENT { variante } DEDENT ;
variante   = { attr } IDENT [ "(" vcampo { "," vcampo } ")" ] NEWLINE ;
vcampo     = [ IDENT ":" ] tipo ;

trait      = "trait" IDENT [ generics ] ":"
             NEWLINE INDENT { fn | firma } DEDENT ;
firma      = "fn" IDENT "(" [ params ] ")" [ "->" tipo ] NEWLINE ;

impl       = "impl" tipo [ "for" tipo ] ":"
             NEWLINE INDENT { fn } DEDENT ;

attr       = "@" IDENT [ "(" IDENT { "," IDENT } ")" ] NEWLINE ;
generics   = "[" gparam { "," gparam } "]" ;
gparam     = IDENT [ ":" tipo { "+" tipo } ] ;

# Tipos
tipo       = IDENT [ "[" tipo { "," tipo } "]" ] ;

# Sentencias
bloque     = NEWLINE INDENT { sentencia } DEDENT ;
sentencia  = declaracion | reasignacion | retorno | si | mientras
           | para | match | "break" NEWLINE | "continue" NEWLINE
           | expr NEWLINE ;

declaracion  = [ "var" ] IDENT [ ":" tipo ] "=" expr NEWLINE ;
reasignacion = lugar "=" expr NEWLINE ;
lugar        = IDENT { "." IDENT | "[" expr "]" } ;
retorno      = "return" [ expr ] NEWLINE ;

si         = "if" expr ":" bloque
             { "elif" expr ":" bloque }
             [ "else" ":" bloque ] ;
mientras   = "while" expr ":" bloque ;
para       = "for" patron "in" [ "mut" ] expr ":" bloque ;

match      = "match" expr ":" NEWLINE INDENT { brazo } DEDENT ;
brazo      = patron "->" ( expr NEWLINE | bloque ) ;

patron     = "_" | LITERAL | IDENT
           | IDENT "(" patron { "," patron } ")" ;

# Expresiones (de menor a mayor precedencia)
expr       = lambda | or ;
lambda     = "|" [ IDENT { "," IDENT } ] "|" expr ;
or         = and { "or" and } ;
and        = no { "and" no } ;
no         = [ "not" ] comparacion ;
comparacion= suma [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) suma ] ;
suma       = mult { ( "+" | "-" ) mult } ;
mult       = unario { ( "*" | "/" | "%" ) unario } ;
unario     = [ "-" ] postfijo ;
postfijo   = primario { "." IDENT | "[" expr "]"
                      | "(" [ args ] ")" | "?" } ;
args       = arg { "," arg } ;
arg        = [ "mut" ] expr ;
primario   = LITERAL | IDENT | "(" expr ")"
           | "await" postfijo
           | "[" [ expr { "," expr } ] "]"
           | "{" [ expr ":" expr { "," expr ":" expr } ] "}" ;
```
## Reglas de mutabilidad (verificador, no parser)
- `x = 5` declara una variable **inmutable**; `var x = 5` la declara **mutable**.
- Una `reasignacion` o una llamada con `mut x` solo es válida si `x` fue declarada con `var`, o si es un parámetro `mut` o `own`.
- Modificar un campo (`u.nombre = ...`) exige que la raíz (`u`) sea mutable.
- Una variable inmutable puede moverse (`own`) o prestarse en lectura, pero no prestarse como `mut`.

## Notas para el lexer
- `INDENT`/`DEDENT` con una pila de niveles (4 espacios; rechazar tabs mezclados).
- Dentro de `()`, `[]` y `{}` los saltos de línea se ignoran.
- Comentarios con `#`.
- Literales: enteros (`1_000`), flotantes, strings con `"..."`, `true` y `false`.
- Palabras reservadas: `fn struct enum trait impl import if elif else while for in match return break continue async await var mut own self from and or not true false`.

## Fuera de este borrador gramatical inicial
Closures con bloques, `unsafe`, módulos anidados y visibilidad (`pub`). Las declaraciones `extern`/FFI se especifican por separado en [FFI_ABI.md](FFI_ABI.md); el ABI C v2 y un subconjunto inicial de ABI Rust nativo tienen implementación propia. Por tanto, su ausencia en esta EBNF histórica no significa que FFI esté excluido de Vega v0.
## Casos de prueba del verificador de ownership
```
a = Buffer(8); b = a; print(a)        # uso tras mover
f(mut x, x)                           # mut + lectura a la vez
fn g(b: Buffer) -> Buffer: return b   # no se puede devolver un préstamo
if c: consumir(x)
print(x)                              # TalVezMovido
for i in 0..3: consumir(x)            # mover dentro de bucle
p = texto.slice(0, 4)
texto.clear()
print(p)                              # texto prestado por p
x = 1
x = 2                                 # error: x no es var
```
