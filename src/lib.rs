//! Draft contracts between Cartan components.
//!
//! This file contains all type and trait declarations in reading order. Each
//! type's documentation defines its terminology. The crate has no
//! dependencies and represents descriptions rather than implementations.
//! Accessors and well-formedness checks are in `checks.rs`; tests are in
//! `tests.rs`.
//!
//! The contracts define kinds, layouts, programs, units and supply, with
//! the versions and stops of a run: the boundary between a compiler and a
//! runtime. What lies inside either is not stated here, so any compiler can
//! implement [`Supplier`] for the same runtime. What an application asks of
//! a runtime is not stated either, while both live in one repository.
//! [`backend`] states what a runtime asks of the device that runs a
//! target's code. [`execution`] states what a session asks of the engine
//! that executes its demands, and what that engine takes from a provider of
//! checked artifacts.
//!
//! The boundary between the shared application and a frontend is stated
//! here and agreed before a frontend in another repository depends on it.
//! [`Application`] states passive editor and result descriptions, revision-
//! checked editing and submission, pending interaction, bounded step control,
//! and explicit visible-result refresh for one frontend.
//!
//! Gap: additional application controls and host persistence capabilities.
//! The input contract calls for no new application/runtime transport.
//!
//! A code generator describes compiled code as a [`Unit`]: its inputs,
//! results, storage requirements and stages. The runtime binds inputs,
//! provides storage, launches stages and publishes results. Compiled code
//! neither allocates memory nor publishes results.
//!
//! All contracts are drafts. Paragraphs beginning `Gap:` identify unspecified
//! parts; those beginning `Decide:` identify open design choices.

// ===========================================================================
// Kinds: logical value structure
// ===========================================================================
//
// Kinds identify the language values that cross component boundaries.
// Analysis assigns kinds to expressions; this section defines their shared
// representation.
//
// A kind is logical: `Int` specifies neither a bit width nor a storage
// location. Ports specify those representation choices.
//
// A fiber is fixed-width plain data and is the only permitted Array element.
// Kinds consist of fibers or structures built from fibers and other kinds.
// The type definitions exclude invalid combinations such as Arrays of
// Structs.
//
// Fibers and kinds are defined once in separate tables and referenced by
// index. Nested Structs and fibers shared by several Arrays therefore need
// only one definition and one derivation of their properties.
//
// The fiber definitions are not exhaustive and do not require every component
// to support every fiber. Storage representations remain unspecified where
// their definition would be costly; components may report those fibers as
// unsupported.
//
// Functions are resolved during analysis and are not values that cross these
// boundaries.
//
// Gap: Lists, Maps, the unit kind `None` and views
// are not yet represented.
//
// Decide: how an authored view crosses. Its representation keeps nested
// layout, text, readouts and graphics as structure, with references that let
// typed data and substructure be shared. It is not a terminal frame, a DOM
// tree or a flattened picture. The candidates are a kind of its own with a
// closed vocabulary of parts, or ordinary structural values under an agreed
// schema. A view built only by a host defers this representation and does not
// complete the authored-view goal. Collections of a varying number of children
// and a view's configuration are capabilities to state as they are needed.
//
// Decide: what an authored activation carries and how it is accepted. In the
// first case it identifies an operation the supplier described, with static
// write targets; current values are read when the shared coordinator handles
// the event, and the accepted changes are published atomically in the run the
// activation was made for. It is not a function value. A frontend delivers the
// event and the operation's identity, never source to evaluate or mutable
// access to a run's storage. The operation's identity, its association with a
// run and inputs captured for later gestures remain to be stated.

/// A scalar category independent of representation width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Primitive {
    Bool,
    Int,
    Real,
}

/// The form of a Range, also the form of an Array axis. Ranges and Arrays with
/// different forms have different kinds. Every axis has an explicit
/// form here. A type written in a document with only a rank leaves each form
/// to be inferred from the values assigned.
///
/// Gap: the representation of a finite stored portion of an axis with an open
/// end is unspecified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisKind {
    /// Bounded at both ends, written `0..100`.
    Closed,
    /// Bounded above only, written `..100`.
    OpenBelow,
    /// Bounded below only, written `0..`.
    OpenAbove,
    /// Unbounded, written `..`.
    Open,
    /// Wraps around, written `..0..100`.
    Periodic,
}

/// A category of runtime shape information. A unit supplies each shape field
/// as a fixed value or a reference into its shape table.
///
/// A kind fixes structural properties, including Array axis forms, at compile
/// time. Shape fields describe axis origins and extents, List lengths, String
/// encoded lengths and Optional presence.
///
/// Presence is a shape field but does not count elements. An absent value is
/// distinct from an empty value: it owns no storage, and its lengths and
/// domains are inapplicable. Those fields are neither read nor used to
/// determine storage capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeField {
    /// Whether an Optional value is present.
    Presence,
    /// The number of elements in a List.
    Length,
    /// The number of UTF-8 code units in a String, not a character count.
    EncodedLength,
    /// The domain of an Array: an origin and an extent for each axis.
    Domain { rank: usize },
}

/// The scalar field of a vector space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Real,
    Rational,
    Complex,
}

/// An index into a table of fiber definitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FiberRef(pub u32);

/// Fixed-width plain data suitable for one Array element. A fiber contains
/// neither references nor information determined only at run time.
///
/// Composite fibers refer to their constituent fibers. Product and Sum
/// identity includes member names, order and payload types, but excludes the
/// name under which the fiber was declared.
///
/// Gap: a Product's declared algebra is part of its identity but is not
/// represented. Products differing only in algebra are therefore incorrectly
/// identified as the same fiber.
///
/// Gap: the dual of a vector space is a distinct fiber but is not
/// represented.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fiber {
    Bool,
    Int,
    Real,
    /// An exact fraction with a numerator and a positive denominator.
    Rational,
    /// A complex number: `re` and `im`.
    Complex,
    /// A color: `r`, `g`, `b` and `a`.
    Color,
    /// An element of a vector space with at least one component over the
    /// specified field. Integer vectors are excluded because the integers do
    /// not form a field.
    Vector {
        over: Field,
        count: u32,
    },
    /// A rotation of the plane.
    SO2,
    /// A rotation of space.
    SO3,
    /// A matrix with a stated number of rows and columns.
    Mat {
        rows: u32,
        columns: u32,
    },
    /// An antisymmetric form of a stated degree on a stated dimension.
    Form {
        degree: u32,
        dimension: u32,
    },
    /// A symmetric metric on a stated dimension.
    Metric {
        dimension: u32,
    },
    /// Named components in order.
    Product(Vec<(String, FiberRef)>),
    /// Exactly one of at least two ordered, distinctly named variants, each
    /// with an optional payload.
    Sum(Vec<(String, Option<FiberRef>)>),
}

/// An index into a table of kind definitions.
///
/// Within a checked table, references are equal exactly when they denote the
/// same represented kind. This guarantee excludes distinctions not yet
/// represented, such as Products differing only in algebra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KindRef(pub u32);

/// The logical structure of a value, expressed through references to its
/// constituent fibers and kinds.
///
/// An Array contains a fiber at each site. Optionals, Structs, Tuples and
/// Sums may contain values of any kind. The types enforce the restriction
/// that Array elements are fibers.
///
/// Struct identity includes member names, order and kinds; Tuple identity
/// follows its positions; Sum identity includes variant names, order and
/// payload kinds. Declaration names are excluded. A Struct and a Product
/// remain distinct even with identical names and members, as do a Tuple and a
/// Vector, and a Sum and a Sum fiber.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Decoded Unicode text, distinct from a fiber or a collection of scalars.
    String,
    /// A run of integer coordinates with a static form and runtime bounds.
    /// A box is an ordinary Tuple of Ranges, including at rank one; it has no
    /// separate kind. A Range is not a fiber and has no shape fields.
    ///
    /// The supported physical profile uses signed `I64` endpoint parts in a
    /// `Layout::Group` or `Layout::Repeat`, ordered as follows:
    ///
    /// | Form | Parts |
    /// | --- | --- |
    /// | Closed or Periodic | inclusive lower, exclusive upper |
    /// | OpenAbove | inclusive lower |
    /// | OpenBelow | exclusive upper |
    /// | Open | none |
    ///
    /// Unbounded ends have no payload or sentinel. A present Open Range is
    /// distinct from an absent Optional. For bounded forms the upper endpoint
    /// is at least the lower; crossed construction normalizes to an empty
    /// Range at its lower endpoint. Periodic empty Ranges are permitted.
    /// Inclusive source spelling is normalized after widening, without
    /// overflowing source arithmetic. This profile represents every signed32
    /// source interval, including its full inclusive span, without enumeration.
    ///
    /// The profile does not define source integer width. A producer must report
    /// an unsupported representation if a normalized endpoint cannot fit I64.
    /// A consumer must validate supported coordinate bounds before narrowing
    /// held endpoints. Kind and layout checks cannot inspect payload contents
    /// and do not authorize wrapping or clamping an unsupported coordinate.
    /// Array origin/extent descriptors are derived from these endpoints using
    /// exact, checked arithmetic; a Range's bounds are ordinary payload data.
    Range(AxisKind),
    /// A single fiber value.
    Fiber(FiberRef),
    /// One fiber at each site of a domain. The kind specifies the number and
    /// form of its axes; origins and extents belong to the value's shape.
    Array {
        element: FiberRef,
        axes: Vec<AxisKind>,
    },
    /// A value of the inner kind or absence. Directly nested Optionals are
    /// excluded: repeated absence has the same meaning as a single absence.
    Optional(KindRef),
    /// Named members in order, each of any kind.
    Struct(Vec<(String, KindRef)>),
    /// Positions in order, each of any kind.
    Tuple(Vec<KindRef>),
    /// Exactly one of at least two ordered, distinctly named variants, each
    /// with an optional payload of any kind. It is not a fiber, even when
    /// every payload is one, so it is never an Array element.
    ///
    /// Its layout is a Sum's [`Layout::Group`]: an Int tag holding the active
    /// variant's position, then every variant's payload in declared order,
    /// each with its own shape fields. An inactive payload holds the valid
    /// Default of its kind, recursively. For example, rational zero has
    /// numerator 0 and denominator 1. A bounded positive-rank Array has
    /// zero extents at origin zero. A rank-zero Array holds one default
    /// element. An Optional is absent and its inner fields are inapplicable.
    /// A nested Sum uses its first variant with that variant's default payload.
    /// A Sum fiber within a payload follows its own padding rules.
    ///
    /// Each Default preserves the declared kind, including axis and Range
    /// forms. A producer reports an unsupported representation when it cannot
    /// construct a valid Default of that kind. An open Range retains its
    /// open ends. The finite stored portion of an open Array remains a gap.
    ///
    /// A tag does not by itself change which shape fields apply. Ordinary
    /// Optional presence still governs enclosed fields. A fixed shape entry
    /// must hold wherever it applies. A result can reuse an input shape
    /// when they are known to agree for every possible outcome. Otherwise
    /// the producer supplies the selected shape before any operation that
    /// needs it, according to the ordinary shape dependency rules.
    ///
    /// A bound value's tag is a variant position. A value whose tag is not is
    /// an invalid binding: a holder that reads the tag reports it as one
    /// rather than reading any variant. Description checks cannot read a tag.
    /// A capture holds the active variant and its payload alone.
    Sum(Vec<(String, Option<KindRef>)>),
}

/// A violation of the fiber or kind table's structural requirements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindDefect {
    /// A fiber references itself or a later definition. References must point
    /// to earlier fibers, excluding recursive definitions.
    FiberNotYetStated { at: FiberRef, names: FiberRef },
    /// A Vector has no components, or a Sum has fewer than two variants or
    /// repeats a variant name.
    Malformed { at: FiberRef },
    /// Duplicate fiber definitions.
    FiberStatedTwice { first: FiberRef, again: FiberRef },
    /// A kind references an undefined fiber.
    UnknownFiber { at: KindRef, names: FiberRef },
    /// A kind references itself or a later definition. References must point
    /// to earlier kinds, excluding recursive definitions.
    NotYetStated { at: KindRef, names: KindRef },
    /// A Sum has fewer than two variants or repeats a variant name.
    MalformedKind { at: KindRef },
    /// An Optional directly holds an Optional.
    NestedOptional { at: KindRef },
    /// Duplicate kind definitions.
    StatedTwice { first: KindRef, again: KindRef },
}

/// Unique fiber and kind definitions. References to fibers within a fiber, or
/// to kinds within a kind, must point to earlier entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kinds {
    pub fibers: Vec<Fiber>,
    pub kinds: Vec<Kind>,
}

// ===========================================================================
// Layouts: physical value representation
// ===========================================================================
//
// A layout specifies where a value's scalars are stored. A kind may admit
// several layouts: an Array of Products may store each Product in one plane,
// distribute its components across planes, or combine these arrangements.
//
// Layouts follow kind structure and are defined once in a table, with
// references to constituent layouts. Shared layouts do not require repeated
// definitions.
//
// A layout identifies planes by zero-based indices, independently of any
// allocation. A port supplies one storage slot per plane.
//
// A plane is a sequence of equally sized elements. Scalars occupy byte
// offsets within an element; the layout specifies the byte range used in each
// plane.

/// The machine representation of a scalar.
///
/// Gap: storage width does not specify arithmetic width. Int arithmetic wraps
/// at its arithmetic width, and Real arithmetic depends on precision. These
/// are semantic properties, not layout choices; this contract does not permit
/// changing them.
///
/// An Int uses `I32` or `I64`; a Real uses `F32` or `F64`. A Bool uses `I32`
/// with 0 for false and 1 for true. Description checks cannot inspect stored
/// values, so writers must enforce this Boolean representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    I32,
    I64,
    F32,
    F64,
}

/// A zero-based plane index within a layout. Each plane contains equally
/// sized elements and requires storage supplied by the value's holder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Plane(pub u32);

/// An index into a table of layout definitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayoutRef(pub u32);

/// A constituent layout positioned within a group by plane and byte offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    pub layout: LayoutRef,
    /// The group's plane corresponding to this part's plane zero.
    pub plane: Plane,
    /// The byte offset of this part within an element.
    pub offset: u32,
}

/// A layout defined through references to constituent layouts. Its plane
/// count and ordered shape fields are derived from those constituents.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    /// UTF-8 text in one plane of one-byte code units, without a terminator.
    /// Its sole shape field is the encoded length. Published content is valid
    /// UTF-8; this does not prescribe the spelling of a String literal.
    Utf8,
    /// One scalar, at the start of an element of one plane.
    Scalar(Scalar),
    /// Parts in kind order. Parts sharing a plane occupy different byte
    /// offsets within each element; parts in separate planes have separate
    /// storage.
    ///
    /// A group represents Product, Struct and Tuple members in order; a
    /// Rational's numerator and denominator; a Complex value's `re` and `im`;
    /// or a Color's `r`, `g`, `b` and `a`. A Range uses the ordered I64 endpoints
    /// specified by its kind, with an empty group for an Open Range.
    /// A Sum, fiber or kind, uses an Int tag for the active variant's
    /// position, followed by all variant payloads in declaration order.
    /// A Sum fiber has zero padding in the leaves of inactive variants.
    /// A general Sum holds a valid Default in each inactive payload slot,
    /// as specified by [`Kind::Sum`].
    Group(Vec<Part>),
    /// A fixed number of equally spaced copies of one layout. Copies either
    /// share planes at distinct byte offsets or occupy separate planes. This
    /// represents a Vector or any group of identical parts.
    Repeat {
        part: LayoutRef,
        count: u32,
        plane_step: u32,
        offset_step: u32,
    },
    /// An Array with one element at each domain site, using the element's
    /// planes. Its sole shape field is the domain.
    ///
    /// Sites are stored in the order of their indices with the last axis
    /// varying fastest: the element at index `(i, j)` of a domain with
    /// origins `(a, b)` and extents `(m, n)` is element `(i - a) * n +
    /// (j - b)` of each plane.
    Array(LayoutRef),
    /// An Optional whose shape fields begin with presence, followed by those
    /// of its inner value.
    Optional(LayoutRef),
}

/// A violation of a layout table's structural requirements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutDefect {
    /// A layout references itself or a later definition.
    NotYetStated { at: LayoutRef, names: LayoutRef },
    /// A layout exceeds the available plane count, or a count or byte offset
    /// exceeds its representation.
    TooLarge { at: LayoutRef },
    /// Two group parts overlap within a plane. Overlap is checked over each
    /// part's full byte span.
    PartsOverlap {
        at: LayoutRef,
        first: u32,
        second: u32,
    },
    /// Repeated copies overlap: their byte stride is smaller than one copy's
    /// span in shared planes, or their plane stride is smaller than one
    /// copy's plane count.
    CopiesOverlap { at: LayoutRef },
    /// An Array element has shape fields. Array elements must be fibers,
    /// which have no shape fields.
    FactsInElement { at: LayoutRef },
    /// Duplicate layout definitions.
    StatedTwice { first: LayoutRef, again: LayoutRef },
}

/// Layout definitions whose references point only to earlier entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layouts {
    pub definitions: Vec<Layout>,
}

/// Properties derived once for each layout in a checked table.
#[derive(Clone, Debug)]
pub struct Measures {
    /// The plane count of each layout.
    pub planes: Vec<u32>,
    /// The shape-field count of each layout.
    pub facts: Vec<u64>,
    /// The start and end of each layout's byte span within an element of each
    /// plane.
    pub spans: Vec<Vec<(u32, u32)>>,
}

/// What a layout stands for, read one level at a time: a kind, a fiber, a
/// field, a scalar of a primitive category or a Range endpoint. A layout fits
/// a kind when, from the kind down, each layout has the
/// [`RepresentationForm`] of what it stands for. One layout can stand for
/// different representations at different places, so a representation is
/// paired with a layout rather than read from it: a Tuple of a Bool and an
/// Int may use one `Repeat` of `I32` for both, and only the pairing tells
/// which word is the Bool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Representation {
    Kind(KindRef),
    Fiber(FiberRef),
    Field(Field),
    Scalar(Primitive),
    /// A Range endpoint, stored as `I64` whatever the width of Int.
    Endpoint,
}

/// The structure a [`Representation`] requires of its layout, one level
/// down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepresentationForm {
    /// [`Layout::Utf8`].
    String,
    /// A Range endpoint: [`Layout::Scalar`] of `I64`.
    Endpoint,
    /// [`Layout::Scalar`] of a [`Scalar`] that stores the category.
    Scalar(Primitive),
    /// Parts in order: a [`Layout::Group`] with one part for each, or a
    /// [`Layout::Repeat`] with one copy for each whose layout fits all.
    Each(Vec<Representation>),
    /// A fixed number of identical parts: a group of that many parts or a
    /// repeat of that many copies.
    Alike(Representation, u32),
    /// [`Layout::Array`] of the fiber's layout.
    Array(FiberRef),
    /// [`Layout::Optional`] of the kind's layout.
    Optional(KindRef),
    /// Storage this contract does not yet specify; no layout fits it.
    Unknown,
}

// ===========================================================================
// Programs: source declarations
// ===========================================================================
//
// Program dependency nodes and their source names.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StateId(pub u32);

/// A Param takes its given or default value at initialization. A selected
/// recovery command may replace it between attempts at the same State version.
/// Each attempt observes an immutable binding for every Param.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParamId(pub u32);

/// The identity of a derived value. Identical computations share an identity
/// regardless of source names, including unnamed computations.
///
/// Gap: analysis determines computational identity, but its criteria are
/// unspecified here. Identity is valid within one analyzed program and remains
/// stable through successful expression registration. Independently analyzed
/// source revisions need not preserve it; queries must be resolved again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DerivedId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UpdateId(pub u32);

/// A program dependency node with a value at each version.
///
/// States and Params are identified by name. Distinct declarations retain
/// separate identities and histories even when their definitions are
/// identical. Derived values are identified by computation: bindings with
/// identical computations share one node. Unnamed derived values have the
/// same status as named ones.
///
/// Node identity is consistent across unit ports, retained values and
/// demands. Port order and type-table indices do not establish identity. A
/// node identifies a computation or declaration, with a value at each version
/// in each run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Node {
    /// State owned by the run and written by update blocks.
    State(StateId),
    /// A parameter set externally and never written by an update.
    Param(ParamId),
    /// A pure function of States, Params and other derived values. It is
    /// never assigned; once computed, its value may be bound as a unit input.
    Derived(DerivedId),
}

/// A source name, node identity and kind. Several names may refer to the same
/// derived value.
#[derive(Clone, Debug)]
pub struct Declared {
    pub node: Node,
    pub label: String,
    /// A reference into the program's table of kinds.
    pub kind: KindRef,
    /// The type the author wrote on this declaration, as written, when there
    /// is one. It is how the declaration is shown to the author. A name in
    /// it is an alias: it has no part in the kind, and a kind is never shown
    /// by a name the author did not write there.
    pub written: Option<String>,
}

/// A computation requested from a supplier.
///
/// A State's current value, initial value and next value are distinct
/// computations with distinct demand forms. A demand does not specify how the
/// runtime uses the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Demand {
    /// The current value of a derived node, Param or State.
    Value(Node),
    /// A State's initial value when a run is initialized: its declaration's
    /// initializer, which may read the current Params but no State.
    Initial(StateId),
    /// A Param's default value when none is supplied at launch. A default is
    /// closed: it reads no Param or State.
    ///
    /// A value given at launch is stored with the layout of this demand's
    /// result, so every unit reads a Param one way.
    Default(ParamId),
    /// The next value assigned to one State by an update block, computed from
    /// the current State. For a conditional update this value is defined
    /// on the selected commit arm. A runtime can prepare the unit up front;
    /// it must guard evaluation by the decision on that same snapshot.
    Next { update: UpdateId, state: StateId },
}

/// An update block and the States it writes.
///
/// An update is an atomic transition. All next values are computed from one
/// version of the States, then take effect together as the run advances to
/// the next version.
///
/// Decide: which update a run performs next when a program has several. A
/// runtime that takes them in declared order, one for each version, is
/// consistent with what is stated.
#[derive(Clone, Debug)]
pub struct Update {
    pub id: UpdateId,
    pub writes: Vec<StateId>,
    /// Absent for unconditional State writes.
    pub decision: Option<StepDecision>,
}

/// A pure, ordinary value demand whose logical Int, represented as scalar I32,
/// indexes the arms in order. The value and all proposed writes are computed
/// against the same State and Param snapshot. Only the selected arm acts.
#[derive(Clone, Debug)]
pub struct StepDecision {
    pub expression: Expression,
    pub arms: Vec<StepArm>,
}

/// An arm of the outer step match in one accepted program.
#[derive(Clone, Debug)]
pub struct StepArm {
    pub variant: String,
    pub location: WrittenRange,
    pub action: StepAction,
}

#[derive(Clone, Debug)]
pub enum StepAction {
    /// Publish the update's entire fixed write set and advance one version.
    Commit,
    /// Keep the last committed State and execute these commands in order.
    Recover(Vec<RecoveryCommand>),
}

/// Immutable authored text shared by diagnostics for one accepted source.
#[derive(Debug)]
pub struct SourceText {
    pub name: Option<std::path::PathBuf>,
    pub text: String,
}

/// A half-open byte range in the source snapshot that owns it.
#[derive(Clone, Debug)]
pub struct WrittenRange {
    pub source: std::sync::Arc<SourceText>,
    pub bytes: std::ops::Range<usize>,
}

/// A literal recovery command checked in its declaring program.
#[derive(Clone, Debug)]
pub struct RecoveryCommand {
    pub location: WrittenRange,
    pub command: RecoveryAction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecoveryAction {
    /// Replace the effective Param with the literal encoded for its kind.
    Set { param: ParamId, value: Datum },
    /// Finish execution at the last committed version.
    Exit,
}

/// Why a supplier's step decision cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionDefect {
    Kind,
    Writes,
    Arms,
    Variant { arm: usize },
    Location { arm: usize },
    Command { arm: usize, command: usize },
}

/// A document default for counting the work of an accepted update. The
/// expression has scalar Int kind and is evaluated on the update's input
/// snapshot. Its source spelling is retained for presentation.
#[derive(Clone, Debug)]
pub struct RunZones {
    pub expression: Expression,
    pub text: String,
}

/// The declarations of an analyzed source. The supplier assigns identifiers;
/// the runtime treats them as opaque and uses labels to resolve user
/// requests.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// Unique kind definitions used by declarations and registered expressions.
    pub kinds: Kinds,
    pub declared: Vec<Declared>,
    /// The document's live zones expression, when configured.
    pub zones: Option<RunZones>,
    /// Update blocks in source order, which does not prescribe execution
    /// order. All writes from one execution of a block take effect
    /// atomically.
    pub updates: Vec<Update>,
}

// ===========================================================================
// Units: compiled code descriptions
// ===========================================================================

/// One axis of an Array domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub origin: i64,
    pub extent: u64,
}

/// A value's runtime shape information: List length, Array domain, String
/// encoded length or Optional presence.
///
/// Shape describes element counts, locations or presence, independently of
/// byte size. Element size is fixed at compile time. A unit never specifies
/// an allocation's byte count; the runtime derives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeValue {
    /// Optional presence, distinct from an element count.
    Presence(bool),
    Length(u64),
    /// UTF-8 code units, independent of allocation capacity and character count.
    EncodedLength(u64),
    Domain(Vec<Axis>),
}

/// An index into a unit's shape-value table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeRef(pub u32);

/// A fixed shape value or a reference into the unit's shape table.
///
/// Shape values are separate from a value's storage planes and remain
/// associated with any retained value. An absent value has a presence field
/// but no storage.
///
/// A shape value must be produced before use. Unlike storage, which stages
/// may write sequentially, a named shape value is immutable after production
/// and has one producer and any number of consumers. Input shape values
/// accompany the bound input; each remaining shape value is determined by one
/// stage. Consumers include stages, storage capacities and results. Several
/// ports may reference the same shape value to express equal shape.
///
/// The runtime consumes a shape value when needed to provide storage, verify
/// a specialization, select an input or answer an observation. It need not
/// read shape values consumed only by compiled code. Before a runtime
/// operation uses a shape value, the value must be valid for the current
/// inputs. If unavailable, it must be obtained before that operation
/// proceeds; this dependency alone does not delay unrelated work.
///
/// An unproduced shape value is distinct from a presence value indicating
/// absence. Shape fields inside an absent Optional are inapplicable and are
/// neither produced nor consumed. For example, computing a length when
/// present and zero otherwise consumes presence in both cases, but consumes
/// length only when present. Storage reserved for an absent result remains
/// unused. Validation checks declared dependencies, independently of which
/// shape values apply during a particular run.
///
/// On an input port, `Fixed` denotes specialization. The runtime must verify
/// the bound value's shape before any stage executes. Extent changes require
/// recompilation only when the code specializes on those extents. Inputs
/// sharing a shape reference must agree; distinct shapes are never treated as
/// equal.
///
/// Gap: physical representation, memory placement, transfer to consumers and
/// notification of inapplicable shape values are unspecified.
///
/// A result whose presence is fixed as absent states a fixed empty value
/// for each shape entry inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeEntry {
    Fixed(ShapeValue),
    Runtime(ShapeRef),
}

/// The memory containing a storage region.
///
/// Each slot specifies its memory, allowing a unit to combine small host
/// values with buffers on one or more devices.
///
/// Memory names are local to a unit. Each invocation binds them to actual
/// memory on its executor. Equal names and offsets in different instances
/// can denote independent storage. Transfers and overlapping accesses use
/// the identity of the actual backing.
///
/// Decide: whether a description may identify a physical device directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Memory {
    /// Ordinary memory of the host process.
    Host,
    /// The linear memory of the Wasm instance that runs the unit.
    Linear,
    /// The memory of one compute device, numbered within the unit.
    Device(u32),
}

/// An index into a unit's storage table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot(pub u32);

/// A slot's required element capacity: the product of the counts represented
/// by these lengths and domains. An empty product denotes one element.
/// Presence is not a count and cannot contribute to capacity.
///
/// Compiled writes must fit the declared capacity. Description checks cannot
/// establish this obligation, and the runtime is not required to read shape
/// values to verify it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capacity(pub Vec<ShapeEntry>);

/// A slot's storage requirements: memory, fixed element size and element
/// capacity.
///
/// The description declares storage requirements; compiled code does not
/// request allocations. The runtime derives allocation sizes and supplies a
/// [`Region`] before the first stage that writes the slot. This operation
/// consumes exactly the shape values named by the capacity. Capacity describes
/// the complete logical slot.
#[derive(Clone, Debug)]
pub struct Need {
    pub memory: Memory,
    /// Element size in bytes.
    pub element_bytes: u32,
    /// Required alignment of the storage start, in bytes.
    pub align: u32,
    /// Capacity dependencies must be produced before the first stage that
    /// writes the slot.
    pub capacity: Capacity,
}

/// Storage assigned to a slot at run time, represented by an allocation base
/// and a byte offset. A whole allocation has offset zero.
///
/// A region satisfies the slot's alignment and covers its complete capacity.
/// Code must access only its assigned regions and may assume neither that a
/// region starts at its allocation base nor that distinct slots occupy
/// distinct allocations. Regions for distinct slots do not overlap except
/// through aliases.
///
/// Gap: the target-specific representation of a base is unspecified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region<Base> {
    pub base: Base,
    /// Bytes from the base to the start of the region.
    pub offset: u64,
}

/// A slot's role and write ownership.
#[derive(Clone, Debug)]
pub enum Storage {
    /// An input plane with declared memory, element size and capacity. The
    /// unit cannot write it.
    Input(Need),
    /// A result plane written by the unit and transferred to the runtime.
    Output(Need),
    /// A result plane sharing an unchanged input plane's storage. A whole
    /// input value returned unchanged is represented by `Selection`.
    Alias(Slot),
    /// Storage private to one execution of the unit, with no external
    /// identity.
    Scratch(Need),
}

/// A unit input identified by node, kind, layout, shape and storage.
///
/// The layout must represent the kind. The port supplies one shape value per
/// shape field in kind order and one slot per layout plane.
///
/// Binding requires identical layouts. Any layout conversion is an explicit
/// computation, never an implicit operation during binding.
#[derive(Clone, Debug)]
pub struct InputPort {
    /// The node whose value this is.
    pub node: Node,
    /// A reference into the unit's table of kinds.
    pub kind: KindRef,
    /// A reference into the unit's table of layouts.
    pub layout: LayoutRef,
    /// One entry per shape field of the kind, in the kind's order.
    pub shape: Vec<ShapeEntry>,
    /// One storage slot per layout plane. Distinct planes of one value cannot
    /// share storage.
    pub planes: Vec<Slot>,
    /// What the code assumes of the bound value's shape beyond what the port
    /// brings: each entry says that one of the port's shape fields equals a
    /// shape value that a stage determines. The runtime compares the two
    /// once it holds the determined value, before any stage that reads the
    /// input's storage, and refuses the binding if they differ. Code may
    /// then read the input on the strength of that shape without testing it.
    pub assumes: Vec<Assumed>,
}

/// One shape field of an input, by its place in the port's `shape`, and the
/// stage-determined shape value the code assumes it equals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assumed {
    pub field: u32,
    pub equals: ShapeRef,
}

/// A computed result satisfying one demand. Kind, layout, shape and storage
/// are specified as for an [`InputPort`].
#[derive(Clone, Debug)]
pub struct OutputPort {
    /// The demand this result meets.
    pub demand: Demand,
    pub kind: KindRef,
    pub layout: LayoutRef,
    pub shape: Vec<ShapeEntry>,
    pub planes: Vec<Slot>,
}

/// An input returned unchanged, including its shape, layout and storage.
/// Selection performs no computation or copying.
///
/// Without `otherwise`, the result is `first`, as when returning a State's
/// current value.
///
/// With `otherwise`, `first` must be Optional. If present, its inner value is
/// returned; otherwise the fallback input is returned. The runtime selects by
/// consuming the presence of `first`. Both alternatives must have the same
/// layout, but may have different shapes; the result retains the selected
/// shape.
///
/// An input used only as a selection fallback is required only if some
/// selection chooses it. The runtime need not hold that input while every
/// relevant Optional is present, and then leaves its port unbound.
///
/// A Bool condition instead selects the entire input in `first` when true or
/// `otherwise` when false. Both alternatives have the result's kind and
/// layout, and either input may be left unbound when used only as an
/// unchosen arm. This form is a standalone selection unit with no stages or
/// unrelated inputs.
/// The condition is one bound Bool in an I32 scalar plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The demand this result meets.
    pub demand: Demand,
    /// A reference into the unit's table of kinds.
    pub kind: KindRef,
    /// A Bool selector input, if this is a choice between whole inputs.
    pub condition: Option<u32>,
    /// The input selected unconditionally, when present, or on true.
    pub first: u32,
    /// The fallback selected when `first` is absent or the condition is false.
    pub otherwise: Option<u32>,
}

/// A compiled entry point. Each invocation is one launch. A stage is the sole
/// execution boundary in this contract: the runtime launches it, and it runs
/// to completion without calling the runtime.
///
/// Before launch, the runtime supplies consumed values and writable storage.
/// The stage produces storage contents and shape values. Runtime actions,
/// including storage provision and any associated waiting, occur between
/// stages.
///
/// Launching consecutive stages need not require additional runtime work.
/// A slot's logical capacity becomes available before it is first written.
/// Each invocation must have its valid reads, writable regions and shape
/// values. Transfers and overlapping physical accesses preserve stage order.
/// Computations that fit in one launch may, but need not, form one stage.
///
/// A stage consumes only values produced by bound inputs or earlier stages.
/// This rule applies equally to storage contents and shape values.
///
/// A result's shape may depend on previously computed data, but never on its
/// own contents. A stage writing part of a result consumes the shape values
/// governing that part and cannot also determine them. Shape determination
/// precedes filling in a later stage.
///
/// For fixed code, a stage's results depend only on what it consumes, all of
/// which its description declares. Storage whose previous contents affect
/// the result must appear among the stage's reads. A runtime may reuse a
/// shape value produced from unchanged consumed values without
/// waiting for it to be produced again. Other writes remain required; the
/// entire stage may be omitted only when all its outputs are already
/// available and valid. Change detection is a runtime implementation choice.
/// Treating every write as a change is sound.
///
/// The stage list specifies a valid execution order. The runtime may reorder
/// or overlap stages only if each receives the storage contents and shape
/// values that list order would provide.
///
/// A stage reports no failure. Cartan is total: compiled code completes and
/// represents every computed outcome as an ordinary value. Early termination
/// is limited to runtime-detected conditions, such as storage shortage or
/// cancellation, and occurs between stages.
///
/// A stage may perform any amount of work, including several updates,
/// provided it requires no runtime intervention. The location of repetition
/// is unspecified.
///
/// Each slot is passed as a [`Region`].
///
/// A unit supplies either compiled target code or explicit native host code.
/// Gap: mixing host and compiled stages within one unit is unspecified.
///
/// A stage is launched once, or over an extent: a domain or a length that
/// the runtime holds before the launch. A stage with an extent computes each
/// site of it independently: at one site it reads nothing the stage writes at
/// another, and so lists no slot among both its reads and its writes. A
/// target may therefore visit the sites in any order or all at once. When
/// the extent counts no sites the stage is not launched. An
/// extent that is not fixed is among the stage's `uses`, so the code finds
/// it in its frame.
///
/// A runtime that submits stages without waiting keeps the contents of a
/// region until every submitted stage that reads or writes it has completed.
///
/// Slots and shape values are passed through a [`Frame`]. [`Code::Wasm`],
/// [`Code::Metal`] and [`Code::Cuda`] state how a stage is called and how its
/// extent is visited.
#[derive(Clone, Debug, Default)]
pub struct Stage {
    /// The stage's entry-point name.
    pub entry: String,
    /// Storage this stage reads.
    pub reads: Vec<Slot>,
    /// Storage this stage writes.
    pub writes: Vec<Slot>,
    /// Consumed shape values. These declare dependencies without requiring a
    /// machine load or, by themselves, a runtime read.
    pub uses: Vec<ShapeRef>,
    /// Shape values this stage produces.
    pub determines: Vec<ShapeRef>,
    /// What the stage is launched over: a domain or a length. `None` is one
    /// launch with no sites, as for a stage that only determines shape values.
    /// A shape value named here is also among `uses`.
    pub extent: Option<ShapeEntry>,
    /// A second entry point for this stage, which a runtime may launch in
    /// place of `entry` for a frame that passes all its tests.
    pub fast: Option<FastEntry>,
}

/// A second entry point of a stage, with the same frame and calling
/// convention. Where every test holds of a launch's frame words, it computes
/// the same values as the stage's own entry, typically without the general
/// paths that entry keeps for rare frames. The stage's own entry remains
/// correct for every frame.
///
/// Its name is no stage's entry, and stages naming the same fast entry
/// share their own entry: a name means one function in one role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FastEntry {
    pub entry: String,
    pub tests: Vec<FrameTest>,
}

/// One word of a stage's [`Frame`], or a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameValue {
    Word(u32),
    Constant(u64),
}

/// A condition on the words of one launch's frame. An origin is read as a
/// signed 64-bit value and an extent as an unsigned one. A test that reads a
/// word outside the frame fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameTest {
    /// The two values have the same bits.
    Equal(FrameValue, FrameValue),
    /// The extent is zero, or every coordinate from `origin + least` through
    /// `origin + extent - 1 + greatest` is a signed 32-bit integer.
    IntSpan {
        origin: FrameValue,
        extent: FrameValue,
        least: i32,
        greatest: i32,
    },
    /// The exact product of the extents is at most `most`. A zero extent
    /// makes the product zero whatever the others are.
    Product { extents: Vec<FrameValue>, most: u64 },
}

/// A compiled computation's runtime description.
///
/// A unit defines a shared namespace for storage, shape values, kinds and
/// layouts, and maps results to demands. Execution occurs at its stages.
/// Within and between units, every consumed value must first be produced by a
/// stage or supplied through a bound input.
///
/// Results depend only on inputs. A unit supplies values at requested sites
/// of indexed values. Inputs and results reside in memory, but may share
/// existing storage; see `Storage::Alias`.
///
/// A value's domain is distinct from the sites requested for one execution
/// and from those currently covered by storage. A port's domain always
/// denotes the value's domain.
///
/// Gap: partial-domain profiles.
///
/// Scalar results, Array fills, multi-stage updates and fused kernels use the
/// same description, differing only in ports, slots and stages. Update and
/// observation demands likewise request ordinary computations over named
/// values. The runtime determines whether results become the next State;
/// computing a State's value does not itself write the State.
#[derive(Clone, Debug, Default)]
pub struct Unit {
    /// Unique kind definitions used by ports.
    pub kinds: Kinds,
    /// Unique layout definitions used by ports.
    pub layouts: Layouts,
    pub inputs: Vec<InputPort>,
    /// Results the unit computes.
    pub outputs: Vec<OutputPort>,
    /// Inputs returned unchanged as results.
    pub selected: Vec<Selection>,
    pub storage: Vec<Storage>,
    /// Unique declarations of shape values not fixed at compile time.
    pub shape_fields: Vec<ShapeField>,
    /// Stages in a valid execution order.
    pub stages: Vec<Stage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Wasm,
    Metal,
    Cuda,
}

/// A stage's launch arguments as a sequence of words: regions followed by
/// shape values. [`Stage::frame`] derives this sequence for both supplier
/// and runtime.
///
/// Words appear in read-slot order, write-slot order, consumed-shape order
/// and produced-shape order. Each slot occupies one word locating its region.
/// Presence occupies one word, either 0 or 1; length occupies one word; a
/// domain occupies two words per axis, origin followed by extent.
///
/// The runtime initializes region words and consumed shape values before
/// launch. The stage writes the shape values it determines. Words for
/// inapplicable slots or shape fields within an absent Optional are zero, and
/// code must not read through them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Slots in frame order. Entry `i` locates its region at word `i`.
    pub slots: Vec<Slot>,
    /// Shape references and their starting word indices, in frame order.
    pub shapes: Vec<(ShapeRef, u32)>,
    /// The frame's word count.
    pub words: u32,
}

/// The most words a CUDA kernel takes by value as its frame: with the
/// arena pointer, its parameters stay within the 4 KiB every CUDA device
/// accepts.
pub const CUDA_VALUE_FRAME_WORDS: u32 = 511;

/// An earlier text operation in a native artifact. Shared operations are stated
/// once; references never expand them into copied trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextRef(pub u32);

/// A scalar constant with its execution width retained. Formatting these bits
/// does not evaluate an authored numerical expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextScalar {
    Bool(bool),
    Int(i32),
    /// IEEE 754 binary32 bits, including signed zero and nonfinite values.
    Real32(u32),
    /// IEEE 754 binary64 bits.
    Real64(u64),
}

/// The decimal notation requested by a text operation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextNotation {
    #[default]
    Auto,
    Fixed,
    Scientific,
    Engineering,
}

/// Validated scalar formatting options. Precision is zero through seventeen
/// digits after the decimal point, retaining trailing zeros. A Bool admits
/// only the default options and is written `true` or `false`.
///
/// Auto without precision uses exact integer text or shortest-round-trip text
/// at the Real's actual width, retaining `.0` for an integral Real without an
/// exponent. Negative zero retains its sign. Nonfinite Reals use `nan`, `inf`
/// and `-inf`, independently of options.
///
/// With precision, Auto uses Fixed for zero or magnitude in [1e-4, 1e6), and
/// Scientific otherwise. Scientific has a mantissa magnitude in [1, 10),
/// Engineering in [1, 1000) and an exponent divisible by three. Zero has a
/// zero mantissa (with its sign retained) and exponent zero. Rounding carry
/// renormalizes both. Fixed without precision uses four decimal places;
/// Scientific/Engineering without precision use three mantissa decimal places.
/// In these explicitly selected forms without precision, trailing zeros trim
/// to one decimal place. Exponents have no redundant leading zero or plus sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextFormat {
    pub notation: TextNotation,
    pub digits: Option<u8>,
}

/// A pure native text operation. Operands refer only to earlier operations.
/// A runtime measures concatenations with checked sums over the shared graph;
/// filling may visit a reference repeatedly without materializing intermediates.
/// Empty subtrees require no repeated traversal. No operation allocates output,
/// fetches dependencies or evaluates numerical arithmetic from a source program.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TextOp {
    Literal(String),
    Concat(Vec<TextRef>),
    Format {
        value: TextScalar,
        format: TextFormat,
    },
    /// Format the scalar in a checked input slot. Measure and Fill reuse
    /// the same captured bits, with one read per input for the execution.
    FormatInput {
        slot: Slot,
        format: TextFormat,
    },
}

/// A native text stage, aligned by index with a unit's stage list. Every stage
/// runs once with no dispatch extent or implicit inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostStage {
    /// Measure UTF-8 code units and produce one encoded-length shape value.
    Measure { text: TextRef, output: ShapeRef },
    /// Fill exactly the encoded length in the declared Host output slot.
    /// A fixed length is permitted only for a Literal and equals its UTF-8
    /// byte length. Other operations use a measured length produced earlier.
    Fill {
        text: TextRef,
        output: Slot,
        length: ShapeEntry,
    },
    /// Compare two bound UTF-8 String planes by their exact bytes. Write one
    /// Bool encoded as little-endian I32 in the session's numerical memory.
    /// The operands may name the same input. This stage is supplied alone.
    CompareUtf8 {
        inputs: [Slot; 2],
        lengths: [ShapeRef; 2],
        output: Slot,
        unequal: bool,
    },
    /// Look up an exact String key in strictly byte-ordered, unique entries.
    /// The unit reads one UTF-8 input and writes an I32 Int in numerical
    /// memory. Missing keys write zero. This stage is supplied alone.
    LookupInt {
        key: Slot,
        length: ShapeRef,
        output: Slot,
        entries: Vec<(String, i32)>,
    },
}

/// A native artifact implementing a text computation. Several logical
/// operations and stages may belong to one unit, sharing this one text table.
/// The runtime uses its ordinary unit cache, value ownership and publication.
/// Outputs satisfy distinct Derived value demands; one computation identity
/// cannot have two result ports. Distinct demands may share unchanged result
/// storage and shape. String Params and States are outside this artifact contract.
///
/// Encoded-length overflow is Runtime-detected storage shortage ([`Stop::Shortage`]);
/// no fill or result publication follows it.
/// Counting and writing use the same formatting semantics, with checked sizes
/// and bounded output. Temporary text cannot bypass Runtime storage accounting.
/// Comparison reads bound String inputs. Formatting can read bound scalar inputs.
#[derive(Clone, Debug, Default)]
pub struct HostCode {
    pub text: Vec<TextOp>,
    pub stages: Vec<HostStage>,
}

/// A malformed native artifact, rejected before executing any stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostDefect {
    TextReference { at: TextRef, names: TextRef },
    Format { at: TextRef },
    Inputs,
    StageCount,
    Stage { index: u32 },
    Storage { slot: Slot },
    Output { index: u32 },
}

/// Target code as text or bytes, prepared and loaded on the runtime side.
///
/// The native 32-bit mathematical functions are `exp` (the exponential),
/// `log` (the natural logarithm), and `sin` and `cos` (angles in radians).
/// Arguments and results are IEEE 754 binary32 values. These functions do
/// not trap and have no observable side effects. Their exceptional results
/// are required on every target:
///
/// | Function | Argument | Result |
/// | --- | --- | --- |
/// | All four | NaN | NaN; sign and payload unspecified |
/// | `exp` | Either signed zero | Exactly 1 |
/// | `exp` | Positive infinity | Positive infinity |
/// | `exp` | Negative infinity | Positive zero |
/// | `log` | Either signed zero | Negative infinity |
/// | `log` | Positive infinity | Positive infinity |
/// | `log` | Negative normal value or negative infinity | NaN |
/// | `sin` | Either signed zero | The same signed zero |
/// | `cos` | Either signed zero | Exactly 1 |
/// | `sin`, `cos` | Either infinity | NaN |
///
/// For a subnormal argument, `exp` and `cos` give exactly 1, and `sin`
/// preserves the argument bits. Metal's subnormal-input exception makes
/// `log` of either sign of subnormal give negative infinity. Without that
/// exception, a WebAssembly binding gives a finite logarithm for a positive
/// subnormal and NaN for a negative one.
///
/// Otherwise accuracy is the target implementation's own, with no uniform
/// error bound. Underflow and subnormal results are target dependent.
/// No additional agreement is required across runs, machines, versions or
/// targets.
///
/// Each binding is selected once for a run and must be pure: the same
/// argument bits produce the same result bits every time within that run.
/// Reusing computed values and remeasuring shapes depend on this obligation.
/// A platform whose
/// implementation cannot meet it does not conform.
pub enum Code {
    /// Native text operations implemented by the runtime. Stages correspond by
    /// index to the unit stages; entry names are descriptive only. All storage
    /// is Runtime-provided Host memory. Preparation validates the artifact
    /// against the checked unit through [`HostCode::check`].
    Host(HostCode),
    /// A binary WebAssembly module.
    ///
    /// The module imports `env.memory`, a linear memory owned and grown by
    /// the runtime. Its only other permitted imports are the functions
    /// `exp_f32`, `log_f32`, `sin_f32` and `cos_f32` from module `cartan.math`,
    /// with the mathematical meanings stated above. Each has exactly the
    /// signature `(f32) -> f32`. Any subset may appear, in any import order,
    /// including relative to memory. Preparation rejects an unknown import
    /// or a mismatching signature as invalid code, before any stage runs.
    ///
    /// The module has no start function. It may define functions it does
    /// not export. All unit slots use `Memory::Linear`.
    ///
    /// In the present convention, mutable run state that survives a call
    /// lives only in the imported memory. The module defines no memory and
    /// has no `memory.grow` instruction, in any function and whatever its
    /// operand. It keeps no other state in its instance that the runtime
    /// cannot both preserve and account for: no table of its own that it
    /// grows or changes, no mutable global, no `data.drop` or `elem.drop` of
    /// a segment it keeps, and no WebAssembly GC. An immutable binding could
    /// reach mutable GC storage, and a GC allocation is storage no account
    /// prices, so the module has no struct or array type and no instruction
    /// that GC adds, whether used or not: none in a type nothing refers to,
    /// in a function nothing calls, or in any constant expression, such as
    /// an initializer or an expression of a segment the module keeps.
    /// Immutable globals, function references, recursive type groups that
    /// hold only function types, and passive data the module does not drop,
    /// which `memory.init` may copy into memory, are allowed.
    ///
    /// Preparation first validates the module under the WebAssembly features
    /// the target supports, refusing an invalid one as malformed, and then
    /// checks this convention, before compiling or instantiating the module
    /// or issuing any launch. GC counts as supported for validation even
    /// where the engine could not run it, so that every engine refuses a
    /// module that uses it for the same reason.
    ///
    /// Each stage is exported under its entry-point name as a function taking
    /// one 32-bit integer and returning nothing. The argument is the byte
    /// offset of its [`Frame`] in linear memory. Frame words are 64-bit
    /// little-endian values; each region word is the region's byte offset in
    /// that memory. A region may lie at offset zero: code learns which slots
    /// apply from shape values, never by testing a region word.
    ///
    /// A stage with an extent is still one call: the function itself visits
    /// every site of the extent.
    Wasm(Vec<u8>),
    /// Metal Shading Language source, compiled by the runtime with fast
    /// math disabled, so that each operation is done as written. Its native
    /// `exp`, `log`, `sin` and `cos` follow the mathematical meanings and
    /// within-run purity obligation stated above; disabling fast math does
    /// not establish an accuracy bound for them.
    ///
    /// Each stage is a kernel function named by its entry point. Its
    /// arguments are buffers: buffer 0 holds the stage's [`Frame`] as 64-bit
    /// little-endian words, and buffer `1 + k` is the memory
    /// `Memory::Device(k)`. Each region word is the region's byte offset in
    /// its memory's buffer. All unit slots use `Memory::Device`. The frame
    /// is private to its launch until the launch completes, and the kernel
    /// may write it.
    ///
    /// A stage with an extent is dispatched over a grid with one thread for
    /// each site. A thread's position along the grid's first dimension is its
    /// site's offset from the origin on the last axis; the second dimension
    /// is the axis before that, and the third is the row-major ordinal over all remaining leading axes. A thread
    /// whose position lies outside the extent does nothing, so a runtime may
    /// round the grid up. A stage with no extent is dispatched with one
    /// thread. How threads are grouped is the runtime's choice, and a kernel
    /// does not depend on it.
    ///
    /// A stage that determines shape values writes them into its frame, where
    /// the runtime reads them once the stage has completed. Scalars are those
    /// Metal has, so no 64-bit Real is stored.
    ///
    /// The physical grid uses the checked site counts from
    /// [`ShapeValue::launch_dimensions`].
    ///
    /// Gap: a shape value determined on a device reaches a later stage on
    /// that device only through the host, which waits for it and writes it
    /// into the later frame. A determined shape value that a later frame
    /// could refer to in place would remove that wait.
    Metal(String),
    /// CUDA C++ source, in an initial profile. Each stage exports one
    /// C-linkage kernel under its exact entry name within the prepared unit,
    /// and so does its fast entry. A kernel returns void and takes two
    /// parameters in order: its [`Frame`] of little-endian 64-bit words, then
    /// a 64-bit device pointer to the byte arena for the unit-local memory
    /// `Memory::Device(0)`. Where [`Stage::cuda_frame_by_value`] holds,
    /// its kernels take the frame by value: a structure of exactly the
    /// frame's words, or of one zero word for an empty frame, as the
    /// launch's own parameter. Otherwise they take a 64-bit device pointer
    /// to a launch-private, writable, eight-byte-aligned copy of it. Every
    /// storage slot belongs to the arena's memory. Region words are unsigned
    /// byte offsets from the arena base to the assigned region. A live
    /// region may start at zero. Shape values establish which slots apply,
    /// and code may only access applicable regions.
    ///
    /// When executed, a stage with no extent runs once with exactly one
    /// thread, including scalar setup, measurement and reductions over empty
    /// inputs. Only such a stage may determine shapes. Its thread writes the
    /// determined frame words for consumption after completion. The supplier
    /// refuses a stage with both an extent and a nonempty `determines` list.
    /// A stage with an empty extent has no launch. A result satisfied solely
    /// by selecting or aliasing existing storage requires no kernel or
    /// allocation of its own.
    ///
    /// A stage visits a nonempty extent in full in one launch. Its extent is
    /// a length or a positive-rank domain.
    /// The logical grid follows [`ShapeValue::launch_dimensions`]: x is the
    /// last axis, y the preceding axis, and z spans the remaining axes in
    /// row-major order. Each site executes exactly once. Different sites
    /// write disjoint bytes. Unused block and grid dimensions are one.
    /// Any legal positive physical dimensions on the active axes must cover
    /// the assigned sites, including a grid smaller than the extent and
    /// padding outside it. Domain origins are signed 64-bit values. Extents
    /// and site offsets are unsigned 64-bit values.
    ///
    /// The frame, its arena backing, input, output and scratch regions, and
    /// the prepared module remain valid through completion of every
    /// submitted use. Rejecting a candidate or requesting cancellation does
    /// not retire its in-flight uses.
    ///
    /// Preparation preserves supplied scalar widths and written operations.
    /// Binary32 and binary64 primitive arithmetic use nearest-even rounding,
    /// preserve signed zero, infinities and gradual underflow, and perform
    /// multiplies and adds separately as written. Division and square root
    /// are correctly rounded. Each supported native mathematical function
    /// meets the exceptional-result and within-run purity rules stated
    /// above at the width of its argument and result. For CUDA, the
    /// logarithm of a positive subnormal is finite and the logarithm of a
    /// negative subnormal is NaN.
    ///
    /// Binary64 primitive operations and binary64 native mathematical
    /// functions are separate capabilities, and the functions may be
    /// unsupported where the primitives are supported. An operation or a
    /// scalar width that a supplied unit requires and the profile does not
    /// support is refused during supply or preparation, before any stage of
    /// that unit runs. Nothing is narrowed, and no other target is
    /// substituted.
    ///
    /// Gap: bindings for regions outside the single arena.
    Cuda(String),
}

/// A port index within a unit's inputs, computed outputs or selections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortRef {
    Input(u32),
    Output(u32),
    Selected(u32),
}

/// A structural defect in a unit description.
///
/// Defects are errors in the code generator's description, not errors in the
/// source program or runtime outcomes. The supplier detects them when
/// checking a description before passing it to the runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    UnknownSlot(Slot),
    UnknownShapeField(ShapeRef),
    /// A consumed shape value, or one required by writable storage capacity,
    /// has no earlier producer. A stage cannot determine a shape value that
    /// governs the result it is filling.
    ShapeNotYetKnown {
        stage: u32,
        field: ShapeRef,
    },
    /// A shape value has more than one producer: two stages, or a stage and
    /// an input.
    ShapeProducedTwice(ShapeRef),
    /// A stage omits a required shape dependency of a plane it reads or
    /// writes.
    GoverningShapeUnused {
        stage: u32,
        field: ShapeRef,
    },
    /// A shape value of a result has no producer.
    ResultShapeUnknown(ShapeRef),
    /// An input port names a slot that is not `Storage::Input`.
    InputPlaneNotInput(Slot),
    /// An output port names a slot that is neither `Output` nor `Alias`.
    OutputPlaneNotResult(Slot),
    /// An alias must refer to an input slot.
    AliasOfNonInput(Slot),
    /// A stage's extent is neither a domain nor a length.
    ExtentNotACount(u32),
    /// A stage is launched over a shape value it does not list among its
    /// uses, so its code could not find the extent in its frame.
    ExtentUnused(u32),
    /// The stage's frame cannot be indexed and counted in u32 words.
    FrameTooLarge(u32),
    /// A stage's fast entry is unnamed, is some stage's entry, is also the
    /// fast entry of a stage with another entry, or tests a word outside the
    /// stage's frame.
    FastEntry(u32),
    /// A stage with an extent lists a slot among both its reads and its
    /// writes, so one site could read what the stage writes at another.
    ReadsWhatItWrites {
        stage: u32,
        slot: Slot,
    },
    /// An input assumes a shape that is not one of its shape fields, is not
    /// of that field's sort, or is not determined by a stage.
    AssumedShapeUnknown {
        input: u32,
        equals: ShapeRef,
    },
    /// A stage writes a slot it does not own.
    WritesShared {
        stage: u32,
        slot: Slot,
    },
    /// The unit's table of kinds is not well formed.
    Kind(KindDefect),
    /// The unit's table of layouts is not well formed.
    Layout(LayoutDefect),
    /// A port refers to a kind that is not in the unit's table.
    UnknownKind(PortRef),
    /// A port refers to a layout that is not in the unit's table.
    UnknownLayout(PortRef),
    /// A port's layout, shape fields or plane count does not match its kind.
    /// This includes shape values of the wrong category.
    KindMismatch(PortRef),
    /// A selection names an input the unit does not have.
    UnknownInput(PortRef),
    /// A capacity uses presence, which is not an element count.
    CapacityNotACount(Slot),
    /// Two planes of one value are given the same storage.
    PlaneRepeated {
        port: PortRef,
        plane: Plane,
    },
    /// A plane's layout exceeds its storage element size.
    OutsideElement {
        port: PortRef,
        plane: Plane,
    },
    /// Parts governed by different shape values share one plane. A plane's
    /// elements must share a domain and presence.
    PlaneSharedAcrossParts {
        port: PortRef,
        plane: Plane,
    },
}

/// A port kind containing a fiber whose storage representation is
/// unspecified.
///
/// The kind is valid, so this is an unsupported capability rather than a
/// defect in the description. Checking stops at the first unsupported port;
/// the remaining description is not checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// The port with an unsupported kind.
    pub port: PortRef,
}

/// The reason [`Unit::check`] rejected a description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The description is not well formed.
    Defect(Defect),
    /// The description uses an unsupported representation.
    Unsupported(Unsupported),
}

/// A unit description validated by [`Unit::check`]. The private fields ensure
/// that construction requires these checks.
///
/// Kind and layout tables are well formed and contain unique definitions. All
/// referenced slots and shape fields exist. Each port has a supported kind, a
/// compatible layout, one shape value per shape field and one slot per plane.
/// Selections use compatible input kinds with identical layouts.
///
/// Each value's planes use distinct storage, and each plane fits within its
/// storage element size. Capacities contain no presence fields. Stages cannot
/// write inputs or aliases; aliases reference inputs.
///
/// Shape values have at most one producer and are consumed only after that
/// producer. A stage writing part of a result declares the shape values
/// governing that part. Capacity dependencies precede the first write to
/// their storage. Every result shape field has a producer unless it belongs
/// to a part fixed as absent.
///
/// Validation alone does not establish readiness to execute. It does not
/// verify that every result is written, that every storage read follows a write,
/// that writes fit declared capacity, that alignments are usable, or that
/// code follows its description. It establishes declared ordering, not
/// runtime location or completion of shape production.
///
/// Decide: the trust required for externally supplied code is unresolved.
/// This contract does not confine code to its declared storage.
#[derive(Clone, Debug)]
pub struct Checked {
    unit: Unit,
    governs: Vec<Vec<ShapeRef>>,
}

/// The unique producer of a shape value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Producer {
    /// The input supplying this shape value. If several inputs share the
    /// reference, this identifies the first.
    Input(u32),
    /// This stage determines it.
    Stage(u32),
}

/// A declared consumer of a shape value. A shape value may have any number of
/// consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consumer {
    /// This stage uses it.
    Stage(u32),
    /// Storage whose capacity requires the runtime to consume this shape
    /// value.
    Capacity(Slot),
    /// This computed result has it.
    Result(u32),
    /// A selection whose choice depends on this shape value.
    Selection(u32),
    /// This stage is launched over it.
    Extent(u32),
    /// This input's shape is checked against it at binding.
    Input(u32),
}

// ===========================================================================
// Sites: a unit's computation, one site at a time
// ===========================================================================

/// A whole unit restated as functions of one site, for an executor that
/// supplies its own traversal of each domain.
///
/// The description is emitted together with its unit and is valid only
/// with that unit: it refers to the unit's ports and shape values by their
/// places in it. [`EmittedSites`] holds the two together once they have
/// been checked against each other. A description is never paired with a
/// unit obtained by another call, even for the same demands.
///
/// It states the same computation as the unit, for one evaluation:
/// evaluating its maps in order, each at every site of its domain, gives
/// every output of the unit the value the unit's own stages give it, with
/// the same bits on the same target. The unit has no other result. This is
/// the supplier's promise; a check of the description cannot establish it.
///
/// A unit has such a description only if nothing it needs waits on a stage:
/// every domain a map covers or reads is fixed or supplied by an input, the
/// unit assumes no shape a stage determines, and it returns no input
/// unchanged. A shape value is supplied by an input when its producer is
/// [`Producer::Input`].
///
/// One evaluation says nothing about a sequence of them. The maps are one
/// update only when the outputs are the next values of exactly the States
/// one update writes, and every input is a Param or a State. An input whose
/// node is derived changes whenever what it derives from does, and a State
/// the same update writes but the unit does not compute would be left
/// behind.
///
/// It says nothing about storage. A field is named by a port or declared as
/// scratch, and a scalar within an element by its leaf, never by a plane, an
/// offset or a region. An executor may hold a field in any arrangement.
///
/// Gap: a site's own coordinates as operands.
///
/// Gap: results that are not Arrays, and Arrays with an open axis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sites {
    /// Every Array a map reads or writes. No port appears twice.
    pub fields: Vec<SiteField>,
    /// Maps in evaluation order.
    pub maps: Vec<SiteMap>,
    /// Shape values the tests read, each fixed or supplied by an input. In
    /// order they make the words of the tests' frame, as a [`Frame`] holds
    /// shape values: one word for a presence or a length, and an origin and
    /// an extent for each axis of a domain, in axis order. A fixed value
    /// contributes the words of its own value.
    pub uses: Vec<ShapeEntry>,
    /// What the functions assume of the bound shapes, read from the words
    /// `uses` makes. Every test holds, or the description does not apply and
    /// the unit runs by its stages.
    pub tests: Vec<FrameTest>,
}

/// An Array that site maps read or write.
///
/// A field's element is a fiber in a layout, and its domain is a shape
/// entry. For an input or an output, these are its port's Array element,
/// the part of the port's [`Layout::Array`], and the port's one shape
/// entry. Two fields have the same domain when their entries are equal: the
/// same shape value, or equal fixed values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteField {
    /// An input of the unit, by its place in the unit's inputs. No map
    /// writes it.
    Input(u32),
    /// A computed result of the unit, by its place in the unit's outputs.
    /// Exactly one result writes each of its leaves.
    Output(u32),
    /// An Array that exists only during one evaluation. Its element is the
    /// fiber given, in the layout given. It has the domain and the axis
    /// forms of the earlier field named by its place. Exactly one result
    /// writes each of its leaves.
    Scratch {
        element: FiberRef,
        layout: LayoutRef,
        domain: u32,
    },
}

/// One scalar of an element: its place among the scalars of the element's
/// fiber in kind order, the order in which a layout that fits the fiber
/// holds them. A Sum's tag comes first, then the scalars of each payload in
/// declared order. A leaf has the primitive its place gives it, stored as
/// the scalar the element's layout gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Leaf(pub u32);

/// One argument of a site function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// A leaf of a field's element at a fixed offset from the site, one
    /// offset for each axis. The field is an input, or a scratch or output
    /// field whose leaf an earlier map writes.
    ///
    /// The site has a coordinate on each axis of the domain its map covers.
    /// The read is at that coordinate plus the offset, as integers with no
    /// width, located in the domain of the field read by that field's own
    /// origin, extent and axis form. On a periodic axis the coordinate
    /// wraps, unless the axis has no extent, where the read misses. On a
    /// closed axis a coordinate outside the domain misses. A read that
    /// misses yields the value of the leaf's type with the bits of `miss`
    /// and reads nothing from the field. `None` states that under the tests
    /// no evaluated read misses. A map over an empty domain evaluates no
    /// read.
    Read {
        field: u32,
        leaf: Leaf,
        offset: Vec<i64>,
        miss: Option<u64>,
    },
    /// A leaf of an input whose kind is a fiber: the same value at every
    /// site.
    Scalar { input: u32, leaf: Leaf },
}

/// One result of a site function: the leaf of a field's element at the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteResult {
    pub field: u32,
    pub leaf: Leaf,
}

/// A function evaluated once at each site of one field's domain.
///
/// The function is pure: its results depend only on its operands, and
/// evaluations at different sites are independent and may run in any order
/// or together. It reads none of its own results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteMap {
    /// The function's name in the code. It is not empty, and no two maps,
    /// and no map and stage of the unit, share a name.
    pub entry: String,
    /// The field whose domain the map covers. Every result is a leaf of a
    /// scratch or output field with that domain.
    pub over: u32,
    /// Arguments in the function's parameter order.
    pub operands: Vec<Operand>,
    /// Results in the function's result order.
    pub results: Vec<SiteResult>,
}

/// Why [`EmittedSites::try_new`] refused a description.
///
/// The check reports the first defect it finds, in the order of these
/// variants, except that it takes each field in turn from `Field` to
/// `Unresolved`, and each map in turn from `Entry` to `Result`, before the
/// next. Within a variant it takes inputs, fields, entries of `uses`,
/// tests, operands, results and leaves in order. Fields, maps, operands and
/// results are named by their places in the description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteDefect {
    /// The site code is for another target than the unit's code, or the
    /// unit's code is host code, which has no site description.
    Target,
    /// The unit returns an input unchanged: it has a selection.
    Selected,
    /// The unit assumes of this input a shape that a stage determines.
    Assumes { input: u32 },
    /// A field names an input or output the unit does not have, or one
    /// whose kind is not an Array with closed and periodic axes only, or
    /// one whose element has more leaves than a [`Leaf`] can number.
    Field(u32),
    /// A field names the same input or output as an earlier field.
    Repeated(u32),
    /// A scratch field's `domain` is not the place of an earlier field, its
    /// `element` is not a fiber of the unit's kinds, its `layout` does not
    /// fit that fiber, or the fiber has more leaves than a [`Leaf`] can
    /// number.
    Scratch(u32),
    /// A field's domain is neither fixed nor supplied by an input.
    Unresolved(u32),
    /// An output of the unit is named by no field.
    Outputs,
    /// An entry of `uses` names no shape value of the unit, or one that no
    /// input supplies.
    Use(u32),
    /// A test reads a word beyond the frame that `uses` makes.
    Test(u32),
    /// A map's entry is empty, is the entry of an earlier map, or is the
    /// entry or fast entry of a stage of the unit.
    Entry { map: u32 },
    /// A map covers no field of the description; an operand or result
    /// names a field or input that does not exist, or a leaf its element
    /// does not have; or a scalar operand names an input whose kind is not
    /// a fiber.
    Unknown { map: u32 },
    /// A read's offset has another length than the rank of the field it
    /// reads, or that rank differs from the rank of the field the map
    /// covers.
    Rank { map: u32, operand: u32 },
    /// A read's miss is not a value of its leaf: it has a bit set above the
    /// leaf's stored width, or the leaf is a Bool and the miss is neither 0
    /// nor 1, or the leaf is a Sum's tag and the miss is not the position of
    /// one of its variants.
    Miss { map: u32, operand: u32 },
    /// A read names a leaf of a scratch or output field that no result of
    /// an earlier map yields. A map's own results do not count.
    ReadsUnwritten { map: u32, operand: u32 },
    /// A result's field is an input, or does not have the domain of the
    /// field the map covers.
    Result { map: u32, result: u32 },
    /// A leaf of an output or scratch field is yielded by no result of any
    /// map, or by more than one, counting every result of every map.
    Written { field: u32, leaf: Leaf },
}

/// Code for the functions of a [`Sites`] description, one for each map,
/// under its entry name.
///
/// Each function takes one scalar for each operand, by value and in order,
/// and yields one scalar for each result, in order. A scalar has the type
/// its leaf's layout gives it: a 32-bit or 64-bit integer, or a binary32 or
/// binary64 real. A function yields every result whenever it returns, reads
/// no result, and does nothing else that can be observed. On operands the
/// tests admit it always returns.
///
/// Its arithmetic has the numerical rules [`Code`] states for the same
/// target, and results are equal bit for bit to the unit's within one
/// target, one width and one binding of the native mathematical functions.
///
/// Besides the functions, the code defines only names that begin with one
/// of the entry names.
///
/// An executor compares each function's name, parameters and results with
/// the description when it prepares the code, and refuses a mismatch before
/// anything runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteCode {
    /// A module that exports each function, with scalar parameters and one
    /// return value for each result. It has no start function, no memory
    /// and no mutable global. Its only imports are the mathematical
    /// functions [`Code::Wasm`] admits.
    ///
    /// Gap: a lane-wise form of the same function.
    Wasm(Vec<u8>),
    /// Source that defines each function as an ordinary function returning
    /// nothing. The operands are followed by one reference for each result,
    /// to storage of the calling thread.
    Metal(String),
    /// Source that defines each function as a device function returning
    /// nothing. The operands are followed by one pointer for each result;
    /// the pointers are distinct and writable by the calling thread. The
    /// code uses nothing that identifies a thread, a block or a launch, and
    /// no atomic or barrier operation.
    Cuda(String),
}

// ===========================================================================
// Supply: compiler services for the runtime
// ===========================================================================

/// A checked unit description and the target code it describes.
pub struct Emitted {
    pub unit: Checked,
    pub code: Code,
}

/// A unit and the same computation restated one site at a time, emitted
/// together and checked against each other.
///
/// It is made only by [`EmittedSites::try_new`], which takes the three
/// parts, checks the description against that unit and the site code's
/// target against the unit's code, and keeps them, or refuses the
/// description and hands the unit back in a [`SiteRefusal`];
/// [`EmittedSites::new`] calls it and drops the unit on a refusal. Its parts
/// are read, or taken out together by [`EmittedSites::into_parts`], and
/// never replaced. Only `try_new` puts parts together, so a checked
/// description cannot come to accompany another unit.
///
/// The check establishes that the description is consistent with the
/// unit. It does not establish that the functions compute what the unit
/// computes, which is the supplier's promise; that the code defines them
/// with the stated signatures, which an executor checks when it prepares
/// the code; or anything about a sequence of evaluations.
pub struct EmittedSites {
    emitted: Emitted,
    sites: Sites,
    code: SiteCode,
}

/// A description that [`EmittedSites::try_new`] refused: the first defect
/// it found, and the unit the description was emitted with, handed back
/// whole so that the unit can still run by its stages. The description and
/// its code are dropped.
pub struct SiteRefusal {
    pub defect: SiteDefect,
    pub emitted: Emitted,
}

/// A registered expression in the supplier's accepted program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expression {
    /// The ordinary value demand for this expression.
    pub node: Node,
    /// A reference into the current [`Program::kinds`].
    pub kind: KindRef,
}

/// How an integer workload can be counted across accepted updates.
/// A supplier may always return `PerUpdate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkCount {
    /// Evaluate the expression on each accepted update's input State.
    PerUpdate,
    /// The expression cannot change while live Params remain bound.
    PerBinding,
    /// The expression is exactly the site count of this held finite Array State.
    StateSites(StateId),
}

/// Why expression registration did not extend the accepted program.
#[derive(Debug)]
pub enum ExpressionError<D> {
    /// This supplier does not provide expression registration.
    Unsupported,
    /// The expression was refused, with its retained source diagnostic.
    Refused(D),
}

/// The compiler interface consumed by the runtime.
///
/// The runtime requires no syntax tree, semantic graph or knowledge of code
/// generation. Suppliers satisfying this contract are interchangeable.
///
/// The runtime requests computations through demands; the supplier returns
/// code that reads and produces values. Result use is independent of the
/// demand: initial values establish the first State, update results replace
/// the written States atomically, and requested node values supply
/// observations.
///
/// For each derived value, the supplier chooses between computation inside a
/// unit and a precomputed input. This extends the choice between fused and
/// separate computations across the unit boundary. The runtime must obtain
/// derived inputs before use, requesting them when necessary. An input used
/// only as a selection fallback is required only when selected. Computation
/// identity links a derived result in one unit to the same node in another,
/// independently of source naming.
///
/// Values belong to definite versions. A compiled unit is
/// version-independent; the runtime binds inputs for the required version and
/// obtains results for that version. Derived inputs must therefore be
/// computed for the version their consumer reads. Initial State values
/// establish version zero before any update, allowing derived values to be
/// computed at that version.
///
/// A computed value remains valid at later versions while all its
/// dependencies are unchanged, including dependencies through derived values
/// down to States and Params. The runtime may retain and reuse it on that
/// basis. For unchanged dependencies, recomputation cannot produce a
/// different result. Change detection is a runtime implementation choice.
///
/// Demands may arrive while previously supplied units execute. Producing a
/// new unit must preserve running code and existing values. The runtime must
/// supply values for the latest version but may omit intermediate versions.
pub trait Supplier {
    type Diagnostic;

    fn program(&self) -> &Program;

    /// Supply one unit satisfying all demands. The target governs compiled
    /// work; explicitly admitted native host operations use [`Code::Host`].
    /// This choice precedes execution, never follows an execution failure.
    fn unit(&self, demands: &[Demand], target: Target) -> Result<Emitted, Self::Diagnostic>;

    /// Resolve one expression in the accepted root source scope, including its
    /// resolved imports, and register its ordinary value demand.
    ///
    /// Registration leaves authored declarations, updates and their meanings
    /// unchanged. It preserves every existing node's identity and meaning,
    /// including unnamed nodes. New kind definitions may be appended without
    /// changing existing kind references. Previously supplied units remain
    /// compatible with retained values and subsequent units for the same run
    /// and target. An expression denoting an existing computation returns the
    /// same node under the program's computation identity rules.
    ///
    /// Success makes the returned node available through [`Supplier::unit`].
    /// Registration does not execute the expression or select a target;
    /// target-specific refusals remain ordinary unit-supply failures. Failure
    /// leaves the accepted program and its previously available demands intact.
    /// Repeated registrations extend this same program, not independent copies.
    /// An independently analyzed source revision is a new identity scope.
    ///
    /// Diagnostics retain the exact submitted expression as a distinct source,
    /// source-relative byte spans and any referenced accepted source snapshots.
    /// They can be described after the input text and supplier are dropped.
    /// The same source retention applies to later unit-supply diagnostics for
    /// the registered expression.
    fn register_expression(
        &mut self,
        _text: &str,
    ) -> Result<Expression, ExpressionError<Self::Diagnostic>> {
        Err(ExpressionError::Unsupported)
    }

    /// Evidence for counting the work of a scalar Int expression. Applies
    /// to authored and registered expressions in this supplier's identity scope.
    fn work_count(&self, _expression: Expression) -> WorkCount {
        WorkCount::PerUpdate
    }

    /// A diagnostic as structured data, for an application's one formatter.
    /// A diagnostic is never identified or parsed by its text. It needs no
    /// supplier, so a document that was refused can still be described.
    fn describe(diagnostic: &Self::Diagnostic) -> Report;

    /// Preview a logical fusion plan without target emission, value demand,
    /// mutation of accepted choices, or access to runtime State contents.
    /// `None` means this supplier does not offer planning previews. A refusal
    /// leaves the supplier unchanged. Multiple demands describe one joint plan.
    fn fusion_plan(
        &self,
        demands: &[Demand],
        choice: &FusionChoice,
    ) -> Option<Result<FusionPlan, Self::Diagnostic>> {
        let _ = (demands, choice);
        None
    }

    /// The unit for these demands and target together with the same
    /// computation restated one site at a time, for an executor with its
    /// own traversal. `None` means the supplier offers no such restatement
    /// for them; [`Supplier::unit`] remains the way to obtain the unit.
    fn sites(
        &self,
        demands: &[Demand],
        target: Target,
    ) -> Option<Result<EmittedSites, Self::Diagnostic>> {
        let _ = (demands, target);
        None
    }

    /// The inspection commands this supplier offers.
    fn inspections(&self) -> Vec<Inspection> {
        Vec::new()
    }

    /// Run an inspection, returning `None` if the command is unavailable.
    /// A view that depends on the target, such as a unit's code, shows what
    /// would be supplied for `target`, the one the session runs on.
    fn inspect(
        &self,
        component: &str,
        view: &str,
        arguments: &[String],
        target: Target,
    ) -> Option<Result<Report, Self::Diagnostic>> {
        let _ = (component, view, arguments, target);
        None
    }
}

/// Which materialization choices a read-only planning preview should use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FusionChoice {
    /// The supplier's choices currently in force for these demands.
    Current,
    /// The supplier's default choices.
    Default,
    /// Exact opaque candidate identities to materialize; empty means fully fused.
    Materialize(Vec<String>),
}

/// One logical site computation that may be materialized over its domain.
/// Names are annotations; `identity` identifies the computation independently
/// of whether an Array declaration was authored for it.
#[derive(Clone, Debug)]
pub struct MaterializationCandidate {
    pub identity: String,
    pub short: String,
    pub names: Vec<String>,
    /// Kind and domain notation for display, never executable expressions.
    pub kind: String,
    pub domain: String,
    /// A concise expression notation; shared operands use graph references.
    pub expression: String,
    /// Where the root document writes this computation: half-open byte ranges
    /// of its accepted source text, on UTF-8 character boundaries, ordered by
    /// start and then end, each once. Each is text the author wrote that gives
    /// this value: an expression computing it, a name standing for it, or a
    /// call of a function whose result it is. One computation written in
    /// several places has several. Ranges may nest or overlap as the written
    /// text does. A block is named by its final expression, and an authored
    /// Array's candidate by its body. Values the compiler makes for an
    /// expression, such as the default an Array read falls back to, are written
    /// nowhere. Empty when the root document writes nothing for it, as for one
    /// written only in another document. Display-only, like `expression`: never
    /// a means of identifying the candidate.
    pub origins: Vec<std::ops::Range<usize>>,
    /// The root in the preview's descriptive computation graph.
    pub body: u32,
    pub materialized: bool,
    pub default: bool,
    /// Distinct index mappings per output site, when counted within budget.
    pub instances: Option<usize>,
    /// Candidate identities of consumers, or the distinguished label `result`.
    pub readers: Vec<String>,
    /// Logical storage slots; these do not identify device allocations.
    pub slots: Vec<u32>,
    /// Fill and last-use region indices, when storage is present.
    pub lifetime: Option<(usize, usize)>,
}

/// One scheduled logical region, before target emission. The description
/// includes computation, guards and reductions; it is display-only data.
/// Region boundaries do not imply State publication or completion waits.
#[derive(Clone, Debug)]
pub struct FusionRegion {
    pub reads: Vec<u32>,
    pub writes: Vec<u32>,
    pub description: Report,
}

/// An immutable, target-independent planning preview for an exact demand set.
/// No values have been obtained and no active planning choices changed.
/// `graph` describes shared computations once, with local node references;
/// presentation may display it but must not derive executable semantics from it.
#[derive(Clone, Debug)]
pub struct FusionPlan {
    pub demands: Vec<Demand>,
    /// Canonical path of the materialized candidates, or `-` for none.
    pub path: String,
    pub candidates: Vec<MaterializationCandidate>,
    pub regions: Vec<FusionRegion>,
    /// Number of logical scratch slots, not an estimate of allocated bytes.
    pub scratch_slots: usize,
    pub graph: Report,
}

/// A supplier-provided development inspection command.
///
/// An interactive runtime session lists and invokes these commands by name
/// without depending on the supplier's internal components. Inspections are
/// read-only and are called only by interactive sessions; they are not
/// service interfaces between components.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inspection {
    /// The component the command belongs to, such as `compiler` or `syntax`.
    pub component: String,
    /// The inspection view, such as `unit` or `tree`.
    pub view: String,
    /// An argument usage line, empty for commands without arguments.
    pub arguments: String,
    /// A one-line description of the view.
    pub summary: String,
}

/// Structured inspection output. Presentation belongs to the caller;
/// inspections do not format display text.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    Text(String),
    Int(i64),
    Real(f64),
    Bool(bool),
    List(Vec<Report>),
    /// Named entries in order.
    Record(Vec<(String, Report)>),
}

// ===========================================================================
// Runs: versions and stops
// ===========================================================================
//
// The runtime owns each run and its storage. Several atomic updates may
// complete between publications. Each update produces the next State; only
// publication makes a State externally visible.
//
// Compiled computations supply transitions and cadence and stopping
// decisions. Publication exposes a complete immutable State with its version
// and the Params used to compute it. Required observations may delay
// advancement; optional rendering may not. The location of the update loop is
// unspecified.
//
// A retained value whose backing is replaced is stale: reading it fails
// with an explicit stale-value failure, and it never yields bytes that
// belong to a replacement. The value carries the identity of its backing,
// which lasts as long as the backing and is never reused. Storage that
// grows or moves within one backing keeps that identity, and a replacement
// that fails leaves the old backing, and the values it holds, as they were.
// Host storage belongs to the runtime and is not replaced with a backend.
//
// Decide: what an activation or an observation bound to an old run
// promises when the run is replaced. One bound to an old run cannot
// silently reach a successor run, which does not prevent the shared
// application from registering a retained query in the new run. Whether
// an activation and a backing stay valid for the same lifetime is settled
// before one identity is chosen for both: storage that moves within a run
// need not make a control stale.

/// A State version within a run. Every completed update advances the version,
/// independently of publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64);

/// A runtime-detected reason for ending a run without a result or
/// publication.
///
/// These conditions are distinct from program results. Cartan is total:
/// compiled code completes, and outcomes representing errors remain ordinary
/// values.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// The runtime could not provide storage within its memory limit.
    /// Allocation is entirely runtime-owned.
    Shortage,
    Cancelled,
    /// An input was missing or did not match the unit's declared port,
    /// including a Sum tag that is not a variant position.
    Binding(Node),
    /// The unit references memory not configured by this runtime.
    Unplaced(Memory),
    /// A contract was violated. Compiled code broke its description, for
    /// example by failing to produce a declared shape value, which is a code
    /// generator defect; or an engine's caller broke the engine's contract,
    /// as by passing it another engine's account, and the diagnostic
    /// identifies the caller. Neither is a program outcome.
    Invariant,
    /// A device or its driver failed.
    Device,
}

// ===========================================================================
// Backend: a target's device for the runtime
// ===========================================================================

pub mod backend {
    //! The interface a target backend offers the runtime.

    use super::{Checked, Code, FastEntry, HostDefect, Memory, ShapeValue, Target};

    /// Code prepared for one unit, as the backend numbers it. A number whose
    /// code has become unusable fails explicitly, and never stands for other
    /// code.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Prepared(pub u32);

    /// The ticket of a launch the backend accepted. Tickets are numbered in
    /// submission order from 1, and a refused submission takes none.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Submitted(pub u64);

    /// The entry points a unit's code exports, numbered as a backend numbers
    /// its kernels: each stage's own entry in stage order, then each stage's
    /// fast entry. Stages may share an entry; each still has its own number.
    #[derive(Clone, Debug, Default)]
    pub struct Entries {
        pub(crate) names: Vec<String>,
        /// The stage each entry belongs to.
        pub(crate) stages: Vec<usize>,
        pub(crate) fast: Vec<Option<(usize, FastEntry)>>,
    }

    /// An operation of [`Backend`] that may allocate run storage, with the
    /// arguments the runtime will call it with, as
    /// [`Backend::peak_additional_run_bytes`] bounds it before the call.
    #[derive(Clone, Copy)]
    pub enum RunOperation<'a> {
        Grow {
            memory: Memory,
            bytes: u64,
        },
        Compact {
            memory: Memory,
        },
        /// The bound covers the frame the backend keeps and the settlement of
        /// the launch, including what a later [`Backend::wait`] or
        /// [`Backend::finish`] allocates or retires, so that neither needs
        /// storage granted for it, even below a lowered limit.
        Submit {
            prepared: Prepared,
            entry: usize,
            frame: &'a [u64],
            extent: Option<&'a ShapeValue>,
            keep: bool,
        },
        Read {
            memory: Memory,
            offset: u64,
            bytes: u64,
        },
        Write {
            memory: Memory,
            offset: u64,
            bytes: u64,
        },
    }

    /// The launches a device fault covers.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum FaultScope<'a> {
        /// The one launch that failed.
        Ticket(Submitted),
        /// A batch that failed as one: its exact membership, a nonempty set
        /// of distinct accepted tickets of one settlement group, lent for the
        /// call of the sink. Its order means nothing, so that the backend can
        /// lend the membership it holds without sorting it, and a canonical
        /// rendering may sort it. It need not be contiguous: a launch between
        /// two members that is not itself a member is outside it. The failure
        /// belongs to the batch, and names no culprit within it.
        Batch(&'a [Submitted]),
        /// The whole backend, for a fault with no narrower evidence, such as
        /// the loss of the device's context.
        Owner,
    }

    /// What a backend reports to the sink of [`Backend::submit`],
    /// [`Backend::wait`] or [`Backend::finish`].
    ///
    /// Any of them may report [`DeviceEvent::Issued`] or
    /// [`DeviceEvent::Unconfirmed`] for launches it hands to the device: a
    /// submission for its own launch and for those accepted earlier, even
    /// when it then refuses its own. Only settlement reports a fault: once,
    /// from the first wait or finish that has the evidence and whose settled
    /// launches intersect the fault's scope, or, for a fault of the whole
    /// backend, from the next settlement. Finding a fault sooner never brings
    /// its report forward.
    ///
    /// An accepted launch with neither [`DeviceEvent::Issued`] nor
    /// [`DeviceEvent::Unconfirmed`] by the time it is settled issued nothing.
    /// A launch over an empty extent issues nothing, and one of a stage with
    /// no extent issues once.
    #[derive(Debug)]
    pub enum DeviceEvent<'a> {
        /// The launch was issued: the backend entered a synchronous call of
        /// its code, or completed handing it to the device's queue. Reported
        /// at that point, once for each launch, in the order of issue.
        Issued(Submitted),
        /// The driver cannot tell whether the device accepted the launch.
        /// Reserved for that genuine ambiguity, it confirms no issue.
        Unconfirmed(Submitted),
        /// A failure of the launches in `scope`, reported once.
        Fault { scope: FaultScope<'a>, fault: Fault },
    }

    /// Why [`Backend::wait`] or [`Backend::finish`] failed. Neither failure
    /// retracts an issue already reported, and work a failure covers
    /// publishes nothing.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SettlementFailure {
        /// A failure covers launches the call settled, and every launch it
        /// had to drain was drained.
        Failed,
        /// Draining could not be established. What is affected is isolated
        /// from all reuse, and stays charged to the account that held it
        /// until it is safely destroyed or released.
        Quarantined,
    }

    /// Runs code for one target in memories that the runtime sub-allocates.
    ///
    /// The backend runs launches in submission order, so each sees the storage
    /// contents that order gives it, including through a range handed out again
    /// after its holders drop.
    ///
    /// The backend owns submitted frames and extents and keeps their memory and
    /// prepared code usable until retirement. Backend-owned scratch such as frame
    /// buffers and transfers must also be ordered or private to the launch.
    /// The runtime reads, writes, grows, compacts and replaces backend memory,
    /// and prepares and releases code, only with nothing in flight, and none
    /// of these dispatches queued work.
    ///
    /// Besides its memories' arenas, the backend may hold run storage of its
    /// own, such as frame arenas, staging and kept frames. It charges each
    /// byte of run storage it holds to one owner: a memory that
    /// [`Backend::memories`] returns, or [`Memory::Host`] for host storage.
    /// The resource queries apply to these owners, each visited once in
    /// pricing, and the backend answers them all from one consistent state.
    /// Overhead of an allocator, a driver or the runtime that cannot be
    /// attributed to a run is outside them. A query outside its domain is
    /// the caller's misuse and has no answer to use: a unit that names a
    /// memory the backend does not provide is
    /// [`Stop::Unplaced`](crate::Stop::Unplaced) before admission.
    ///
    /// Submitting, waiting and finishing may each hand work to the device,
    /// and each takes `events`, a synchronous sink that the backend calls
    /// once for each [`DeviceEvent`] and never reenters. Each reports there
    /// every issue it makes, and settlement every fault. The launches
    /// accepted since the last [`Backend::finish`] form the current group.
    pub trait Backend {
        fn target(&self) -> Target;

        /// The host's elapsed time: a monotonic reading from an origin fixed for
        /// this backend, which is where the runtime and a session take every
        /// duration they report or pace themselves by. It is the host's clock
        /// and not a device's timestamps. Readings never decrease, and two in
        /// succession may be equal; those of different backends are not
        /// compared.
        fn now(&self) -> std::time::Duration;

        /// The numerical memories this backend provides. The first is where a
        /// Param or State is copied when switching numerical backends. Runtime
        /// provides Host memory itself; [`Memory::Host`] is still an owner for
        /// the resource queries, of the host storage the backend holds.
        fn memories(&self) -> Vec<Memory>;

        /// Bytes at the start of a memory that the runtime never hands out.
        fn reserved(&self, memory: Memory) -> u64;

        /// The least alignment of a region's start in a memory: the device's
        /// memory transaction size, so that rows a kernel reads start on one.
        fn alignment(&self, _memory: Memory) -> u64 {
            8
        }

        /// A memory's size in bytes.
        fn memory_bytes(&self, memory: Memory) -> u64;

        /// The generation of a memory's current usable arena, or `None` while
        /// it has none. It is asked only of the memories
        /// [`Backend::memories`] returns, and not of Host memory that the
        /// runtime provides or host staging that the backend does not list.
        ///
        /// A generation attests that the arena's spans stay available and
        /// continuous through device operations, and never separately that
        /// prepared code is valid. Growth or compaction that keeps every
        /// existing span keeps it, and a fault scoped to scratch or a transfer
        /// can leave it usable. The backend revokes it for good once its
        /// spans can no longer be offered safely, or on evidence that their
        /// contents were lost or made unusable, whatever cause a fault
        /// reports; a [`Cause::Code`] trap on private outputs does not by
        /// itself revoke it. An arena usable after a revocation has a
        /// generation new within the backend's life, and a backend that runs
        /// out of generations is retired. A backend with one arena that it
        /// cannot recover needs only two states. Code must keep to its
        /// declared reads and writes; no generation certifies that it did.
        ///
        /// The runtime takes a value from an arena only while the memory's
        /// generation is the one it recorded with the value: on binding,
        /// observing and resuming, and in reconciling after a device fault or
        /// another operation that can revoke one.
        fn arena_generation(&self, memory: Memory) -> Option<u64>;

        /// Grow a memory, or replace it with a larger one, so that it holds at
        /// least `bytes`, keeping its contents. Nothing is in flight. Ok(true)
        /// certifies the requested usable capacity and keeps every existing
        /// span. Ok(false) is allocation exhaustion, leaving the previous
        /// usable memory, its contents and its generation intact. A device or
        /// copy failure returns a fault, which never claims a capacity
        /// increase: where the memory's generation survives, its existing
        /// spans remain usable, and lost or unprovable usability revokes it for
        /// good. Either way the runtime reconciles reservations and retained
        /// allocations, stranded buffers and independently usable copies
        /// included.
        fn grow(&mut self, memory: Memory, bytes: u64) -> Result<bool, Fault>;

        /// Prepare the code of a checked unit, refusing code that breaks the
        /// target's convention before any stage runs. Nothing is in flight,
        /// and preparing allocates no run storage. It adds at most one unit to
        /// [`Backend::code_held`], and code that a failed preparation leaves
        /// behind is either removed or counted there.
        fn prepare(&mut self, unit: &Checked, code: Code) -> Result<Prepared, CodeRefusal>;

        /// Release a unit's prepared code: the runtime never submits it again.
        /// Nothing is in flight. The backend frees what it can in place and
        /// defers the rest to [`Backend::compact`], without allocating run
        /// storage or waiting.
        fn release(&mut self, prepared: Prepared);

        /// How many units' code the backend holds, counting released code it
        /// has not yet freed.
        fn code_held(&self) -> usize;

        /// Reclaim the code in a memory that [`Backend::release`] deferred.
        /// Nothing is in flight. Returns Ok(true) on success, including when
        /// nothing was due, and Ok(false) for allocation exhaustion, with the
        /// previous usable state intact. On either, the memory keeps its
        /// reserved prefix, usable capacity, contents and the generation of
        /// every surviving span, each unit still prepared keeps its number and
        /// observable state, and the backend's clock keeps its origin. Any
        /// other failure returns a fault. A rebuild that fails recoverably
        /// changes nothing, since the backend builds, rebinds and copies into
        /// a private replacement and swaps it in only on full success; a fault
        /// from genuine loss of the device may revoke the arena.
        fn compact(&mut self, memory: Memory) -> Result<bool, Fault>;

        /// Submit one stage of prepared code at `entry`, numbered as
        /// [`Entries`] numbers the unit's entries, with its frame words, over
        /// its extent if it has one. The entry is the stage's own or, for a
        /// frame that passes its tests, the stage's fast entry, as
        /// [`Entries::launched`] chooses; the backend runs the entry it is
        /// given and takes the stage from [`Entries::stage`]. With `keep`,
        /// [`Backend::wait`] can copy out the frame as the stage leaves it.
        ///
        /// `Ok` accepts the launch, and the backend must settle its ticket.
        /// `Err` refuses it before dispatch, and is the only report of the
        /// refusal: the call leaves no transfer, dispatch or other private
        /// work outstanding, though storage the backend pools may remain. A
        /// launch that was issued, that may have been dispatched or that may
        /// have a transfer queued is accepted, and its ticket keeps the
        /// storage it needs until it is drained or quarantined. A submission,
        /// even one refused, may hand launches accepted earlier to the device.
        fn submit(
            &mut self,
            prepared: Prepared,
            entry: usize,
            frame: &[u64],
            extent: Option<&ShapeValue>,
            keep: bool,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<Submitted, Fault>;

        /// Settle every launch accepted through `ticket`, draining each even
        /// after a fault. With `kept`, copy the frame `ticket` kept into it;
        /// with `None`, copy nothing. A kept frame stays until
        /// [`Backend::finish`], so a launch may be waited for again. A
        /// destination for a launch submitted without `keep`, or one whose
        /// length differs from the frame's, is the caller's misuse.
        ///
        /// The wait fails if a failure covers any launch of the current group
        /// through `ticket`, as a batch that intersects them does, and then
        /// leaves no usable frame in `kept`. A launch already reported failed
        /// still fails a later wait; [`DeviceEvent`] says when each fault is
        /// reported.
        fn wait(
            &mut self,
            ticket: Submitted,
            kept: Option<&mut [u64]>,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<(), SettlementFailure>;

        /// Settle every launch of the current group, draining each even after
        /// a fault, and report every fault still pending; then close the group
        /// and drop every kept frame. It fails if a failure covers any launch
        /// of the group.
        fn finish(
            &mut self,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<(), SettlementFailure>;

        /// How many times the runtime has had to wait for a launch in flight.
        fn waits(&self) -> u64;

        /// Copy bytes out of a memory. Nothing is in flight. On failure the
        /// destination is unspecified and must not be decoded or published.
        fn read(&self, memory: Memory, offset: u64, bytes: &mut [u8]) -> Result<(), Fault>;

        /// Copy bytes into a memory. Nothing is in flight. Success establishes
        /// completion; a failed write must not be accepted as a new value.
        fn write(&mut self, memory: Memory, offset: u64, bytes: &[u8]) -> Result<(), Fault>;

        /// The run storage the backend has committed and charges to `memory`,
        /// in bytes, outside the usable [`Backend::memory_bytes`] of the
        /// memory's arena, or `None` where it cannot tell: frame arenas or
        /// rings, staging, kept frames, allocation rounding and padding it can
        /// see, and buffers it still owns after a failure. An arena includes
        /// its reserved prefix and every view into it. The query only looks:
        /// it changes no charge and nothing queued.
        fn retained_run_bytes(&self, memory: Memory) -> Option<u64>;

        /// A bound on the run storage charged to `memory` that `operation`
        /// may add, live at once, to the memory's current occupancy, or `None`
        /// where the backend has none. It covers a replacement overlapping
        /// what it replaces, resources the backend retains, allocations
        /// pending from work accepted earlier, and settling the operation on
        /// success or fault; `Some(0)` proves no increase. One operation may
        /// add to several owners at once, and is admitted on the sum of their
        /// bounds. The query only looks, and an error carries its diagnostic
        /// before anything on the device has changed.
        fn peak_additional_run_bytes(
            &self,
            operation: RunOperation<'_>,
            memory: Memory,
        ) -> Result<Option<u64>, Fault>;

        /// The most run storage, arenas included, that the backend held at
        /// once since the last call, as it observed the total change through
        /// allocations, releases and failed operations, or `None` where it did
        /// not observe it; the mark then restarts from the current total. A
        /// reservation is never an observation. The runtime calls this after
        /// operations that fail as well as after those that succeed.
        fn take_run_high_water(&mut self) -> Option<u64>;
    }

    /// Why a backend refused a unit's code.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum CodeRefusal {
        /// The code is for another target.
        OtherTarget,
        /// A native text artifact disagrees with its checked unit or is malformed.
        Host(HostDefect),
        /// The engine could not compile the code.
        Malformed { detail: String },
        /// An import is outside the target convention or has a wrong signature.
        Import { module: String, name: String },
        /// The module does not import its memory.
        NoMemory,
        /// The module defines a memory of its own.
        DefinedMemory,
        /// The module has a `memory.grow` instruction, in any function and
        /// whatever its operand.
        MemoryGrowth,
        /// The module has a start function.
        StartFunction,
        /// The module initializes memory while it is being instantiated.
        ActiveData,
        /// The module keeps state in its own instance, which `feature` names,
        /// that survives a call and that the target cannot both preserve and
        /// account for. `"WebAssembly GC"` names any use of GC that
        /// [`Code::Wasm`] refuses, for both of its risks: GC storage could
        /// hold mutable state that an immutable binding reaches across calls,
        /// and any GC allocation, kept or temporary, is storage no account
        /// prices.
        UnmanagedInstanceState { feature: String },
        /// A stage's entry point is not exported.
        MissingEntry { entry: String },
        /// A stage's entry point does not have the target's signature.
        EntrySignature { entry: String },
        /// The engine could not instantiate the module.
        Instantiation { detail: String },
        /// A slot names a memory the backend does not provide.
        Memory { memory: Memory },
        /// A stage's frame is larger than the backend can pass.
        Frame { entry: String, words: u32 },
    }

    /// The backend operation that failed.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Operation {
        Prepare,
        Release,
        Stage(String),
        /// The device reported a failure for the group without identifying a stage.
        Stages(Vec<String>),
        Read(Memory),
        Write(Memory),
        Grow(Memory),
        Compact(Memory),
    }

    /// A backend operation that failed: code violated its description, or the
    /// device failed.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Fault {
        pub operation: Operation,
        pub detail: String,
        pub cause: Cause,
    }

    /// Whose failure a fault is.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Cause {
        /// Compiled code broke a promise its description makes, such as reading
        /// outside its storage: the supplier's defect.
        Code,
        /// The device or its driver failed, or a resource for the launch could
        /// not be had.
        Device,
    }
}

// ===========================================================================
// Execution: a session and the engine that executes its demands
// ===========================================================================

pub mod execution {
    //! What a session asks of the engine that executes its demands, and what
    //! the engine takes from a provider of checked artifacts.
    //!
    //! The session keeps the meaning of a run: it resolves names, chooses an
    //! update and when to stop, and is the only party that publishes a
    //! State. The engine prepares and executes. It obtains each checked
    //! artifact from a [`Provider`], chooses a schedule, keeps every
    //! allocation of a run within one account, issues the work to its device
    //! and returns a candidate with a receipt of what it issued. It
    //! interprets a checked unit's ports, slots, shapes and frames itself;
    //! only a provider reads the expressions a unit computes. A caller
    //! without a session drives the same engine with a provider that reads
    //! checked artifacts written earlier.
    //!
    //! [`Engine::prepare`] admits a [`Demand`] on a [`Snapshot`] and returns
    //! a [`Procedure`], allocating no run storage. [`Engine::reserve`] grants
    //! storage for it, [`Engine::execute`] runs one [`Slice`] of it and
    //! reports [`Progress`], and [`Engine::resume`] continues an attempt that
    //! stopped to measure a size. Nothing an attempt computes is published
    //! until the session publishes its [`Candidate`]. Between attempts,
    //! [`Engine::maintain`] reclaims the code a device set aside.
    //!
    //! This module's [`Demand`] and [`Fault`] are not the crate's
    //! [`Demand`](crate::Demand), a computation requested of a supplier, or
    //! a device's [`Fault`](crate::backend::Fault).
    //!
    //! Gap: the schemas of the JSON that [`Procedure::write_json`] and
    //! [`Receipt::write_execution_json`] write.
    //!
    //! Gap: advice before physical placement. A session choosing among
    //! layouts or decompositions would learn whether each is feasible, its
    //! resting layout, its costs on entry, for each update and on exit with
    //! their basis, and its peak bytes for each owner, and would pass the
    //! chosen schedule back.

    use crate as c;
    use crate::backend::Backend;
    use std::{
        io,
        num::{NonZeroU64, NonZeroUsize},
        time::Duration,
    };

    /// The source of checked artifacts for one accepted program: a compiler,
    /// or a reader of artifacts written earlier. It prepares only, and runs
    /// nothing.
    ///
    /// Two providers whose scopes and emission options are equal give the
    /// same artifact for the same roots and target. An engine therefore
    /// caches each artifact by those four, the roots in order, and asks a
    /// provider for it once each time it caches it. Preparations share the
    /// cached artifact: a surviving preparation needs neither a lookup nor
    /// preparing again, and releasing only its code on the device keeps the
    /// artifact and its code, from which a new preparation is made without
    /// asking again. Only evicting the artifact lets the engine ask again,
    /// and a refusal is not cached as an artifact.
    pub trait Provider {
        /// The identity of the accepted program, which gives the roots their
        /// meaning. An edit that changes what any root computes changes the
        /// scope, even where the program's description and every unit's
        /// description are unchanged, as when only an operator or a constant
        /// changes.
        ///
        /// Decide: how the scope covers expressions registered in the
        /// program. Registration keeps every root's meaning, but providers
        /// of the same source can register different expressions, which can
        /// take the same identities.
        fn scope(&self) -> [u8; 32];

        /// The identity of the other choices that shape an artifact: the
        /// numerical profile, and any accepted choice on the language's side
        /// that still affects the checked artifact.
        fn emission_options(&self) -> [u8; 32];

        /// The artifact that computes `roots` together for `target`, in every
        /// form the provider has for it from one lookup. A request the
        /// provider cannot supply is refused with its report. A restatement
        /// it declines is not a refusal: the reason accompanies the unit in
        /// [`Artifact::Stages`], which still runs by its stages, where a
        /// refusal would lose that route.
        fn artifact(&self, roots: &[c::Demand], target: c::Target) -> Result<Artifact, c::Report>;
    }

    /// A checked artifact, which a provider gives by ownership to the one
    /// cache an engine prepares from.
    pub enum Artifact {
        /// The unit and its code. `site_decline` is why the provider did not
        /// restate the unit one site at a time, where it tried to; it is
        /// absent where the provider has no such restatement for the unit or
        /// the target.
        Stages {
            unit: c::Emitted,
            site_decline: Option<c::Report>,
        },
        /// The unit restated one site at a time. Its
        /// [`emitted`](c::EmittedSites::emitted) part is the ordinary unit
        /// and its code, as [`Artifact::Stages`] would hold them, so either
        /// route runs from this one artifact.
        WithSites(c::EmittedSites),
    }

    /// The identity of the inputs an attempt reads: the provider's scope as
    /// `graph`, the run, the State version, and the generation of the
    /// bindings, which a Param bound again at the same version advances.
    ///
    /// A session publishes a candidate only while the run, the version and
    /// the generation it started from are current, so a completion of an
    /// attempt on a replaced run or an earlier binding never publishes. A run
    /// that replaces another after an accepted edit starts at version zero
    /// under the edited program's scope.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub struct SnapshotId {
        pub graph: [u8; 32],
        pub run: u64,
        pub version: c::Version,
        pub binding_generation: u64,
    }

    /// How one input of a snapshot is bound.
    pub enum Binding<V, F> {
        /// A value the engine holds. It keeps its backing alive and carries
        /// its own kind, shape and layout, by which it binds; a place in
        /// another unit's tables never binds a value.
        Held(V),
        /// A typed scalar or pinned input bytes that the caller supplies for
        /// the attempt. Admission prices any import into run storage.
        Fresh(F),
    }

    /// The inputs of an attempt, each bound once, with their identity.
    pub struct Snapshot<V, F> {
        pub id: SnapshotId,
        pub inputs: Vec<(c::Node, Binding<V, F>)>,
    }

    /// What part of a root's value an observation returns. Each part is
    /// computed by the same demand and execution as the whole value.
    pub enum Projection {
        /// The whole value.
        Whole,
        /// The value's shape alone.
        Shape,
        /// A scalar value.
        Scalar,
        /// Part of an Array: the sites of `window`, an origin and an extent
        /// for each axis in the Array's logical coordinates, and of each
        /// element the leaves in `leaves`. `None` selects every site, or
        /// every leaf; an empty list of leaves selects none.
        Elements {
            window: Option<Vec<c::Axis>>,
            leaves: Option<Vec<c::Leaf>>,
        },
    }

    /// What a session asks an engine to prepare and execute.
    pub enum Demand<'a> {
        /// The values of `roots`, demands of the provider's program, computed
        /// together and given in their order.
        ///
        /// `updates` holds the declaration of each update whose next value a
        /// root requests, from the snapshot's accepted program, as an
        /// advance's update is. A session passes the program's updates;
        /// another caller may pass just those its roots request. Admission
        /// finds each requested update's one declaration there, and refuses a
        /// request, naming it, whose update is missing or declared more than
        /// once or does not write its State; updates that no root requests
        /// add nothing. As in an advance, a conditional update's decision is
        /// evaluated on the entry snapshot before the next values it guards,
        /// once for all of them, and an invalid decision is a fault.
        /// Decisions are taken in order of first request, stopping at the
        /// first that selects a recovery arm, which gives
        /// [`Candidate::InactiveNext`]; otherwise only the requested values
        /// and what they depend on are computed. Requesting a next value
        /// advances nothing. Within an attempt, the next values of one update
        /// share its decision, reused only while the inputs it depends on
        /// remain valid; a resumption continues the same attempt. Each
        /// independent attempt decides again, including one whose candidate
        /// the session does not publish.
        Values {
            roots: &'a [c::Demand],
            updates: &'a [c::Update],
        },
        /// Advance the run by successive updates. The complete checked update
        /// gives its write set, its decision and its recovery arms; a
        /// decision is evaluated before the next values it guards. `until` is
        /// the stop predicate, tested on entry and after each complete
        /// update. `zones` is the active expression that counts each update's
        /// work, with the provider's evidence of when it can change.
        Advance {
            update: &'a c::Update,
            until: Option<c::Node>,
            zones: Option<(c::Expression, c::WorkCount)>,
        },
        /// A part of one root's value, with `updates` as for
        /// [`Demand::Values`].
        ///
        /// Gap: observing, at a version of a program that an accepted edit
        /// replaced, a root that was not prepared before the edit.
        Observe {
            root: c::Demand,
            what: Projection,
            updates: &'a [c::Update],
        },
    }

    /// An executable procedure, as [`Engine::prepare`] returns it both for
    /// the engine's own choice of schedule and for a schedule a caller
    /// forces.
    pub trait Procedure {
        /// A schedule. Passed back to [`Engine::prepare`] as its forced pin,
        /// it makes the procedure follow the same schedule, on new inputs as
        /// on these.
        type Pin;

        /// The schedule this procedure follows.
        fn pin(&self) -> &Self::Pin;

        /// The procedure's identity.
        fn id(&self) -> [u8; 32];

        /// The procedure as canonical JSON, written by traversing the
        /// executable procedure itself: its schema and identity, its pin, the
        /// identities of its artifacts and guards, each operation with its
        /// identity and predecessors, the roles of the pieces it touches, the
        /// choice between a stage's fast and ordinary entry, conditional
        /// skips, transfers, settlement, measurement and continuation, and
        /// the point where updates become eligible. Writing it reads no
        /// State, changes no run and issues no work.
        fn write_json(&self, out: &mut dyn io::Write) -> io::Result<()>;
    }

    /// Why [`Engine::prepare`] gave no procedure.
    pub enum PrepareError {
        /// The engine cannot admit the demand as asked, as when a forced pin
        /// does not apply to it.
        Inadmissible(c::Report),
        /// The provider refused the artifact, with its own report.
        Provider(c::Report),
        /// The device refused the code or failed to prepare it.
        Device(c::Report),
        /// The demand needs code prepared anew on the device, which holds
        /// more released code awaiting reclaim than live code: `reclaimable`
        /// units of it. At a quiescent boundary, [`Engine::maintain`]
        /// reclaims it, and preparation can be tried again. Plans already
        /// prepared and preparations already cached stay usable.
        MaintenanceRequired { reclaimable: usize },
    }

    /// The record of one attempt. Clones share one record: the same counters
    /// and the same spans of issue, in order. It stays readable while the
    /// attempt is suspended, and is sealed once the attempt settles.
    pub trait Receipt: Clone {
        type Plan: Procedure;

        /// The procedure the attempt follows.
        fn plan(&self) -> &Self::Plan;

        /// The attempt's number, by which a session records what it
        /// published from the attempt.
        fn attempt(&self) -> u64;

        /// Each operation executed, by its identity in the plan, in issue
        /// order.
        fn visit_launches(&self, visit: &mut dyn FnMut(u32));

        /// The attempt as JSON: its procedure, what it issued and retired,
        /// every fault its device reported with its scope, and its counters.
        /// A refused submission is recorded as refused, and a failure after
        /// issue keeps what was issued.
        fn write_execution_json(&self, out: &mut dyn io::Write) -> io::Result<()>;
    }

    /// The bounds of one call to [`Engine::execute`] or [`Engine::resume`]:
    /// at most `updates` updates, and none begun once `time_budget` has
    /// passed. A device call under way completes. A session cancels between
    /// slices, by starting no other.
    ///
    /// Gap: delivering values within a slice. A session that needs a value
    /// at a boundary ends a slice there.
    pub struct Slice {
        pub updates: NonZeroU64,
        pub time_budget: Option<Duration>,
    }

    /// Where an advance ended.
    pub enum Boundary {
        /// After the updates its slice allowed.
        Count,
        /// At the first boundary after its time budget passed.
        Deadline,
        /// Where the stop predicate held, at this version.
        Predicate(c::Version),
        /// Where an update's decision selected a recovery arm: the snapshot
        /// the decision read, the update, and the arm.
        Recovery {
            input: SnapshotId,
            update: c::UpdateId,
            arm: u32,
        },
    }

    /// A result the session may publish. An engine publishes nothing.
    pub enum Candidate<V, C> {
        /// The values a [`Demand::Values`] asked for.
        Values(Vec<(c::Demand, V)>),
        /// The change from the entry snapshot to the last complete boundary:
        /// `eligible` updates, each of which read one immutable snapshot and
        /// formed its complete write set, with every logical boundary
        /// between them checked. `final_writes` is empty when `eligible` is
        /// zero, and is otherwise exactly the update's write set. A session
        /// that publishes it installs every write at once and advances the
        /// version once for each eligible update.
        Advance {
            eligible: u64,
            final_writes: Vec<(c::StateId, V)>,
            end: Boundary,
        },
        /// An owned projection of a root's value, tagged with the root and
        /// the region and leaves it covers.
        Capture(C),
        /// A requested next value is inactive: on the entry snapshot, the
        /// decision of `update` selected recovery arm `arm`. `state` is the
        /// first request it affects, in request order. It carries no values,
        /// writes, version advance or recovery commands; the session takes
        /// the recovery's text and place from the update's declaration, and
        /// the receipt records the decision's work. Only an advance ends at
        /// [`Boundary::Recovery`].
        InactiveNext {
            update: c::UpdateId,
            state: c::StateId,
            arm: u32,
        },
    }

    /// Why an attempt failed, or maintenance between attempts. The States
    /// and held values on entry are as they were, unless `entry_intact` is
    /// false.
    pub struct Fault {
        pub stop: c::Stop,
        pub diagnostic: c::Report,
        /// Whether every value held on entry still has a usable backing: for
        /// an attempt, each value it started from; for maintenance, each value
        /// the account held. A valid copy that survives keeps a value usable.
        pub entry_intact: bool,
    }

    /// What one slice of an attempt gives. Each outcome names the snapshot
    /// the attempt started from and carries the attempt's receipt.
    pub enum Progress<E: Engine> {
        /// A candidate, for the session to publish or discard.
        Ready {
            from: SnapshotId,
            candidate: Candidate<E::Value, E::Capture>,
            receipt: E::Receipt,
        },
        /// The attempt stopped for more storage: a stage settled a shape
        /// value that a later allocation depends on, and the attempt stopped
        /// before any allocation or issue that depends on it; or its grant
        /// fell short by a finite amount before a submission. The attempt
        /// keeps its receipt, the grants covering work already accepted, the
        /// slots it provisioned, the frame it resolved, its measured facts and
        /// its decisions. `measured` gives each shape value settled, by the
        /// content digest of its checked unit and its [`c::ShapeRef`], which
        /// is local to that unit, and may be empty. `required_total_bytes` is
        /// the attempt's revised requirement, in absolute bytes. A grant for
        /// the shortfall, extended against the current occupancy and
        /// outstanding obligations, lets [`Engine::resume`] continue the same
        /// operation, priced again if its owner's state changed; no issue or
        /// measurement is repeated. [`Engine::retire`] ends the attempt
        /// instead. Where no bound is known for genuinely additional storage,
        /// no finite grant can cover it, and the attempt fails with
        /// [`c::Stop::Shortage`].
        Need {
            from: SnapshotId,
            continuation: E::Continuation,
            receipt: E::Receipt,
            measured: Vec<([u8; 32], c::ShapeRef, c::ShapeValue)>,
            required_total_bytes: u64,
        },
        /// The attempt failed.
        Failed {
            from: SnapshotId,
            fault: Fault,
            receipt: E::Receipt,
        },
    }

    /// The work a grant of storage is for.
    pub enum Reserve<'a, E: Engine> {
        /// Starting a procedure on a snapshot.
        Start(&'a E::Plan, &'a Snapshot<E::Value, E::Fresh>),
        /// Continuing a suspended attempt.
        Extend(&'a E::Continuation),
    }

    /// One account of run storage as it stands: its live limit, the bytes
    /// charged to it, the bytes granted beyond those charges, the most it
    /// has had charged at once where that is known, and how many times its
    /// work has waited for a launch in flight. `by_memory` gives the bytes
    /// charged and the bytes granted beyond them for each memory, where a
    /// memory is an actual owner of backing in this engine.
    ///
    /// The account covers every allocation of its runs, on each device and
    /// in host storage, including unspent grants, candidate pieces,
    /// transfers, scratch, old bindings still pinned and a device's actual
    /// growth. A shared allocation counts once, and an arena counts its
    /// capacity and not also the values within it. Overhead of a driver or
    /// of the engine that it cannot attribute to a run is outside the
    /// account.
    ///
    /// `high_water` is observed: the device's observed peak over an
    /// interval, combined with the account's other charges held fixed over
    /// it. Separate maxima for each memory do not give it, and a
    /// reservation is never an observation. It is known while every
    /// interval that could have set a record was observed; a proven ceiling
    /// at or below the record shows that an unobserved interval set none.
    /// Once an interval that could have exceeded the record goes unobserved,
    /// it is `None` for the rest of the account's life. A finite bound for
    /// admitting work is not an observation.
    pub struct AccountView<M> {
        pub limit: u64,
        pub charged: u64,
        pub reserved_extra: u64,
        pub high_water: Option<u64>,
        pub by_memory: Vec<(M, u64, u64)>,
        pub waits: u64,
    }

    /// What [`Engine::maintain`] did.
    pub enum Maintenance {
        /// Maintenance succeeded: what was due is done.
        Complete,
        /// The physical owner that maintenance needs to quiesce was in use,
        /// and nothing changed.
        Busy,
    }

    /// The engine that prepares and executes a session's demands on one
    /// device.
    pub trait Engine: Sized {
        /// A value the engine holds. A clone refers to the same backing.
        type Value: Clone;
        /// A value a caller supplies for one attempt.
        type Fresh;
        /// A schedule.
        type Pin;
        type Plan: Procedure<Pin = Self::Pin>;
        type Receipt: Receipt<Plan = Self::Plan>;
        /// An account of run storage, with a live limit.
        type Account;
        /// An actual owner of backing, as an account reports it.
        type Memory;
        /// Storage granted for work. It is linear: it owns a claim on the
        /// account's ledger, which the work it is for takes over until it
        /// settles; dropped unspent, it releases the claim.
        type Grant;
        /// A suspended attempt. It is linear: it owns every ticket the
        /// attempt issued until they settle.
        type Continuation;
        /// An owned projection of a value.
        type Capture;

        /// An engine that issues its work to `device`.
        fn with_backend(device: Box<dyn Backend>) -> Self;

        /// A new account whose limit is `limit` bytes.
        fn open_account(&self, limit: u64) -> Self::Account;

        /// The account as it stands.
        fn account_view(&self, account: &Self::Account) -> AccountView<Self::Memory>;

        /// Set the account's live limit. Charges already made and work
        /// already issued survive a lower limit; later growth is checked
        /// against the limit then in force.
        fn limit_memory(&self, account: &Self::Account, bytes: u64);

        /// Reclaim, between attempts, the code the device set aside when
        /// code was released, so that preparation is admitted again. It
        /// needs no plan, snapshot or attempt and gives no receipt. Neither
        /// preparing nor dropping anything compacts.
        ///
        /// It first checks that `account` is its own, before consulting a
        /// ledger or borrowing the device. Another engine's account is the
        /// caller's misuse: it fails with [`c::Stop::Invariant`], a
        /// diagnostic that identifies the caller, and `entry_intact` true,
        /// having admitted nothing, changed no backing and observed nothing
        /// of the other engine's holdings.
        ///
        /// It answers [`Maintenance::Busy`] promptly while the physical owner
        /// it needs to quiesce has active work, whatever account that work is
        /// for: accepted copies or encoded work still to settle, or a
        /// continuation's exclusive claim. Other owners proceed independently,
        /// and holding a plan or a value alone does not make the owner busy,
        /// since compaction keeps them. Quiescence is checked and acquired
        /// atomically with admission. Otherwise it obtains one grant from the
        /// account's ledger for the compaction due, and compacts. A refusal
        /// for headroom under the limit, a bound the device cannot give and
        /// allocation exhaustion fail with [`c::Stop::Shortage`]. A busy
        /// answer or a refusal for headroom changes no backing.
        fn maintain(&self, account: &Self::Account) -> Result<Maintenance, Fault>;

        /// Admit `demand` on `entry`, choose its schedule or follow `forced`,
        /// and prepare it, without allocating run storage. Admission looks
        /// only at the roots' identities, the program's declared facts and
        /// the entry's metadata. The engine asks `graph` for each artifact
        /// once while it stays cached, by the provider's scope and emission
        /// options, the target and the roots, as [`Provider`] states; a
        /// procedure owns the code prepared for it. Its work runs on at most
        /// `worker_cap` workers. A forced pin that does not apply refuses the
        /// demand, and no work is issued.
        ///
        /// Before preparing code anew on its device, the engine releases what
        /// is due, first any preparation that only its cache holds, and
        /// counts the live prepared code: what surviving plans and attempts
        /// hold and what it chose for this plan. A unit with host code is not
        /// counted. Where the device holds more released code than live code,
        /// it refuses with [`PrepareError::MaintenanceRequired`].
        fn prepare(
            &self,
            graph: &dyn Provider,
            demand: Demand<'_>,
            entry: &Snapshot<Self::Value, Self::Fresh>,
            account: &Self::Account,
            forced: Option<&Self::Pin>,
            worker_cap: NonZeroUsize,
        ) -> Result<Self::Plan, PrepareError>;

        /// Grant the storage the work needs beyond what is already charged,
        /// checking the account's occupancy, other attempts included, at
        /// once.
        ///
        /// A grant covers the whole increase a device bounds, rounding and
        /// the overlap of old and new storage included, under the same lock
        /// as the account's other holdings and grants. For each owner and the
        /// same outstanding device work, the reservation rises to the greater
        /// of the peak already funded and the current occupancy plus the new
        /// bound; once that work can allocate no more, the actual occupancy
        /// is reconciled and surplus headroom released. Charges are
        /// reconciled after every device operation tried, including one
        /// refused or out of memory. Under a limit, growth whose size or
        /// whose current occupancy is unknown is refused, and storage already
        /// charged stays usable for work that needs no more. Bytes known to
        /// be quarantined stay charged, and uncertain obligations stay
        /// covered by their claims, until their disposition is established.
        fn reserve(
            &self,
            account: &Self::Account,
            for_work: Reserve<'_, Self>,
        ) -> Result<Self::Grant, Fault>;

        /// Run one slice of `plan` on `input`, spending `grant`. The
        /// procedure's guards are checked against the input before anything
        /// is issued.
        fn execute(
            &self,
            plan: &Self::Plan,
            input: &Snapshot<Self::Value, Self::Fresh>,
            slice: Slice,
            grant: Self::Grant,
        ) -> Progress<Self>;

        /// Continue a suspended attempt with a new slice and grant. The
        /// attempt's origin and the grant are checked again, and the slice is
        /// clamped to the updates the attempt had left.
        fn resume(
            &self,
            pending: Self::Continuation,
            from: SnapshotId,
            slice: Slice,
            grant: Self::Grant,
        ) -> Progress<Self>;

        /// End a suspended attempt: wait for everything it issued, then seal
        /// and return its receipt, with any fault that arrived meanwhile.
        /// Dropping a continuation retires it the same way.
        fn retire(&self, pending: Self::Continuation) -> (Self::Receipt, Option<Fault>);
    }
}

// ===========================================================================
// Captured results: decoded values and formatted fallback text
// ===========================================================================

/// The normalized value of one Range, including its static form.
///
/// Closed and Periodic forms have both ends, OpenAbove has only lower,
/// OpenBelow has only upper, and Open has neither. Lower is inclusive and
/// upper exclusive. A bounded upper end is at least its lower end; equality
/// describes an empty Range. Missing means unbounded, never unknown.
/// Endpoints use the signed I64 profile of [`Kind::Range`]. A producer
/// converting origin and extent must add them exactly before checking the
/// signed endpoint, without narrowing the extent first. If an endpoint does
/// not fit, the containing capture is [`Content::Unreadable`] with
/// [`Unshown::Range`]; it must not wrap, clamp or panic.
///
/// An Array domain is an ordered Tuple of these Range values, one per axis.
/// It has no separate opaque value kind. Held domains and domains obtained
/// without Array element readback use this same representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeValue {
    pub form: AxisKind,
    pub lower: Option<i64>,
    pub upper: Option<i64>,
}

/// A scalar decoded from a value's storage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Datum {
    Bool(bool),
    /// A source Int value, widened into i64 for readback (32-bit source
    /// Ints today). This does not prescribe source arithmetic width.
    /// Range endpoints belong to [`RangeValue`], not to this variant.
    Int(i64),
    Real(f64),
}

/// Accepted value data: decoded readback or captured descriptions, independent of storage and backend lifetimes.
///
/// This is the capture profile, not a replacement for [`Kinds`] or a
/// general representation for every language value. In particular, a
/// fiber's flattened component labels do not establish its canonical kind.
/// A captured value pairs this content with its producing kind tables.
///
/// Gap: additional readback capabilities, including Sum fiber decoding,
/// paged Array payloads and direct device-backed rendering.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Absent,
    /// An Optional whose payload is present, retaining nested presence.
    Present(Box<Content>),
    Scalar(Datum),
    String(String),
    Range(RangeValue),
    /// One fiber, with one value per component in storage order.
    Fiber {
        components: Vec<String>,
        values: Vec<Datum>,
    },
    /// One row per site in row-major order, with one value per component.
    /// Every axis is bounded (Closed or Periodic), and the number of rows
    /// is the product of the axis extents. The domain retains periodicity.
    Array {
        domain: Vec<RangeValue>,
        components: Vec<String>,
        sites: Vec<Vec<Datum>>,
    },
    /// An accepted domain without Array element readback. Its axes may be
    /// open; this does not imply that all elements can be materialized.
    ArraySummary(Vec<RangeValue>),
    /// Ordered Tuple members, each with its own readback capability.
    Tuple(Vec<Content>),
    /// Named Struct members in canonical kind order.
    Struct(Vec<(String, Content)>),
    /// A [`Kind::Sum`]'s active variant, with its payload's content where the
    /// variant has one. Inactive payloads are not captured.
    Variant {
        name: String,
        payload: Option<Box<Content>>,
    },
    Unreadable(Unshown),
}

/// Why a capture has no data for this part of a value.
/// A frontend may show it as unavailable; reading the description cannot
/// retry or expand the capture. Obtaining more data is an explicit action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unshown {
    /// This part was not obtained. In a description this includes scalar
    /// payloads, unknown Optional presence and an undetermined Array domain.
    /// It is not an assertion that the value is absent or unsupported.
    NotCaptured,
    /// Text storage, allocation or UTF-8 decoding did not yield a String.
    String,
    /// A Range payload or Array domain cannot be decoded within the
    /// declared signed endpoint profile.
    Range,
    /// A fiber, or an Array of fibers, whose storage cannot be decoded.
    Fiber,
}

/// The meaning of a text span. A frontend chooses its appearance; these
/// roles prescribe no color, font, terminal attribute or screen geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Heading,
    /// The headings of a table's columns.
    Columns,
    /// A command, option, component, view or value name that can be typed.
    Name,
    /// An argument placeholder such as DEMAND.
    Placeholder,
    /// An explanation, never a value.
    Summary,
    /// A label, such as a diagnostic location or line number.
    Label,
    /// The mark identifying the source a diagnostic is about.
    Failing,
}

/// Captured display text and its semantic role, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub ink: Option<Ink>,
}

/// Captured display text in span order. Formatting belongs to the producer;
/// a frontend may wrap or lay out this text without rewording diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub spans: Vec<Span>,
}

/// A passive borrow of an accepted value or description.
///
/// The root belongs to these exact producing tables, independently of
/// later program edits or expression registration. The producer retains
/// the schema and decoded content for as long as it retains this capture.
/// A borrow itself lasts only until the application can next be mutated.
/// Reading this view neither resolves against the current program nor
/// obtains values, reads storage or formats text.
///
/// Absent content means that no value data was captured; it is not Optional
/// absence, which is [`Content::Absent`]. An Array description whose domain
/// was obtained carries [`Content::ArraySummary`], even without held Array
/// elements. Tuple and Struct descriptions use the corresponding recursive
/// content with Array summaries in place. A member not obtained, including
/// unknown Optional presence or an undetermined domain, is
/// [`Content::Unreadable`] with [`Unshown::NotCaptured`]. Partial descriptions
/// must not invent scalar payloads, Optional presence or bounded endpoints.
/// This promises nothing about retaining or reading runtime-backed handles.
///
/// Gap: obtaining an unheld Optional's presence, an undetermined domain
/// such as an anonymous open Array's bounded endpoint, structured access to
/// authored rules, and source navigation from diagnostics.
pub struct CapturedValue<'a> {
    pub name: &'a str,
    pub kinds: &'a Kinds,
    pub kind: KindRef,
    /// The captured representation, when known. The root is valid in these
    /// exact immutable layout tables and fits `kind` under this capture's
    /// `kinds`. Both table/root pairs belong to the producing capture,
    /// independently of later program changes.
    ///
    /// `Some` records representation, not whether content is available.
    /// `None` performs no lookup or computation and permits no inferred
    /// storage width. Reading this metadata retains no runtime-backed value.
    pub layout: Option<(&'a Layouts, LayoutRef)>,
    pub version: Option<Version>,
    pub content: Option<&'a Content>,
}

/// The top-level values captured by one accepted outcome, in request order.
/// Indexed reads borrow existing captures and perform no work on the session.
pub trait CapturedValues {
    fn value_count(&self) -> usize;
    fn value(&self, index: usize) -> Option<CapturedValue<'_>>;
}

/// Whether the operation or observation this outcome describes succeeded.
/// This is established from its data, never from text or a span's role.
/// A successful operation may still report an unavailable watch. Failure
/// does not imply rollback: completed updates or script actions can stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeStatus {
    Succeeded,
    Failed,
}

/// One accepted outcome. Text is its complete formatted fallback, which
/// may combine values, inspection data, confirmations and diagnostics.
/// Typed renderings may be shown alongside it; their availability does not
/// authorize dropping other output. This facet gives no completeness promise
/// for replacing the whole fallback: a successful answer can include values
/// and failed watches, or script output not among the top-level values.
/// A frontend must not parse or subtract value lines to recover semantics.
///
/// Structured diagnostics remain captured by the producer. This text view
/// does not replace them or claim to be their machine-readable interface.
/// Gap: a shared projection of diagnostic codes, fields and source labels.
pub struct OutcomeView<'a> {
    pub status: OutcomeStatus,
    pub values: &'a dyn CapturedValues,
    /// The accepted report of an explicit inspection, when present. This
    /// does not repurpose supplier diagnostics as inspection data.
    pub inspection: Option<&'a Report>,
    pub text: &'a [Line],
}

/// A result's identity within one application instance. Frontends only
/// copy and compare it. Retention, reflow and document edits do not reuse it;
/// an identity from another application instance is not valid here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResultId(pub u64);

/// An accepted entry and its retained outcomes. Confirmation-only actions
/// have neither a result identity nor a current outcome. Original is
/// immutable and describes the submitted operation. Current is present
/// exactly when result is present; for a live result it describes the
/// latest accepted observation. It can fail without changing original's
/// success or implying the submitted operation was rolled back.
///
/// Original text is the full submitted response. Current text is the
/// result's chosen fallback, including observation-specific failure wording
/// for a live result; it need not equal the original command's wording.
pub struct ExchangeView<'a> {
    pub entry: &'a str,
    pub result: Option<ResultId>,
    pub original: OutcomeView<'a>,
    pub current: Option<OutcomeView<'a>>,
}

/// Retained accepted entries, oldest first. Indices are only valid within
/// the current borrow; a frontend uses [`ResultId`] across updates.
/// Eviction releases captures and makes their result identities inactive.
pub trait Outcomes {
    fn exchange_count(&self) -> usize;
    fn exchange(&self, index: usize) -> Option<ExchangeView<'_>>;
}

// ===========================================================================
// Application input: the shared editor and a frontend
// ===========================================================================

/// Freshness of an application's offered input state.
///
/// A frontend only copies and compares this token. It belongs to one
/// application instance and must not be reused with another. Changes to
/// either exposed buffer, its selections, availability or context, or the
/// completion offer invalidate it, regardless of which application entry
/// point made the change. Equal text does not restore an older revision.
/// Prompt purpose, pending replacement and its selected choice, result
/// selection, and derived draft-action availability also belong to this
/// context, regardless of which application entry point changes them.
/// Reading a view does not change its revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputRevision(pub u64);

/// One of the shared application's editing contexts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputTarget {
    /// The command or expression being composed, including a save-path
    /// prompt.
    Prompt,
    /// The available document draft.
    Document,
}

/// A selection in UTF-8 byte offsets, with its direction preserved.
///
/// The anchor stays fixed while the cursor moves. A collapsed selection
/// has equal positions. Requests may supply positions to be fitted;
/// selections returned by [`TextBuffer`] are canonical.
/// Any remembered column for vertical movement belongs to the editor, not
/// this description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: usize,
    pub cursor: usize,
}

/// Passive access to an existing editor buffer.
///
/// Text uses LF newlines. Selections are nonempty, ordered and disjoint,
/// and [`TextBuffer::primary`] identifies one of them. Returned positions
/// lie within the buffer on extended grapheme boundaries. These methods
/// neither edit the buffer nor consult a session, filesystem or execution
/// backend.
pub trait TextBuffer {
    fn text(&self) -> &str;
    fn selection_count(&self) -> usize;
    fn selection(&self, index: usize) -> Option<TextSelection>;
    fn primary(&self) -> usize;
}

/// A buffer and whether ordinary editing is currently available.
///
/// A modal choice, an operation in progress or an editor search can make a
/// buffer unavailable. A frontend can still read its text. Availability
/// does not imply that this is the frontend's focused widget.
pub struct InputBuffer<'a> {
    pub text: &'a dyn TextBuffer,
    pub editable: bool,
}

/// One completion offered by the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionChoice<'a> {
    pub text: &'a str,
    pub description: Option<&'a str>,
}

/// Passive access to an existing prompt-completion offer.
///
/// Choices are nonempty. A [`CompletionOffer`] identifies its selected
/// choice and its half-open UTF-8 replacement range in the prompt of the
/// same [`InputView`]. Labels, descriptions and ordering come from the
/// application. Reading them does not recompute completion or alter the
/// chosen item.
pub trait CompletionChoices {
    fn choice_count(&self) -> usize;
    fn choice(&self, index: usize) -> Option<CompletionChoice<'_>>;
}

/// A completion offer in one input revision.
///
/// The selected index is valid and the replacement range lies within the
/// offered prompt on grapheme boundaries. Acceptance inserts the indexed
/// choice into this range.
pub struct CompletionOffer<'a> {
    pub replacement: std::ops::Range<usize>,
    pub selected: usize,
    pub choices: &'a dyn CompletionChoices,
}

/// Borrowed input state of the shared application.
///
/// The revision covers both buffers and the completion offer. Every borrow
/// is valid only while the application is immutably borrowed. This
/// describes one active frontend; it is not a protocol for simultaneous
/// editing controllers.
///
/// Prompt purpose and pending decisions are given by [`InteractionView`],
/// never inferred from text.
pub struct InputView<'a> {
    pub revision: InputRevision,
    pub prompt: InputBuffer<'a>,
    pub document: Option<InputBuffer<'a>>,
    pub completion: Option<CompletionOffer<'a>>,
}

/// An editor operation, independent of physical keys or widget events.
///
/// None of these operations submits a command, applies a document or
/// evaluates a value. Input targeting an unavailable buffer is refused.
/// Replacement and selection positions are UTF-8 byte offsets in the
/// offered text; a frontend using other coordinates converts them before
/// making the request. All target operations obey the buffer's editable
/// flag. An absent document is unavailable. Completion operations target
/// the prompt and obey its availability too. An absent offer is unavailable;
/// an invalid index into a present offer is invalid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputAction {
    /// Insert at the buffer's current selections, using ordinary typing and
    /// undo grouping. CRLF and CR newlines become LF.
    Insert { target: InputTarget, text: String },
    /// Replace one half-open range as a separate undo step. The start must
    /// not exceed the end, and the end must not exceed the text length;
    /// these limits are checked before fitting either position.
    /// Positions within a grapheme fit to its beginning. Selections move
    /// with the edit. CRLF and CR newlines become LF.
    Replace {
        target: InputTarget,
        range: std::ops::Range<usize>,
        text: String,
    },
    /// Place selections without editing. At least one selection is required
    /// and primary must identify it. Positions fit to the buffer and to the
    /// beginning of a grapheme; selections that meet merge.
    Select {
        target: InputTarget,
        selections: Vec<TextSelection>,
        primary: usize,
    },
    /// Undo one step. Empty undo history is an accepted no-op.
    Undo(InputTarget),
    /// Redo one step. Empty redo history is an accepted no-op.
    Redo(InputTarget),
    /// Complete at the primary prompt cursor. No matches is an accepted
    /// no-op. A unique match may insert immediately. Multiple matches may
    /// both extend the common prefix and offer a menu.
    /// This may consult the accepted program and help tables, but executes
    /// no values.
    Complete,
    /// Insert this choice from the offer in the supplied revision.
    /// Acceptance consumes that offer and does not submit, even for a
    /// complete command.
    AcceptCompletion { index: usize },
}

/// An operation against the exact input state the frontend was shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRequest {
    pub revision: InputRevision,
    pub action: InputAction,
}

/// Whether the requested input operation was accepted.
///
/// Rejections change none of the requested editor, completion or undo
/// state. Before checking the
/// revision, an application may synchronize already accepted session
/// changes; a stale response can therefore accompany a newer view. An
/// unchanged synchronization must not itself invalidate an otherwise
/// current request. After synchronization, stale takes precedence over
/// other refusals. [`InputStatus::Unavailable`] and
/// [`InputStatus::Invalid`] leave the supplied revision current.
/// [`InputStatus::Stale`] requires a new call to [`Application::input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputStatus {
    Accepted,
    Stale,
    Unavailable,
    /// A replacement range, selection set, primary index or choice index
    /// was invalid for the offered state.
    Invalid,
}

// ===========================================================================
// Application interaction: shared submission and pending work
// ===========================================================================

/// What the current prompt edits. Text and selections remain in [`InputView`].
/// A prepared save contains an editable command, not a separate path buffer;
/// editing it into another command retains ordinary command semantics.
/// Submitting it restores the suspended prompt text, selections and undo
/// history on success and failure, even if the prepared command was edited
/// into another command. After successful save, a captured replacement entry
/// may then be submitted and consumed normally; failed save cannot execute
/// or consume that replacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptPurpose<'a> {
    Entry,
    PreparedSave {
        /// A document-replacement command waiting for a successful save.
        replacement: Option<&'a str>,
    },
}

/// How to resolve a pending replacement of an unsaved document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacementChoice {
    Save,
    Discard,
    Cancel,
}

/// A pending decision owned by the application. The command is descriptive;
/// the frontend answers the choice rather than executing that text itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replacement<'a> {
    pub command: &'a str,
    pub selected: ReplacementChoice,
}

/// One ongoing step operation within an application instance. Frontends copy
/// and compare this identity, preserving all its bits. It remains valid across
/// progress, is retired on finish, cancellation or supersession, and is never reused.
/// It is distinct from a result identity, input revision and runtime version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StepId(pub u64);

/// Accepted progress of the current ongoing step operation, borrowed without
/// advancing it. Completed updates never exceed the requested total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepProgress<'a> {
    pub id: StepId,
    pub entry: &'a str,
    pub completed: u64,
    pub requested: u64,
}

/// Which draft-bound actions may be requested in the offered context.
/// These flags are derived from application state; they promise neither
/// successful compilation nor filesystem or execution-backend support.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionAvailability {
    pub open_document: bool,
    pub submit_prompt: bool,
    pub apply_document: bool,
    pub choose_replacement: bool,
    pub cancel_prepared_prompt: bool,
    pub return_to_input: bool,
}

/// How much of each declaration's readout the document view shows: none,
/// its first line, or all of it on continuation rows that take no source
/// line number. Full is a presentation of the same outcome, not a request
/// for more of a value, such as every element of an Array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadoutMode {
    None,
    Compact,
    Full,
}

/// How the application presents its document. The application owns these
/// settings, so every frontend shows the same; a frontend owns geometry,
/// wrapping and alignment. Reopening the document keeps them; an
/// application starts with compact readouts and line numbers shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentPresentation {
    pub readouts: ReadoutMode,
    pub line_numbers: bool,
}

/// The captured readout of one showable declaration in the accepted document,
/// attached to its source line in the document draft.
///
/// `declaration` is a half-open range of UTF-8 byte offsets in the document
/// text of the [`InputView`] lent at the same [`InputRevision`]. Both ends lie
/// within that text on character boundaries; the first identifies the attached
/// source line. The range may cover just that line while editing. A frontend
/// aligns the readout with the range's first line.
///
/// `result` is drawn from the one space of [`ResultId`]s that exchanges use
/// and is never reused. It persists through refresh, presentation changes,
/// draft edits and line moves. Incomplete syntax and renaming in the draft
/// retain the row, its accepted name and its capture. Deleting its source line
/// hides the row; undo restores it with the same identity and capture. Applying
/// or replacing the accepted document retires its rows and establishes new
/// ones; no capture is carried over to a new accepted definition.
///
/// `current` is the latest capture of the accepted program's value of the
/// name. While the draft matches the accepted source it is refreshed, like
/// other result identities, only when visible through the application's
/// existing observations. While the draft differs, the capture is frozen:
/// neither editing nor refreshing evaluates it, even if the live run advances.
/// It is never an evaluation of draft text. Failed Apply preserves the rows
/// and captures. Readouts are separate from submitted exchanges and never
/// enter [`Outcomes`].
pub struct Readout<'a> {
    pub name: &'a str,
    pub declaration: std::ops::Range<usize>,
    pub result: ResultId,
    /// The latest accepted observation, absent until the first refresh.
    pub current: Option<OutcomeView<'a>>,
}

/// The draft's readouts in source order, borrowed without obtaining values.
/// Accepted source establishes the rows; edits move their source anchors
/// without parsing draft declarations or obtaining values. New draft bindings
/// gain readouts when applied. An application without an open document lends
/// none. Reading readouts and presentation is passive; the application updates
/// anchors at mutation and synchronization boundaries, never in frontend
/// painting. Indices are valid only within the borrow; [`ResultId`] persists
/// as [`Readout`] states.
pub trait Readouts {
    /// Whether the draft is the accepted source. While it is not, every
    /// readout retains its last applied capture. A frontend marks the
    /// readouts as those of the applied document.
    fn applied(&self) -> bool;
    fn readout_count(&self) -> usize;
    fn readout(&self, index: usize) -> Option<Readout<'_>>;
}

/// Passive interaction state of the same application that owns [`InputView`].
/// Its revision equals the input revision when borrowed without an intervening
/// mutation. Purpose and pending decisions are never inferred from display text.
/// This view introduces no second draft, command queue or execution model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractionView<'a> {
    pub revision: InputRevision,
    pub prompt: PromptPurpose<'a>,
    pub replacement: Option<Replacement<'a>>,
    pub step: Option<StepProgress<'a>>,
    /// A selected result which may currently prevent ordinary editing.
    pub selected_result: Option<ResultId>,
    pub presentation: DocumentPresentation,
    pub available: InteractionAvailability,
}

/// How submission handles an incomplete source entry. Both modes retain
/// completion handling and the unsaved-document replacement guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitMode {
    /// Continue an incomplete entry with a newline rather than executing it.
    Normal,
    /// Submit the text as written, including any incompleteness diagnostic.
    AsWritten,
}

/// A semantic request to the application, independent of frontend keys/layout.
///
/// Draft-bound requests synchronize accepted source, check InputRevision, then
/// check availability before their requested effects. Stale takes precedence.
/// Rejection leaves requested edits, undo, submission and external effects
/// untouched; synchronization may reveal newer already-accepted source.
/// Every accepted draft-bound action invalidates its input revision even if
/// text is unchanged. An unchanged synchronization does not invalidate it.
///
/// Step requests instead name the ongoing operation. A cancellation issued
/// before a progress update must still stop that step; a retired identity
/// cannot affect its successor. No input revision or per-slice ticket is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplicationAction {
    /// Make the retained document draft available, preserving its edits and
    /// the unfinished prompt, selections and undo history.
    OpenDocument { revision: InputRevision },
    /// Submit through the shared application preflight and answer acceptance.
    /// An active completion is accepted first, without submission, except
    /// that an already-matching offered command can proceed. Normal mode
    /// continues incomplete source. Direct interactive replacement of an
    /// unsaved document must offer its replacement decision first and cannot
    /// replace it until Save succeeds or Discard is chosen; Cancel preserves
    /// it. Commands inside a script retain their separate command semantics.
    /// Submission of a prepared save restores its suspended prompt as
    /// [`PromptPurpose`] states. Acceptance need not produce an outcome.
    SubmitPrompt {
        revision: InputRevision,
        mode: SubmitMode,
    },
    /// Apply the retained document without replacing the unfinished prompt,
    /// its selections or undo history. A failed Apply keeps the accepted run
    /// and edited draft. Apply does not save or hide the document.
    ApplyDocument { revision: InputRevision },
    /// Advance at most one existing step slice, never start another operation.
    /// The driver schedules at most one continuation at a time. Duplicate
    /// requests for an active identity may advance further slices within the
    /// already-requested total; requests after completion are stale.
    ContinueStep { step: StepId },
    /// Stop this operation at its last accepted slice and capture its normal
    /// cancellation outcome. This is not rollback of completed slices or
    /// interruption of synchronous compilation, evaluation or a launch.
    CancelStep { step: StepId },
    /// Save writes the draft without applying it. A failed save does not
    /// replace the document; an untitled save prepares the prompt for a path.
    /// Only successful save continues the captured replacement command.
    /// Discard authorizes replacement without saving, not eager deletion of
    /// the draft. A failed replacement keeps the accepted document and edited
    /// draft, including after Discard. Cancel keeps the document and draft.
    ChooseReplacement {
        revision: InputRevision,
        choice: ReplacementChoice,
    },
    /// Cancel a prepared save and its pending replacement, restoring the
    /// suspended prompt. This does not clear an ordinary entry or cancel work.
    CancelPreparedPrompt { revision: InputRevision },
    /// Leave result selection, restoring the unchanged editing context.
    ReturnToInput { revision: InputRevision },
    /// Change how the document is presented. Every frontend's command for
    /// it, such as a terminal's `/doc results compact`, is this action. It
    /// is available at any current revision, with or without a document or
    /// a pending decision, and changes the settings alone: buffers,
    /// selections, undo, pending decisions and the step under way are kept,
    /// and nothing is computed. Like every draft-bound action it is checked
    /// for staleness first, and once accepted it invalidates the revision
    /// even when the settings are unchanged.
    SetDocumentPresentation {
        revision: InputRevision,
        presentation: DocumentPresentation,
    },
}

/// Whether a semantic action was accepted. Acceptance is not a claim that
/// compilation, execution or saving succeeded: those outcomes use the same
/// retained results, diagnostics and feedback as other application actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionStatus {
    Accepted,
    /// Accepted with a request to leave the session. The frontend handles its
    /// own lifecycle; this is not a promise to close a browser tab or window.
    Exit,
    /// The input revision or step identity no longer names the offered state.
    Stale,
    /// The revision is current but that action is unavailable in this context.
    Unavailable,
}

/// The shared application's editing and captured results, consumed by a frontend.
///
/// The application remains the sole owner of editing, undo and completion.
/// [`Application::input`] is passive. [`Application::edit`] uses the same
/// editor and completion operations as other application inputs. Every
/// accepted request invalidates its revision, even if no text changed, so
/// an offer cannot be accepted twice.
///
/// Accepted results and confirmation text are passive captures. Refresh is
/// an explicit request for the given visible result identities, those of
/// exchanges and of readouts alike, using the application's existing
/// observations for both; painting and getters never refresh or reconcile.
/// An observation alone changes no [`InputRevision`], result identity or
/// readout range. Showing no readouts, or changing the presentation, adds no
/// demand, and a full readout renders the outcome already captured.
/// Refresh may launch computation and read storage for the given identities.
/// A refresh failure becomes that result's current outcome rather than a
/// separate returned error. Duplicate and expired identities are harmless;
/// hidden results add no observation demand through this call. Refresh reports
/// whether a current outcome changed, an exchange's or a readout's, leaves
/// originals intact, and preserves [`InputRevision`] unless the accepted
/// source changed.
///
/// Interaction views are passive. Semantic actions share submission, Apply,
/// decision handling and bounded step control with every other frontend.
/// A driver must yield between step continuations to admit cancellation;
/// the contract gives no hard cancellation latency or mid-call preemption.
///
/// Gap: filesystem/persistence capabilities, richer navigation and search,
/// and source editing during an ongoing synchronous operation.
pub trait Application {
    fn interaction(&self) -> InteractionView<'_>;
    fn act(&mut self, action: ApplicationAction) -> ActionStatus;
    fn input(&self) -> InputView<'_>;
    fn edit(&mut self, request: InputRequest) -> InputStatus;
    fn outcomes(&self) -> &dyn Outcomes;
    fn readouts(&self) -> &dyn Readouts;
    /// Current action confirmation, captured once when accepted. It may be
    /// present without any result identity and follows input dismissal.
    fn feedback(&self) -> &[Line];
    fn refresh(&mut self, visible: &[ResultId]) -> bool;
}

// Well-formedness checks and all other implementations.
mod checks;

#[cfg(test)]
mod tests;
