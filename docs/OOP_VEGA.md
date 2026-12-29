# Optional Object-Oriented Programming in Vega

> **Status: design proposal only.** This document records a proposed future
> extension. It is not part of normative Vega v0, does not approve syntax, and
> does not claim that classes, inheritance, virtual dispatch, or runtime type
> information are implemented. The examples below are illustrative and must
> not be treated as valid v0 programs.
>
> No OOP implementation may begin during the current architecture/P0 work.
> Entry conditions and milestones are in [ROADMAP_OOP.md](ROADMAP_OOP.md).

This proposal is subordinate to [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md),
[ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md),
[IR_VEGA_V0.md](IR_VEGA_V0.md), and
[RESOURCE_SSA_OWNER_MODEL.md](RESOURCE_SSA_OWNER_MODEL.md). It does not silently
change any of those contracts.

## 1. Purpose and non-negotiable goals

Vega may become a multiparadigm systems language with comprehensive OOP
capabilities. OOP must remain **optional**:

- Procedural programs may use free functions and modules without declaring a
  class or object.
- Existing structs, enums, traits, generics, functions, and ownership rules
  remain usable without OOP.
- There is no mandatory root class, application object, class wrapper, or
  inheritance hierarchy.
- Adding OOP must not create another frontend, type system, ownership checker,
  or backend-specific language.
- Classes must not require garbage collection, implicit shared ownership,
  unrestricted null references, or unsafe operations.
- Every implemented feature must pass the common semantic and verified-IR
  pipeline before C, ASM, or a future native backend can emit it.

The target is conceptual breadth comparable to the OOP facilities commonly
associated with Java, not a byte-for-byte reproduction of Java syntax, object
layout, class initialization, or garbage-collected runtime behavior.

## 2. Status vocabulary and repository baseline

Use these labels consistently:

- **CURRENTLY IMPLEMENTED** — observed in the code and tests on the inspected
  commit, with the exact layer and supported subset stated.
- **SPECIFIED** — part of the current Vega v0 design, whether or not every
  backend implements it.
- **PROPOSED** — a candidate OOP design in this document; not approved as v0
  syntax or semantics.
- **PLANNED** — work assigned to the OOP roadmap, blocked by its entry gates.
- **NOT SUPPORTED** — not available as a Vega v0 capability; a planned proposal
  does not change this status.

### 2.1 CURRENTLY IMPLEMENTED

The inspected frontend represents and parses `struct`, `enum`, `trait`,
`impl`, generic parameters, methods, and `self` parameter modes. The type
checker checks selected trait implementation requirements, trait bounds, and
method signatures in its implemented scope. This is **frontend capability**,
not evidence that arbitrary nominal types or methods can be emitted by every
backend.

Some structs, enums, and resource types have code generation, layouts, and
Drop support in specific C/ASM subsets. Their actual combinations are governed
by [BACKENDS_C_ASM.md](BACKENDS_C_ASM.md) and its executed fixtures. Do not
generalize those subsets to universal struct/enum support.

The repository does not currently have a Java-like class declaration,
inheritance hierarchy, virtual method table contract, object-safe interface
reference, abstract class, class visibility system, or runtime downcast model.
Parser recognition of a construct, a type checker entry, or a C representation
alone would not constitute complete OOP support.

### 2.2 SPECIFIED in current v0

The current language design specifies structs and enums, `impl` methods,
simple traits with required methods and possible default bodies, generic trait
bounds, monomorphization, and receiver modes `self`, `mut self`, and `own
self`. These are Vega's existing constructs, not aliases for Java classes or
interfaces. The v0 specification also rules out `null` in favor of
`Option[T]`, requires deterministic destruction, and does not include
runtime reflection.

### 2.3 PROPOSED, PLANNED, and NOT SUPPORTED

Classes, inheritance, abstract classes, dynamic interface dispatch, class
visibility, constructor overloading, class statics, nested/local/anonymous
classes, runtime type tests and checked downcasting, annotation/metadata
systems, Java-like `throw`/`catch`/`finally`, and a universal set of object
methods are **PROPOSED** here and **PLANNED** only after approval and the OOP
roadmap gates. They are **NOT SUPPORTED** in v0. Existing `Result`/`?`
semantics are distinct from a proposed exception model. Until approval, this
document is a design input and cannot be used to claim that programs compile.

### 2.4 Mission-scope commitment

The OOP mission commits to delivering the capability families catalogued in
this proposal and its decision register, including error handling/recovery and
local or anonymous type behavior. "Comparable to Java" describes breadth of
developer capability, not a requirement to copy Java syntax, ABI, runtime, or
semantics. A Vega-native construct or composition of constructs is acceptable
only when OOP-0 documents how it satisfies the relevant use cases and safety
contracts.

The minimum scope inventory includes nominal classes and instances;
encapsulation and constructors; inheritance and abstraction; interfaces,
polymorphism and dispatch; overloads and static/final/sealed members; nested,
local and anonymous types; checked runtime type identification; attributes and
metadata; common equality/identity/hash/format/clone operations; generics; and
recoverable error propagation, handling and cleanup. OOP-0 must review this
inventory for omissions against the mission request; this list is a floor,
not permission to exclude a requested capability family.

An item may be deferred to a later OOP milestone, but it does not thereby
leave mission scope. It cannot be marked "out of scope", omitted from OOP-5,
or treated as covered by an analogy without an explicit user-approved scope
change recorded in this document and the roadmap. OOP-0 must inventory each
capability family, choose its Vega design or equivalent, define rejection and
compatibility behavior, assign an implementation milestone, and add positive
and negative acceptance cases. A proposal is not evidence that the capability
is implemented; OOP-5 cannot close while an in-scope family remains only
documented or frontend-recognized.

Implementation mechanisms such as garbage collection, implicit sharing,
nullable references, a universal root class, Java's ABI, or Java syntax are
not themselves required. Their absence is not an excuse to omit the user-facing
capability: OOP-0 must specify a Vega-native alternative where the mechanism
is intentionally different.

## 3. Paradigm-neutral model

The preferred proposal distinguishes:

| Concept | Proposed role |
|---|---|
| `struct` | Value-oriented aggregate with fields; no implicit class inheritance or virtual dispatch. Existing v0 semantics remain unchanged. |
| `class` | Nominal type that may provide encapsulation, constructors, inheritance, and dynamic methods. It is still owned and destroyed according to Vega rules. |
| object / instance | A fully initialized value of a class type. An object is not automatically a garbage-collected reference. |
| `trait` | Existing compile-time behavioral contract and generic-bound mechanism. Preserve its static-dispatch use. |
| interface view | Proposed object-safe dynamic view over an implementation of a trait-like contract; preferably reuse traits rather than create a competing contract system. |
| abstract class | Proposed non-instantiable class that can hold state and implemented methods while requiring concrete descendants to complete abstract methods. |

Free functions stay first-class. A free function may construct, accept,
return, or operate on a class instance. A class method may call generic
functions or implement existing traits. Procedural, functional, generic, and
systems code must not need OOP wrappers.

## 4. Illustrative syntax proposals

All snippets in this section are syntax proposals only. They are not verified
against the current lexer or parser.

### 4.1 Class, encapsulation, constructor, and method

```vega
class Rectangle:
    private width: Float
    private height: Float

    constructor(width: Float, height: Float) -> Result[Rectangle, InitError]:
        self.width = width
        self.height = height
        return Ok(self)

    fn area(self) -> Float:
        return self.width * self.height

fn rectangle_area(width: Float, height: Float) -> Float:
    return width * height
```

The constructor syntax and whether it returns `Self`, `Result[Self, E]`, or is
an associated factory remain design decisions. The free function is
intentional: OOP must not displace procedural style.

### 4.2 Single inheritance, overriding, abstract classes, and `super`

```vega
abstract class Shape:
    abstract fn area(self) -> Float

    fn describe(self) -> String:
        return "shape"

class Rectangle extends Shape:
    private width: Float
    private height: Float

    constructor(width: Float, height: Float):
        super()
        self.width = width
        self.height = height

    override fn area(self) -> Float:
        return self.width * self.height
```

`extends`, `abstract`, `override`, and `super` are not v0 tokens. The syntax
does not settle constructor order, object layout, or override compatibility.

### 4.3 Traits and proposed dynamic interfaces

```vega
trait Drawable:
    fn draw(self)

impl Drawable for Circle:
    fn draw(self):
        render_circle(self.radius)

fn render(read shape: dyn Drawable):
    shape.draw()
```

The design preference is static trait bounds for compile-time polymorphism and
an object-safe trait view for dynamic dispatch. Whether this should use `dyn
Trait`, a distinct `interface` declaration, or another spelling requires
approval. Generic methods and associated types may make a trait ineligible for
an object-safe view.

### 4.4 Overloading, static members, and restrictions

```vega
class Vector:
    static fn zero() -> Vector:
        return Vector(0.0, 0.0)

    fn scale(self, factor: Float) -> Vector:
        ...

    fn scale(self, factor: Int) -> Vector:
        ...

final class UnitVector:
    ...

sealed class Message:
    ...
```

The ellipses stand for omitted illustrative bodies, not accepted Vega syntax.
Overload resolution, `static`, `final`, and `sealed` require explicit
semantics; the code block does not approve them.

### 4.5 Nested classes, composition, and checked downcasts

```vega
class Window:
    nested class State:
        ...

class Engine:
    private config: Config

fn try_circle(read shape: dyn Shape) -> Option[Circle]:
    return shape.downcast[Circle]()
```

An ordinary nested type should not capture an enclosing instance. An inner
type that captures an outer object would need an explicit ownership or borrow
relationship. The downcast must be checked and preserve the source borrow;
this spelling is illustrative only.

## 5. Proposed semantic contracts

### 5.1 Class and object representation

The candidate model treats classes as nominal types with fields and methods.
Unlike a struct, a class may participate in a single inheritance chain and
expose virtual methods. Class construction yields one owned instance unless
the program explicitly requests a shared handle. Moving an instance transfers
its one owner; it must not create an alias or duplicate identity.

Object identity is not yet resolved. A candidate is a logical identity
preserved through moves and represented independently of a raw address. The
language must not promise address stability unless storage is explicitly
stable. Equality remains separate: `==` should continue to mean the type's
defined value equality, while any identity comparison must be explicit and
well-defined.

Classes must not force heap allocation. A concrete instance may use inline or
explicit indirect storage when the compiler can prove the representation
preserves identity and borrowing. A dynamic/unsized object may require an
explicit owning handle such as a future `Box[dyn Trait]`; no implicit boxing
is permitted.

### 5.2 Encapsulation and visibility

The proposal evaluates `public`, `private`, `protected`, and module-level
visibility for classes, nested types, fields, methods, and constructors.
Access checks belong in name resolution/type checking and must remain valid
across separate modules and separately compiled artifacts if Vega adds those
capabilities.

Names, underscore prefixes, generated C visibility, or vtable layout are not
substitutes for compile-time access control. `protected` must have a precise
rule for derived classes and must not accidentally expose a member to
unrelated modules. The exact default visibility is an open decision; do not
silently assume Java's package rules or Rust's visibility rules.

### 5.3 Construction and initialization

Every successful construction must establish all class invariants before the
instance can escape or be dynamically dispatched. The design must specify:

1. Base subobject initialization before derived fields.
2. Field initialization order and the point at which `self` may be borrowed.
3. Delegating and overloaded constructor resolution.
4. How fallible construction reports errors (prefer explicit `Result`).
5. Cleanup of each fully initialized field/base subobject if a later
   initializer fails.
6. Rejection of reads, virtual calls, or escape of a partially initialized
   object.

No default zeroing or uninitialized field may become a valid object. A
constructor cannot return a partially initialized `Self`. Static
initialization must not introduce hidden order-dependent side effects.

### 5.4 Inheritance and substitutability

The initial proposal is **single class inheritance**: one optional base class,
with multiple implemented behavioral contracts. Multiple class inheritance
is not proposed for the initial design. Base/derived compatibility must be
explicit and must not be inferred from coincidentally similar fields.

The design must define inherited fields/methods, constructor chaining,
overriding, `super`, visibility, generic bases, abstract methods, and
destruction order. A derived instance may be viewed as its base only through a
verified conversion that preserves the actual object identity and the base
subobject layout. Substitutability is a type-system contract, not an
assumption made by C or ASM emitters.

### 5.5 Traits, interfaces, and abstract classes

Do not introduce two competing behavioral contract systems without a
demonstrated need. Preferred direction:

- Existing traits remain compile-time contracts for generic bounds and static
  dispatch.
- Dynamic interface views use a restricted object-safe subset of those
  contracts, with an explicit data reference and verified dispatch metadata.
- A concrete type may implement multiple such contracts.
- Superinterface/default-method conflict resolution is deterministic and
  checked before code generation.
- Abstract classes may contain state and concrete methods, but cannot be
  instantiated and cannot reach a concrete program until required abstract
  methods are implemented.

Whether to reuse `trait` plus an object-safe `dyn` view or add an `interface`
keyword remains an approval decision.

### 5.6 Static and dynamic polymorphism

Static polymorphism uses existing trait bounds, generic functions, and
monomorphization. It should not add runtime dispatch by itself.

Dynamic polymorphism uses an explicit object-safe receiver and a verified
dispatch operation. Dispatch must state whether the receiver is `read`,
`mut`, or `own`; the dynamic call cannot widen those permissions. An
interface reference is a borrowed view unless an explicit owned/shared
representation is selected.

Vtables are a candidate implementation, not a mandated physical ABI. If
chosen, their entries must be tied to a verified interface/type descriptor,
method signature, receiver mode, and target ABI. A backend must reject
unsupported dispatch rather than call through a guessed function pointer.

### 5.7 Overloading and overriding

Overloading selects among declarations with the same name but distinct
parameter signatures. The preferred first rule is deterministic resolution by
arity and exact normalized types; no implicit conversion ranking is available
in v0. Ambiguity is a compile-time error. Constructors follow the same rule.

Overriding replaces a virtual method implementation along the inheritance
chain. It requires an explicit `override` marker and a matching compatible
signature, receiver mode, generic constraints, visibility, and error/result
type. Covariant returns are undecided and require proof that they preserve
ownership, borrowing, and substitutability. Static method hiding is not
proposed initially.

### 5.8 Static members and initialization

Static methods do not receive `self`. Compile-time constants are the
preferred initial class-level data. Mutable static fields, if supported, need
explicit synchronization and initialization rules; they cannot create hidden
shared mutable access.

The design should reject initialization cycles or define them precisely.
There is no Java-style arbitrary class initializer by default. Any dynamic
one-time initialization must define failure, reentrancy, thread safety,
shutdown, and Drop behavior.

### 5.9 `self`, `super`, finality, and sealed hierarchies

`self` retains the v0 receiver modes: read, exclusive mutable borrow, or
ownership transfer. OOP must not silently change its meaning. `super` may
select a base implementation or delegate a constructor only after its lookup
and initialization rules are approved.

`final` may prohibit subclassing, overriding, or post-construction field
mutation, but these are distinct restrictions and require distinct semantics.
`sealed` requires an authoritative permitted-subclass set, a module/package
boundary rule, and a verifier that rejects unlisted descendants. These
restrictions may enable devirtualization only when the verified hierarchy is
closed.

### 5.10 Nested classes, composition, and runtime type information

Static nested classes have their own type identity and no implicit outer
reference. Inner classes may capture an outer instance only through a
declared borrow or ownership field whose lifetime is statically checked.
Captured references cannot outlive or escape the enclosing owner.

Composition owns subobjects and drops them recursively. Association and
aggregation are not ownership keywords: their actual behavior must be
expressed as `read`, `mut`, `own`, or explicit `Shared[T]` handles.
Delegation forwards only the receiver permissions and lifetime actually
granted to the delegating method.

Runtime type information, if required, is an explicit verified descriptor,
not unrestricted reflection. Base/interface casts are checked. A failed
downcast returns `Option` or another explicit result; an unchecked cast,
pointer reinterpretation, or layout guess is not permitted.

The design must also decide how a checked runtime type test interacts with
pattern matching. The preferred semantic direction is a type-test pattern
that refines the value to a verified base, interface, or concrete view only
inside the successful branch. It preserves the original borrow/ownership
mode and lifetime; it does not duplicate or consume an owner unless an
explicit move pattern says so. Whether Vega needs a standalone boolean
operator analogous to `instanceof`, or only type-aware patterns, remains open.
No spelling in examples is approved syntax.

Local classes declared inside a function/block and anonymous/ad-hoc class
implementations with no source-level type name remain in the mission scope,
though they may be scheduled after the initial class subset. OOP-0 must decide
whether Vega provides those capabilities with local nominal declarations,
anonymous implementations, or a documented composition of local types,
closures, and existing traits. That composition counts only if it supports
the required lexical visibility, type identity or equivalent dispatch,
generic environment, explicit capture, and lifetime/Drop behavior. Existing
closures/functions alone are not evidence of equivalence. No form may
silently capture an enclosing `self` or local.

### 5.11 Error propagation and exception model

The initial design candidate keeps Vega's explicit `Result[T, E]` and `?`
propagation model. This is a candidate for the mission's error-handling
capability, not a decision that it is by itself a complete replacement for
`throw`/`catch`/`finally`. OOP-0 must cover propagation, local recovery and
handler selection, composition across calls, and guaranteed cleanup. It may
choose `Result`/`?`, `match`, and verified scope cleanup as a Vega-native
equivalent only after those use cases are explicitly mapped and tested; any
gap requires a further Vega-native construct or an approved exception model.
The literal Java keywords are not mandatory if the equivalent capability is
complete. `panic`/unwind, where defined by a specific runtime, remains distinct
from recoverable typed errors and must not be relabelled as a caught exception.

With explicit `Result`, error propagation is an ordinary control-flow edge:
the verified ownership/Drop plan cleans every live value exactly once before
returning the error. Verified Drop/scope cleanup is a candidate equivalent for
guaranteed cleanup, but OOP-0 must identify any explicit cleanup use case it
does not cover. If the selected design includes handlers or exceptions, it
must specify checked versus unchecked effects, handler nesting, rethrow,
unwind boundaries, foreign exceptions/panics, destructor panics, and exact
cleanup order for every exit. No handler or cleanup construct can replace or
skip Drop, and no error path may bypass ownership verification.

### 5.12 Attributes and metadata

The initial proposal permits considering a small set of compiler-checked,
compile-time-only attributes. An `Override`-like marker must be validated
against an actual compatible virtual/interface method; a `Deprecated`-like
marker may produce a diagnostic but must not change runtime semantics.
Spellings such as `@Override` and `@Deprecated` are illustrative, not approved
syntax, and `override` in earlier examples is likewise only a proposal.

The design must distinguish declaration modifiers, compiler attributes, and
user-defined metadata. It must decide unknown-attribute handling, inheritance
of metadata, diagnostic severity, versioning, and whether metadata can be
queried at runtime. Runtime retention/reflection, arbitrary annotation
processors, and attributes that grant trust, suppress safety checks, alter
ownership, or silently change ABI are outside the initial proposal. No
attribute can certify an external implementation or substitute for a
verifier check.

### 5.13 Interface inheritance and shared contracts

Multiple classes implementing multiple behavioral contracts is distinct from
one interface inheriting another. The initial proposal leaves interface
inheritance open and does not imply a multiple-inheritance graph merely
because a class can implement several interfaces. The design must choose
between no interface inheritance initially and a restricted acyclic
superinterface graph, then define generic substitution and inherited member
lookup.

Interface constants, if admitted, should be immutable compile-time values
with explicit qualification when inherited names collide; they are not
per-instance mutable fields. Default methods need deterministic lookup across
the class, base chain, and every implemented/inherited interface. Unrelated
defaults with the same applicable signature must either require an explicit
class override/qualification or be rejected as ambiguous; silently selecting
by declaration order is not acceptable. The exact conflict-resolution rule,
constant model, and relationship to existing trait associated items require
approval.

### 5.14 Common object operations

There is no mandatory root `Object` class in the proposal, so a universal
inherited method set is not assumed. The design must decide how these
operations are expressed and whether any are provided by standard traits or
explicit APIs:

- **Value equality:** type-defined equality remains distinct from logical
  identity. Any equality contract must state whether it is structural,
  user-defined, or unavailable for a type.
- **Identity:** if observable, it is an explicit operation and is not pointer
  equality; moves preserve it. Storage relocation must not change the result.
- **Hashing:** only available under an explicit contract consistent with the
  type's equality. Mutating a value in a way that changes its hash while it
  resides in a hash collection must follow the collection's existing
  invariants; no implicit hash from an address is allowed.
- **Text representation:** formatting is explicit and effect-aware. There is
  no automatic universal `toString` call, hidden allocation, or recursive
  formatting of arbitrary object graphs.
- **Cloning:** cloning is explicit and must distinguish value duplication
  from cloning an explicit shared handle. Deep/shallow behavior, resource
  duplication, failure, and identity of the clone require a contract. It
  cannot duplicate a unique owner or silently alias mutable state.

Names such as `equals`, `hashCode`, `toString`, `clone`, or an identity
operator are illustrative comparisons, not Vega APIs. The mapping to current
or future traits and standard-library contracts remains an approval decision.

### 5.15 Ownership, references, nullability, and memory management

Class instances follow the same one-owner model as other Vega-owned values:

- `own` transfers one owner and invalidates the source.
- `read` creates a shared immutable borrow bounded by its source lifetime.
- `mut` creates an exclusive mutable borrow.
- `Shared[T]` and `Weak[T]` remain explicit; classes do not infer reference
  counting.
- `Option[ClassType]` is the proposed safe absence representation. No
  unrestricted `null` is added.
- Borrowed and dynamic views cannot be stored, returned, or captured beyond
  their proven source lifetime.
- No GC requirement, arbitrary finalizer, implicit `Box`, hidden clone, or
  hidden shared mutable alias is introduced.

If optional shared allocation is approved, it needs explicit APIs, reference
cycle policy, synchronization, weak-reference behavior, allocation failure,
and destructor ownership. It cannot change the default class lifecycle.

### 5.16 Drop and failure cleanup

The candidate deterministic destruction order is:

1. Run the derived class's explicitly permitted Drop behavior.
2. Drop initialized derived fields in reverse initialization order.
3. Run the base class's permitted Drop behavior.
4. Drop initialized base fields in reverse initialization order.

This ordering is a proposal requiring approval. It must guarantee exactly-once
cleanup on normal return, `Result` propagation, early exit, and constructor
failure. User-defined destruction must not resurrect `self`, retain invalid
references, double-drop a base subobject, or turn panic/unwind into an
unmodeled path. The eventual lowering must use the canonical owner/Drop model.

### 5.17 Generics, FFI, and asynchronous features

Generic classes and methods should use existing monomorphization unless a
specific runtime-generic representation is separately approved. The initial
proposal is invariant generic parameters; variance requires a complete
subtyping and ownership proof. Each specialized class needs a concrete
verified layout and Drop plan.

FFI is a separate trust boundary. A class layout is not automatically a C,
Rust, or C++ ABI. OOP types cross FFI only through an explicitly versioned
representation and complete ownership/destructor contract. Existing FFI
rules remain authoritative.

Async methods and captured class instances are not supported by this proposal
until suspension, cancellation, borrow lifetimes, and exactly-once Drop are
represented by the common state-machine and ownership contracts.

## 6. Required pipeline and acceptance scale

An OOP feature is not complete because it parses. Each feature must pass all
applicable stages:

1. Approved language specification and syntax.
2. Parser and stable AST representation.
3. Name/access resolution and type checking.
4. Ownership, borrowing, lifetime, and initialization verification.
5. Typed IR representation.
6. Independent Verified IR verification.
7. Resource SSA and low-level lowering, preserving identity and effects.
8. Verified layout and recursive Drop plans.
9. Native C lowering and execution for declared targets.
10. Native ASM lowering and execution for declared targets, with no C fallback.
11. Native backend integration when that backend exists.
12. Runtime, positive/negative tests, differential tests, and CI evidence.
13. Formal proof obligations as the VFV roadmap reaches the relevant phase.

Publish status separately as specified, frontend-recognized,
IR/Resource-SSA-represented and verified, backend/runtime-implemented with
target/subset, and certified by observed tests/CI. A stage cannot be reported
as a later stage.

## 7. Testing and certification plan

Every eventual feature needs positive and negative tests at its relevant
layers. The test corpus must include:

- Construction, initialization order, missing/incorrect arguments, and
  constructor failure cleanup.
- Private/protected/module access from permitted and forbidden locations.
- Invalid inheritance, inaccessible/final/sealed base declarations, and
  incomplete abstract or interface implementations.
- Override signature/mode mismatch, missing `override`, overload selection,
  ambiguous overloads, and unsupported method hiding.
- Static/dynamic dispatch, default-method conflicts, multiple interfaces, and
  generic specialization.
- The complete approved error-handling capability: propagation, local
  recovery/handler selection, constructor failures, cleanup on every error
  edge, panic/unwind boundaries, and destructor-failure paths.
- Local/anonymous type scope or its approved equivalent, type/dispatch
  identity, captures, lifetime escape, and exactly-once destruction.
- Runtime type tests refined through pattern matching, including failed
  tests, base/interface views, and preserved receiver ownership modes.
- Attribute validation, unknown attributes, metadata inheritance, and proof
  that metadata cannot suppress safety checks or alter runtime behavior
  silently.
- Superinterface inheritance graphs, generic contracts, inherited constants,
  default conflicts, explicit resolution, and ambiguity rejection.
- Object value equality, stable identity, equal-hash requirements, explicit
  text formatting, and clone ownership/identity semantics.
- Invalid upcasts/downcasts, failed checked casts, descriptor mismatches, and
  attempts to forge runtime type information.
- Moves, reads, mutable borrows, shared handles, partial initialization,
  partial moves, and use-after-move.
- Nested/inner lifetime escapes, captured outer references, and
  reallocation/movement where identity is observable.
- Base/derived field destruction order and exactly-once Drop on normal,
  error, propagation, and failed construction paths.
- C/ASM differential behavior for the exact shared subset, including output,
  exit code, errors, and destructor/resource accounting.
- FFI rejection without a verified representation/contract; no tests may
  claim an arbitrary external library is safe.

Retain all existing Vega tests and assertions. Sanitizers supplement these
tests; they do not prove memory safety or replace formal obligations.

## 8. Explicitly undecided concepts

The entries in the decision register below are proposals, not silent design
decisions. A `YES` in the approval column means explicit language-design
approval is needed before the decision becomes normative. No implementation
may infer approval from this document or its examples.

## 9. OOP decision register

| Decision | Proposed behavior | Alternatives | Vega compatibility | Ownership implications | Performance implications | IR implications | Backend implications | Security implications | Required tests | Approval |
|---|---|---|---|---|---|---|---|---|---|---|
| Class inheritance | Single inheritance only for the initial model. | No class inheritance; multiple inheritance; composition only. | Keep structs/value types distinct and no required root class. | Base and derived subobjects stay under one owner. | One base layout; no multiple-base adjustment thunks. | Explicit base relation and verified projections. | Target-specific base offsets and method lowering; no shared C/ASM fallback. | Reject ambiguous base layouts and forged base views. | Layout, upcast, override, Drop order, invalid hierarchy. | YES |
| Interface inheritance and contracts | Class implementations of multiple contracts remain separate from interface-to-interface inheritance; initially prefer no superinterface graph until an acyclic model is approved. Constants are immutable compile-time values if admitted; conflicting inherited defaults require explicit resolution or rejection. | Restricted acyclic superinterface DAG; no interface inheritance; new interface system; traits only/static. | Reuse trait contracts where possible and avoid implicit mutable interface state. | Views borrow or explicitly own; constants create no per-instance owner. | Graph lookup/default resolution costs are compile-time; runtime dispatch remains explicit. | Verified inheritance DAG, generic substitutions, constant lookup, and one selected default method. | Both backends consume the same resolved member and descriptor metadata. | Reject cycles, ambiguous names/defaults, and hidden mutable state. | Cycles, generic inheritance, constant collisions, unrelated defaults, explicit override/qualification. | YES |
| Root `Object` | No mandatory root class. | Java-style universal root; implicit runtime root. | Free functions and existing nominal types stay independent. | No universal reference/owner conversion. | Avoid per-object root metadata when unused. | No implicit root edge in the type graph. | No mandatory root ABI/runtime symbols. | Fewer implicit casts and dispatch assumptions. | Programs without classes and rejected implicit root casts. | YES |
| Object identity/equality | If identity is observable, use an explicit logical identity operation distinct from type-defined `==`; raw address is not identity. | No identity; pointer identity; value-only equality; mandatory runtime ID. | Preserve explicit Vega equality contracts and avoid a mandatory root class. | Moves preserve identity; clones cannot duplicate a unique owner or silently alias. | Identity metadata is needed only if observable. | Stable logical identity and alias relation when required. | Backends implement identity only for the declared subset. | IDs cannot be forged or reused while observable. | Move, borrow, clone, equality, address relocation cases. | YES |
| Common object operations | No universal inherited API is assumed. Equality, hashing, text formatting, and cloning use explicit approved contracts; equal values must obey the chosen hash contract, formatting is not implicit, and clone semantics state depth/resource/identity behavior. | Universal `Object` methods; standard traits; explicit free functions; omit unsupported operations. | No mandatory root or invented standard-library signatures. | Clone must preserve unique ownership; shared-handle clone is distinct; formatting cannot extend borrows. | No hidden allocation, dispatch, or recursive graph walk. | Resolved operation IDs and effects; clone/drop and hash/equality obligations explicit. | Only verified operations lower per target; no generic fallback. | Prevent address-based hash, hidden aliasing, recursion/DoS, or clone double-drop. | Equality/hash consistency, mutation in hash collections, formatting cycles/side effects, clone failure/identity. | YES |
| Reference semantics | Owned value by default; borrowed views for `read`/`mut`; explicit `Shared[T]` for sharing. | Java-style implicit aliases; always-reference class handles; value-only classes. | Preserve Vega mode syntax and explicit sharing. | `mut` stays exclusive; `own` transfers one owner. | No mandatory heap or reference count. | Explicit borrow/owner transitions. | Inline or indirect representation must preserve same semantics. | Prevent dangling aliases and hidden mutable sharing. | Alias, move, use-after-move, Shared/Weak lifecycle. | YES |
| Nullability | Use `Option[ClassType]`. | Nullable references; sentinel null; non-null-only API. | Aligns with existing Option/Result. | `None` owns no object; `Some` owns/borrows according to its type. | Tagged representation as verified by layout. | Explicit Option payload and active-variant state. | No null pointer assumption without checked lowering. | Reject null dereference/type confusion. | None/Some branches, invalid nullable conversions. | YES |
| Dynamic dispatch | Explicit dispatch only through an object-safe view; vtable is a candidate. | No dynamic dispatch; tagged-union dispatch; dictionary passing. | Static trait bounds remain static. | Receiver mode is carried through call. | Indirect call and metadata cost only when selected. | Typed dispatch operation with target/method identity. | Independent native C and ASM lowering; unsupported dispatch rejects. | Verify descriptor/signature before indirect call. | Dispatch target, override, invalid table mutation. | YES |
| Vtable ABI | No stable cross-toolchain ABI initially; internal target-specific metadata only. | Stable ABI; compiler-private table; dictionary passing. | Compatible with target/profile-scoped ABI policy. | Entries cannot manufacture ownership or extend lifetimes. | Table shape and indirection are measurable. | Versioned verified descriptor, not raw pointer semantics. | C/ASM layout per target; FFI requires separate versioning. | Validate slot/type/signature and prohibit forged tables. | Mismatch, stale descriptor, target profile tests. | YES |
| Constructors/chaining | Constructors establish full invariants; base init precedes derived init; failure returns explicit error and cleans partial fields. | Default zero constructor; factory-only API; Java-like implicit chaining. | Preserve explicit Result and no partially observable `Self`. | Initialize each owner once; reverse cleanup on failure. | No hidden initialization or allocation. | Constructor and partial-init/drop states explicit. | Both backends implement same cleanup graph or reject. | Prevent uninitialized reads/escape and double drop. | Wrong args, delegated/base order, each failure point. | YES |
| Error and exception model | The mission requires error propagation, recoverable handling, composition, and guaranteed cleanup. `Result`/`?` is a candidate Vega-native design, not presumed complete until OOP-0 closes its use-case matrix. | Result/match/scope-cleanup composition; an explicit Vega handler construct; effect-typed exceptions; traditional `throw`/`catch`/`finally` if needed to close a documented gap. | Preserve explicit errors and panic distinction; literal Java syntax is optional, equivalent capability is not. | Cleanup on every error edge; no handler skips or duplicates Drop. | Result edges are explicit; handlers/unwinding add runtime and code-size costs. | Error edges, cleanup state, handlers and unwind semantics are represented when selected. | C/ASM preserve the same error and cleanup semantics or reject. | Prevent unsupported FFI unwind and destructor panic from corrupting ownership. | Propagation, local recovery, handler selection, constructor failure, cleanup, nested errors, Drop/panic interactions. | YES |
| Local and anonymous types | Local and anonymous/ad-hoc type capabilities remain in mission scope; OOP-0 chooses explicit declarations or a Vega-native composition only if it satisfies the capability matrix. They may be implemented in a later milestone. | Local nominal types; anonymous contract implementations; local types composed with closures/traits when demonstrated equivalent. | Keep lexical scope and names deterministic; do not infer Java capture semantics. | Captures must be declared borrows/owners and cannot outlive sources. | Local types may add monomorphization/layout/code-size complexity. | Lexical type identity or equivalent dispatch identity, generic environment, capture projections, and Drop state. | Per-target lowering only after a concrete representation exists. | Reject hidden captures and escaping borrowed environments. | Scope/name resolution, capture escape, type identity/dispatch, lifetime and Drop. | YES |
| Runtime type test and pattern refinement | Prefer a checked type-aware pattern that yields a scoped, verified base/interface/concrete view; decide whether a standalone boolean test is needed. Failure uses explicit `Option`/`Result`-style control, not an unchecked cast. | `instanceof`-like predicate; pattern-only refinement; no runtime tests; full reflection. | Preserve pattern-match semantics and explicit absence; syntax remains open. | Successful refinement preserves receiver mode and source lifetime; no implicit move/clone. | Descriptor lookup cost only when requested. | Verified dynamic type test, branch refinement, and explicit success/failure edge. | C/ASM implement only verified descriptor checks for declared targets. | Reject forged descriptors, type confusion, and unchecked pointer casts. | Positive/negative matches, wrong subtype/interface, moved owner, borrow scope, generics. | YES |
| Attributes and metadata | Consider only compiler-checked compile-time attributes initially: Override-like validation and Deprecated-like diagnostics. Unknown attributes, inheritance, retention, and user-defined metadata require explicit policy; no attribute suppresses safety checks. | Keyword modifiers; built-in attributes; extensible compile-time attributes; runtime-retained annotations/reflection. | Keep metadata distinct from syntax, semantics, and runtime capabilities. | Attributes cannot grant ownership, lifetime, trust, or alias permissions. | Compile-time-only attributes avoid runtime cost; processors may add build cost. | Validated metadata facts must be attached to declarations and independently checked where safety-relevant. | Emitters receive validated facts; they do not reinterpret annotation names. | Reject forged/safety-suppressing metadata and unsafe processors. | Missing/invalid override, unknown attributes, deprecation diagnostics, inheritance and schema/version cases. | YES |
| Static initialization | Prefer compile-time constants and static methods; mutable static state requires explicit synchronization. | Arbitrary class initializer; lazy once; no mutable statics. | Avoid hidden startup order and global alias changes. | Shared state requires explicit synchronization/ownership. | Lazy/once guards have runtime cost. | Initialization effects and failure state represented. | Runtime support must be equivalent per target. | Reject cycles, reentrancy hazards, unsynchronized mutation. | Initialization order, races, failure and cycle tests. | YES |
| Access control | Explicit `public`, `private`, module-level, and a precisely bounded `protected` if retained. | Public/private only; package visibility; no protected. | Must work across modules and future separate compilation. | Visibility cannot grant extra ownership modes. | Compile-time metadata only; no runtime checks by default. | Visibility metadata checked before lowering. | Backends cannot expose private storage as API. | Reject forbidden access, including inherited paths. | Matrix of class/field/method/constructor/nested access. | YES |
| Covariant returns | Initially require exact return type and receiver-mode compatibility. | Allow verified covariance; no override covariance ever. | Avoid unapproved subtyping/conversion rules. | A narrower borrowed return must preserve source lifetime. | Exact signatures simplify dispatch. | Override verifier checks return and lifetime proof. | Vtable ABI requires compatible return representation. | Prevent unsafe cast or owner-mode widening. | Covariant owner/read/mut positive/negative cases. | YES |
| Method overloading | Exact-type, deterministic resolution; ambiguous calls rejected; no implicit conversion ranking. | No overloads; priority conversion; named constructors only. | Consistent with explicit conversion rules of v0. | Candidate selection includes receiver and argument modes. | Resolution is compile-time; no runtime cost. | Call links to one resolved method ID. | Emitters receive resolved calls only. | Avoid selection dependent on backend or ABI. | Exact match, arity, ambiguity, generic bound cases. | YES |
| Static method hiding | Do not support hiding initially; inherited static methods resolve by declaration owner. | Java-style hiding; forbid inherited static names. | Prevent confusing dynamic dispatch with static resolution. | No receiver ownership transfer unless explicitly declared. | Compile-time lookup only. | Resolution records defining class. | No vtable slot for static method. | Reject ambiguous names. | Base/derived same-name negatives and explicit qualification. | YES |
| Default interface methods | Reuse existing trait defaults where object-safe; conflicting defaults require explicit resolution. | No defaults; class-only defaults; Java-style conflict rules. | Preserve current simple trait-default behavior. | Default receiver uses declared borrow mode. | May share implementation or monomorphize. | Resolved default implementation recorded in verified metadata. | Both backends lower the same chosen body. | No runtime ambiguity or privilege escalation. | Single/multiple default, explicit override, conflict. | YES |
| Final/sealed | Separate final class, final method, immutable field, and sealed hierarchy meanings. | One `final` keyword; closed-world-only hierarchy. | Do not equate immutability with non-inheritance. | Finality cannot bypass ownership/drop. | Sealed sets may enable devirtualization. | Closed set verified before optimization. | Backend optimization must preserve dispatch semantics. | Prevent unlisted subclass or invalid override. | Each modifier independently positive/negative. | YES |
| Nested/inner classes | Static nested types first; captured inner types deferred until explicit borrow/owner model exists. | No nested types; always implicit outer reference. | No hidden lifetime or capture semantics. | Outer capture is a declared borrow or owned field. | Static nested types are near-zero overhead; capture adds state. | Capture and lifetime represented explicitly. | Layout and Drop include capture contract. | Reject escape of borrowed outer and stale references. | Nested lookup, capture escape, enclosing drop. | YES |
| Generic variance | Invariant parameters initially. | Declaration-site variance; use-site variance; infer variance. | Avoid importing Java/C# variance absent subtyping proof. | Variance must preserve read/mut/own and lifetime safety. | Invariance simplifies specialization. | Specialized type and bounds preserved. | Layout specialized per concrete type; no erased mismatch. | Prevent write-through covariance and type confusion. | Positive invariant use and rejected unsafe conversions. | YES |
| Drop order | Derived Drop, derived fields reverse-init, base Drop, base fields reverse-init; exactly once. | Base before derived; no user Drop hook; composition only. | Extend Vega deterministic Drop, not finalizers. | Every live subobject has one owner/destructor. | Order can affect code size and calls. | Drop plan explicitly includes inheritance chain and state. | C/ASM execute the same verified plan or reject. | Prevent double-free, leaks, resurrection, partial-init misuse. | Counters across all exits, errors, constructor failures. | YES |
| Optional shared allocation | Explicit `Shared`/`Weak` only; no implicit GC or refcount for ordinary classes. | Optional tracing GC; implicit RC; prohibit shared classes. | Align with current explicit-sharing design. | Define cycle and weak-handle destruction precisely. | Allocation/refcount cost occurs only when requested. | Allocation IDs and synchronization effects explicit. | Runtime support by backend/target, not compiler magic. | No data races, leaks hidden by cycles, or invalid weak access. | Clone/upgrade/drop/cycle/concurrency tests. | YES |
| Runtime type information | Minimal explicit verified type descriptors only when dynamic dispatch/downcast needs them. | No RTTI; full reflection; string-name registry. | Maintain v0 no-reflection direction unless approved. | Descriptor lookup cannot extend borrow or ownership. | Metadata and lookup cost measured. | Type IDs and descriptor relations verified. | Target-specific descriptors, no arbitrary pointer casts. | Validate hierarchy and reject forged/mismatched IDs. | Upcast/downcast, stale/invalid descriptor, generic IDs. | YES |

## 10. Decision and approval policy

The register is intentionally unresolved. Before implementation contracts are
approved, each entry must record the accepted behavior, rationale, alternatives
rejected, ABI/ownership consequences, and approving decision. If approval
changes current v0 semantics, update [ESPECIFICACION_V0.md](ESPECIFICACION_V0.md)
in the same approved design change. Otherwise keep OOP semantics as a separate
future extension.

The documentation itself approves no entry. In particular, single
inheritance, a trait-based interface model, object identity representation,
constructor syntax, protected visibility, static initialization, generic
variance, and Drop order all require explicit approval.

## 11. References

- [Compiler architecture](ARQUITECTURA_COMPILADOR.md)
- [Current v0 specification](ESPECIFICACION_V0.md)
- [Verified IR v0](IR_VEGA_V0.md)
- [Resource SSA owner model](RESOURCE_SSA_OWNER_MODEL.md)
- [Formal verification architecture](VERIFICACION_FORMAL.md)
- [Formal verification roadmap](ROADMAP_VERIFICACION_FORMAL.md)
- [OOP compiler architecture proposal](OOP_ARCHITECTURE.md)
- [OOP implementation roadmap](ROADMAP_OOP.md)
