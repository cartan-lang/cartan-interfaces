//! Implementations of the contract types: accessors and structural
//! validation.

use super::backend::{
    Backend, Cause, CodeRefusal, DeviceEvent, Entries, Fault, Prepared, RunOperation,
    SettlementFailure, Submitted,
};
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

impl<V, F> execution::Entry<'_, V, F> {
    pub fn snapshot(&self) -> &execution::Snapshot<V, F> {
        match self {
            Self::Borrowed(snapshot) => snapshot,
            Self::Owned(snapshot) => snapshot,
        }
    }
}

impl<'a, V, F> From<&'a execution::Snapshot<V, F>> for execution::Entry<'a, V, F> {
    fn from(snapshot: &'a execution::Snapshot<V, F>) -> Self {
        Self::Borrowed(snapshot)
    }
}

// Kinds: logical value structure

impl Field {
    /// The scalar count of one field element.
    pub fn scalars(self) -> u64 {
        match self {
            Field::Real => 1,
            Field::Rational | Field::Complex => 2,
        }
    }
}

impl Kinds {
    /// Return the fiber's reference, adding a definition only if none exists.
    pub fn fiber(&mut self, fiber: Fiber) -> FiberRef {
        let found = self.fibers.iter().position(|known| *known == fiber);
        let place = found.unwrap_or_else(|| {
            self.fibers.push(fiber);
            self.fibers.len() - 1
        });
        FiberRef(place as u32)
    }

    /// Return the kind's reference, adding a definition only if none exists.
    pub fn define(&mut self, kind: Kind) -> KindRef {
        let found = self.kinds.iter().position(|known| *known == kind);
        let place = found.unwrap_or_else(|| {
            self.kinds.push(kind);
            self.kinds.len() - 1
        });
        KindRef(place as u32)
    }

    pub fn get(&self, kind: KindRef) -> Option<&Kind> {
        self.kinds.get(kind.0 as usize)
    }

    pub fn get_fiber(&self, fiber: FiberRef) -> Option<&Fiber> {
        self.fibers.get(fiber.0 as usize)
    }

    /// The fiber's immediate constituent references.
    fn parts(fiber: &Fiber) -> Vec<FiberRef> {
        match fiber {
            Fiber::Product(members) => members.iter().map(|(_, fiber)| *fiber).collect(),
            Fiber::Sum(variants) => variants.iter().filter_map(|(_, fiber)| *fiber).collect(),
            _ => Vec::new(),
        }
    }

    /// The kind's immediate constituent kind references: a Sum's payloads in
    /// declared order, skipping variants without one.
    fn children(kind: &Kind) -> Vec<KindRef> {
        match kind {
            Kind::Optional(inner) => vec![*inner],
            Kind::Struct(members) => members.iter().map(|(_, kind)| *kind).collect(),
            Kind::Tuple(positions) => positions.clone(),
            Kind::Sum(variants) => variants.iter().filter_map(|(_, kind)| *kind).collect(),
            Kind::String | Kind::Range(_) | Kind::Fiber(_) | Kind::Array { .. } => Vec::new(),
        }
    }

    /// Whether a Sum's roster has at least two variants, none named twice.
    fn roster<T>(variants: &[(String, T)]) -> bool {
        let mut names = HashSet::new();
        variants.len() >= 2 && variants.iter().all(|(name, _)| names.insert(name))
    }

    /// Validate the tables. Each checked table contains unique definitions,
    /// so equal references denote the same represented fiber or kind.
    pub fn check(&self) -> Result<(), KindDefect> {
        let mut seen = HashSet::new();
        for (index, fiber) in self.fibers.iter().enumerate() {
            let at = FiberRef(index as u32);
            for names in Self::parts(fiber) {
                if names.0 as usize >= index {
                    return Err(KindDefect::FiberNotYetStated { at, names });
                }
            }
            let malformed = match fiber {
                Fiber::Vector { count, .. } => *count == 0,
                Fiber::Sum(variants) => !Self::roster(variants),
                _ => false,
            };
            if malformed {
                return Err(KindDefect::Malformed { at });
            }
            if !seen.insert(fiber) {
                let first = self.fibers.iter().position(|known| known == fiber);
                return Err(KindDefect::FiberStatedTwice {
                    first: FiberRef(first.unwrap_or(index) as u32),
                    again: at,
                });
            }
        }
        let mut seen = HashSet::new();
        for (index, kind) in self.kinds.iter().enumerate() {
            let at = KindRef(index as u32);
            if let Kind::Fiber(names) | Kind::Array { element: names, .. } = kind {
                if names.0 as usize >= self.fibers.len() {
                    let names = *names;
                    return Err(KindDefect::UnknownFiber { at, names });
                }
            }
            for names in Self::children(kind) {
                if names.0 as usize >= index {
                    return Err(KindDefect::NotYetStated { at, names });
                }
            }
            if let Kind::Optional(inner) = kind {
                if matches!(self.kinds[inner.0 as usize], Kind::Optional(_)) {
                    return Err(KindDefect::NestedOptional { at });
                }
            }
            if let Kind::Sum(variants) = kind {
                if !Self::roster(variants) {
                    return Err(KindDefect::MalformedKind { at });
                }
            }
            if !seen.insert(kind) {
                let first = self.kinds.iter().position(|known| known == kind);
                return Err(KindDefect::StatedTwice {
                    first: KindRef(first.unwrap_or(index) as u32),
                    again: at,
                });
            }
        }
        Ok(())
    }

    /// The scalar count of each fiber. An entry is `None` if storage is
    /// unspecified or the count exceeds 64 bits.
    ///
    /// Gap: storage for `SO2`, `SO3`, `Mat`, `Form` and `Metric` is
    /// unspecified. Ports containing these fibers are rejected as
    /// unsupported.
    fn fiber_scalars(&self) -> Vec<Option<u64>> {
        let mut counts: Vec<Option<u64>> = Vec::with_capacity(self.fibers.len());
        for fiber in &self.fibers {
            let parts = Self::parts(fiber)
                .iter()
                .try_fold(0u64, |sum, part| sum.checked_add(counts[part.0 as usize]?));
            let count = match fiber {
                Fiber::Bool | Fiber::Int | Fiber::Real => Some(1),
                Fiber::Rational | Fiber::Complex => Some(2),
                Fiber::Color => Some(4),
                Fiber::Vector { over, count } => over.scalars().checked_mul(u64::from(*count)),
                Fiber::Sum(_) => parts.and_then(|payloads| payloads.checked_add(1)),
                Fiber::Product(_) => parts,
                Fiber::SO2
                | Fiber::SO3
                | Fiber::Mat { .. }
                | Fiber::Form { .. }
                | Fiber::Metric { .. } => None,
            };
            counts.push(count);
        }
        counts
    }

    /// The scalar count per element of each kind, derived once for the table.
    /// An entry is `None` if it contains an unsupported fiber or exceeds 64
    /// bits.
    ///
    /// The tables must be validated first.
    pub fn scalar_counts(&self) -> Vec<Option<u64>> {
        let fibers = self.fiber_scalars();
        let mut counts: Vec<Option<u64>> = Vec::with_capacity(self.kinds.len());
        for kind in &self.kinds {
            let members = |counts: &Vec<Option<u64>>| {
                Self::children(kind)
                    .iter()
                    .try_fold(0u64, |sum, kind| sum.checked_add(counts[kind.0 as usize]?))
            };
            let count = match kind {
                Kind::Range(form) => Some(u64::from(form.endpoint_count())),
                Kind::Fiber(fiber) | Kind::Array { element: fiber, .. } => fibers[fiber.0 as usize],
                // the tag, then every payload
                Kind::Sum(_) => members(&counts).and_then(|payloads| payloads.checked_add(1)),
                _ => members(&counts),
            };
            counts.push(count);
        }
        counts
    }

    /// The shape-field count of each kind, derived once for the table. An
    /// entry is `None` if the count exceeds 64 bits.
    pub fn shape_field_counts(&self) -> Vec<Option<u64>> {
        let mut counts: Vec<Option<u64>> = Vec::with_capacity(self.kinds.len());
        for kind in &self.kinds {
            let members = |counts: &Vec<Option<u64>>| {
                Self::children(kind)
                    .iter()
                    .try_fold(0u64, |sum, kind| sum.checked_add(counts[kind.0 as usize]?))
            };
            let count = match kind {
                Kind::Fiber(_) | Kind::Range(_) => Some(0),
                Kind::String | Kind::Array { .. } => Some(1),
                Kind::Optional(_) => members(&counts).and_then(|inner| inner.checked_add(1)),
                Kind::Struct(_) | Kind::Tuple(_) | Kind::Sum(_) => members(&counts),
            };
            counts.push(count);
        }
        counts
    }

    /// Shape fields in port order: Optional presence before its inner fields,
    /// an Array domain, and Struct or Tuple member fields or Sum payload
    /// fields in order. A Sum's tag has none.
    ///
    /// Repeated kinds expand to their full field sequence. Check
    /// `shape_field_counts` before expansion. Constituents without shape
    /// fields are skipped.
    pub fn shape_fields(&self, kind: KindRef) -> Vec<ShapeField> {
        let counts = self.shape_field_counts();
        let mut fields = Vec::new();
        self.push_shape_fields(kind, &counts, &mut fields);
        fields
    }

    fn push_shape_fields(
        &self,
        kind: KindRef,
        counts: &[Option<u64>],
        fields: &mut Vec<ShapeField>,
    ) {
        if counts.get(kind.0 as usize) == Some(&Some(0)) {
            return;
        }
        match self.get(kind) {
            Some(Kind::String) => fields.push(ShapeField::EncodedLength),
            Some(Kind::Array { axes, .. }) => fields.push(ShapeField::Domain { rank: axes.len() }),
            Some(Kind::Optional(inner)) => {
                fields.push(ShapeField::Presence);
                self.push_shape_fields(*inner, counts, fields);
            }
            Some(kind @ (Kind::Struct(_) | Kind::Tuple(_) | Kind::Sum(_))) => {
                for member in Self::children(kind) {
                    self.push_shape_fields(member, counts, fields);
                }
            }
            Some(Kind::Fiber(_) | Kind::Range(_)) | None => {}
        }
    }

    /// Compare kinds across validated tables. Each kind or fiber pair is
    /// compared once, independently of how often it is shared.
    pub fn same(&self, kind: KindRef, other: &Kinds, theirs: KindRef) -> bool {
        let mut known = Compared::default();
        self.same_kind(kind, other, theirs, &mut known)
    }

    fn same_kind(
        &self,
        kind: KindRef,
        other: &Kinds,
        theirs: KindRef,
        known: &mut Compared,
    ) -> bool {
        if let Some(answer) = known.kinds.get(&(kind, theirs)) {
            return *answer;
        }
        let (Some(mine), Some(yours)) = (self.get(kind), other.get(theirs)) else {
            return false;
        };
        let names = |members: &[(String, KindRef)]| -> Vec<String> {
            members.iter().map(|(name, _)| name.clone()).collect()
        };
        let alike = match (mine, yours) {
            (Kind::String, Kind::String) => true,
            (Kind::Range(a), Kind::Range(b)) => a == b,
            (Kind::Fiber(a), Kind::Fiber(b)) => self.same_fiber(*a, other, *b, known),
            (
                Kind::Array { element: a, axes },
                Kind::Array {
                    element: b,
                    axes: theirs,
                },
            ) => axes == theirs && self.same_fiber(*a, other, *b, known),
            (Kind::Optional(_), Kind::Optional(_)) | (Kind::Tuple(_), Kind::Tuple(_)) => true,
            (Kind::Struct(a), Kind::Struct(b)) => names(a) == names(b),
            (Kind::Sum(a), Kind::Sum(b)) => head(a) == head(b),
            _ => false,
        };
        let (a, b) = (Self::children(mine), Self::children(yours));
        let answer = alike
            && a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(a, b)| self.same_kind(*a, other, *b, known));
        known.kinds.insert((kind, theirs), answer);
        answer
    }

    fn same_fiber(
        &self,
        fiber: FiberRef,
        other: &Kinds,
        theirs: FiberRef,
        known: &mut Compared,
    ) -> bool {
        if let Some(answer) = known.fibers.get(&(fiber, theirs)) {
            return *answer;
        }
        let (Some(mine), Some(yours)) = (self.get_fiber(fiber), other.get_fiber(theirs)) else {
            return false;
        };
        let alike = match (mine, yours) {
            (Fiber::Product(a), Fiber::Product(b)) => a
                .iter()
                .map(|(name, _)| name)
                .eq(b.iter().map(|(name, _)| name)),
            (Fiber::Sum(a), Fiber::Sum(b)) => head(a) == head(b),
            (plain, theirs) => plain == theirs,
        };
        let (a, b) = (Self::parts(mine), Self::parts(yours));
        let answer = alike
            && a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(a, b)| self.same_fiber(*a, other, *b, known));
        known.fibers.insert((fiber, theirs), answer);
        answer
    }
}

/// A Sum's roster without its payloads' identities: each variant's name and
/// whether it has a payload, which the comparison of payloads then follows.
fn head<T>(variants: &[(String, Option<T>)]) -> Vec<(&str, bool)> {
    variants
        .iter()
        .map(|(name, payload)| (name.as_str(), payload.is_some()))
        .collect()
}

/// Pairs already compared by `Kinds::same`.
#[derive(Default)]
struct Compared {
    kinds: HashMap<(KindRef, KindRef), bool>,
    fibers: HashMap<(FiberRef, FiberRef), bool>,
}

// Layouts: physical value representation

impl Scalar {
    /// Whether this scalar can store the given primitive.
    pub fn stores(self, primitive: Primitive) -> bool {
        match primitive {
            Primitive::Bool => self == Scalar::I32,
            Primitive::Int => matches!(self, Scalar::I32 | Scalar::I64),
            Primitive::Real => matches!(self, Scalar::F32 | Scalar::F64),
        }
    }

    pub fn bytes(self) -> u32 {
        match self {
            Scalar::I32 | Scalar::F32 => 4,
            Scalar::I64 | Scalar::F64 => 8,
        }
    }
}

impl Kinds {
    /// A kind written as a document would write it.
    pub fn notation(&self, kind: KindRef) -> String {
        match self.get(kind) {
            Some(Kind::String) => "String".into(),
            Some(Kind::Range(form)) => format!("Range<{}>", form.notation()),
            Some(Kind::Fiber(fiber)) => self.fiber_notation(*fiber),
            Some(Kind::Array { element, axes }) => {
                let element = self.fiber_notation(*element);
                if axes.iter().all(|axis| *axis == AxisKind::Closed) {
                    format!("Array<{element}, {}>", axes.len())
                } else {
                    let axes: Vec<&str> = axes.iter().map(|axis| axis.notation()).collect();
                    format!("Array<{element}, [{}]>", axes.join(", "))
                }
            }
            Some(Kind::Optional(inner)) => format!("{}|None", self.notation(*inner)),
            Some(Kind::Struct(members)) => {
                let members: Vec<String> = members
                    .iter()
                    .map(|(name, kind)| format!("{name}: {}", self.notation(*kind)))
                    .collect();
                format!("{{{}}}", members.join(", "))
            }
            Some(Kind::Tuple(positions)) => {
                let positions: Vec<String> =
                    positions.iter().map(|kind| self.notation(*kind)).collect();
                format!("[{}]", positions.join(", "))
            }
            Some(Kind::Sum(variants)) => {
                let variants: Vec<String> = variants
                    .iter()
                    .map(|(name, payload)| match payload {
                        Some(kind) => format!("{name}: {}", self.notation(*kind)),
                        None => name.clone(),
                    })
                    .collect();
                format!("{{{}}}", variants.join(" | "))
            }
            None => "?".to_string(),
        }
    }

    /// A fiber written as a document would write it.
    pub fn fiber_notation(&self, fiber: FiberRef) -> String {
        let field = |field: &Field| match field {
            Field::Real => "Real",
            Field::Rational => "Rational",
            Field::Complex => "Complex",
        };
        match self.get_fiber(fiber) {
            Some(Fiber::Bool) => "Bool".to_string(),
            Some(Fiber::Int) => "Int".to_string(),
            Some(Fiber::Real) => "Real".to_string(),
            Some(Fiber::Rational) => "Rational".to_string(),
            Some(Fiber::Complex) => "Complex".to_string(),
            Some(Fiber::Color) => "Color".to_string(),
            Some(Fiber::Vector { over, count }) => format!("Vector<{}, {count}>", field(over)),
            Some(Fiber::SO2) => "SO2".to_string(),
            Some(Fiber::SO3) => "SO3".to_string(),
            Some(Fiber::Mat { rows, columns }) => format!("Mat<{rows}, {columns}>"),
            Some(Fiber::Form { degree, dimension }) => format!("Form<{degree}, {dimension}>"),
            Some(Fiber::Metric { dimension }) => format!("Metric<{dimension}>"),
            Some(Fiber::Product(members)) => {
                let members: Vec<String> = members
                    .iter()
                    .map(|(name, fiber)| format!("{name}: {}", self.fiber_notation(*fiber)))
                    .collect();
                format!("({})", members.join(", "))
            }
            Some(Fiber::Sum(variants)) => {
                let variants: Vec<String> = variants
                    .iter()
                    .map(|(name, payload)| match payload {
                        Some(fiber) => format!("{name}: {}", self.fiber_notation(*fiber)),
                        None => name.clone(),
                    })
                    .collect();
                format!("({})", variants.join(" | "))
            }
            None => "?".to_string(),
        }
    }
}

impl AxisKind {
    /// The number of finite endpoints in this Range form's payload.
    pub fn endpoint_count(self) -> u32 {
        match self {
            AxisKind::Closed | AxisKind::Periodic => 2,
            AxisKind::OpenBelow | AxisKind::OpenAbove => 1,
            AxisKind::Open => 0,
        }
    }

    /// The axis form written as a document would write it.
    pub fn notation(self) -> &'static str {
        match self {
            AxisKind::Closed => "0..n",
            AxisKind::OpenBelow => "..n",
            AxisKind::OpenAbove => "0..",
            AxisKind::Open => "..",
            AxisKind::Periodic => "..0..n",
        }
    }
}

impl Datum {
    /// The scalar in Cartan notation. Finite Reals keep a fractional
    /// part or an exponent so they can be distinguished from Ints.
    pub fn notation(self) -> String {
        match self {
            Datum::Bool(value) => value.to_string(),
            Datum::Int(value) => value.to_string(),
            Datum::Real(value) => real_notation(value),
        }
    }
}

fn real_notation(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.into();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .into();
    }
    let scientific = format!("{value:.5e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        return format!("{mantissa}e{exponent}");
    }
    let decimals = (5 - exponent).max(1) as usize;
    let fixed = format!("{value:.decimals$}");
    let trimmed = fixed.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.into()
    }
}

impl RangeValue {
    /// The Range written as a document would write it.
    pub fn notation(&self) -> String {
        let lower = self.lower.map(|x| x.to_string()).unwrap_or_default();
        // Keep the past-last Int32 endpoint expressible in source syntax.
        let upper = match self.upper {
            Some(x) if x == i64::from(i32::MAX) + 1 => format!("={}", i32::MAX),
            Some(x) => x.to_string(),
            None => String::new(),
        };
        let periodic = if self.form == AxisKind::Periodic {
            ".."
        } else {
            ""
        };
        format!("{periodic}{lower}..{upper}")
    }

    /// An Array domain written as a document would write it.
    pub fn domain_notation(axes: &[RangeValue]) -> String {
        let axes: Vec<_> = axes.iter().map(RangeValue::notation).collect();
        format!("[{}]", axes.join(", "))
    }
}

impl Content {
    /// The value written as a document would write it. An Array is its
    /// domain, then one line per site in row-major order.
    pub fn notation(&self) -> String {
        match self {
            Content::Absent => "absent".into(),
            Content::Present(value) => format!("present({})", value.notation()),
            Content::Variant { name, payload } => match payload {
                Some(payload) => format!("{name}({})", payload.notation()),
                None => name.clone(),
            },
            Content::Scalar(value) => value.notation(),
            Content::String(value) => string_notation(value),
            Content::Range(range) => range.notation(),
            Content::Fiber { components, values } => product_notation(components, values),
            Content::Tuple(members) => {
                let members: Vec<_> = members.iter().map(Content::notation).collect();
                format!("[{}]", members.join(", "))
            }
            Content::Struct(members) => {
                let members: Vec<_> = members
                    .iter()
                    .map(|(name, value)| format!("{name}: {}", value.notation()))
                    .collect();
                format!("{{{}}}", members.join(", "))
            }
            Content::ArraySummary(axes) => {
                format!("domain {}", RangeValue::domain_notation(axes))
            }
            Content::Array {
                domain,
                components,
                sites,
            } => {
                let mut result = format!("domain {}", RangeValue::domain_notation(domain));
                for site in sites {
                    result.push('\n');
                    result.push_str(&Content::site_notation(components, site));
                }
                result
            }
            Content::Unreadable(_) => "<unavailable>".into(),
        }
    }

    /// One Array site. A single component is written as a bare scalar.
    pub fn site_notation(components: &[String], values: &[Datum]) -> String {
        if let ([_], [value]) = (components, values) {
            return value.notation();
        }
        product_notation(components, values)
    }

    /// What a session answers for a named value of the given kind:
    /// `label: KIND = VALUE`, or `label: KIND  (domain DOMAIN)` where an
    /// Array's elements were not read. A multiline label is shown as `result`.
    pub fn statement(&self, label: &str, kind: &str) -> String {
        let label = if label.contains(['\n', '\r']) {
            "result"
        } else {
            label
        };
        match self {
            Content::ArraySummary(_) => format!("{label}: {kind}  ({})", self.notation()),
            _ => format!("{label}: {kind} = {}", self.notation()),
        }
    }
}

fn product_notation(components: &[String], values: &[Datum]) -> String {
    let members: Vec<_> = components
        .iter()
        .zip(values)
        .map(|(name, value)| format!("{name}: {}", value.notation()))
        .collect();
    format!("({})", members.join(", "))
}

fn string_notation(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + 2);
    text.push('"');
    for c in value.chars() {
        match c {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            '\x08' => text.push_str("\\b"),
            '\x0c' => text.push_str("\\f"),
            '\0'..='\x1f' => text.push_str(&format!("\\u{:04x}", c as u32)),
            c => text.push(c),
        }
    }
    text.push('"');
    text
}

impl Layouts {
    /// Return the layout's reference, adding a definition only if none
    /// exists.
    pub fn define(&mut self, layout: Layout) -> LayoutRef {
        let found = self.definitions.iter().position(|known| *known == layout);
        let place = found.unwrap_or_else(|| {
            self.definitions.push(layout);
            self.definitions.len() - 1
        });
        LayoutRef(place as u32)
    }

    pub fn get(&self, layout: LayoutRef) -> Option<&Layout> {
        self.definitions.get(layout.0 as usize)
    }

    /// Compare layouts across tables. Each pair of layouts is compared once,
    /// however often it is shared.
    pub fn same(&self, layout: LayoutRef, other: &Layouts, theirs: LayoutRef) -> bool {
        self.same_layout(layout, other, theirs, &mut HashMap::new())
    }

    fn same_layout(
        &self,
        layout: LayoutRef,
        other: &Layouts,
        theirs: LayoutRef,
        known: &mut HashMap<(LayoutRef, LayoutRef), bool>,
    ) -> bool {
        if let Some(answer) = known.get(&(layout, theirs)) {
            return *answer;
        }
        let alike = match (self.get(layout), other.get(theirs)) {
            (Some(Layout::Utf8), Some(Layout::Utf8)) => true,
            (Some(Layout::Scalar(a)), Some(Layout::Scalar(b))) => a == b,
            (Some(Layout::Group(a)), Some(Layout::Group(b))) => {
                a.len() == b.len()
                    && a.iter().zip(b).all(|(a, b)| {
                        a.plane == b.plane
                            && a.offset == b.offset
                            && self.same_layout(a.layout, other, b.layout, known)
                    })
            }
            (
                Some(Layout::Repeat {
                    part: a,
                    count: a_count,
                    plane_step: a_plane,
                    offset_step: a_offset,
                }),
                Some(Layout::Repeat {
                    part: b,
                    count: b_count,
                    plane_step: b_plane,
                    offset_step: b_offset,
                }),
            ) => {
                a_count == b_count
                    && a_plane == b_plane
                    && a_offset == b_offset
                    && self.same_layout(*a, other, *b, known)
            }
            (Some(Layout::Array(a)), Some(Layout::Array(b)))
            | (Some(Layout::Optional(a)), Some(Layout::Optional(b))) => {
                self.same_layout(*a, other, *b, known)
            }
            _ => false,
        };
        known.insert((layout, theirs), alike);
        alike
    }

    fn children(layout: &Layout) -> Vec<LayoutRef> {
        match layout {
            Layout::Utf8 | Layout::Scalar(_) => Vec::new(),
            Layout::Group(parts) => parts.iter().map(|part| part.layout).collect(),
            Layout::Repeat { part, .. } => vec![*part],
            Layout::Array(inner) | Layout::Optional(inner) => vec![*inner],
        }
    }

    /// Validate the table and derive layout properties. Each layout is
    /// limited to `most_planes`, the number of available storage regions.
    pub fn measure(&self, most_planes: u32) -> Result<Measures, LayoutDefect> {
        let mut measures = Measures {
            planes: Vec::new(),
            facts: Vec::new(),
            spans: Vec::new(),
        };
        let mut seen = HashSet::new();
        for (index, layout) in self.definitions.iter().enumerate() {
            let at = LayoutRef(index as u32);
            let too_large = LayoutDefect::TooLarge { at };
            for names in Self::children(layout) {
                if names.0 as usize >= index {
                    return Err(LayoutDefect::NotYetStated { at, names });
                }
            }
            let (facts, spans) = match layout {
                Layout::Utf8 => (1, vec![(0, 1)]),
                Layout::Scalar(scalar) => (0, vec![(0, scalar.bytes())]),
                Layout::Group(parts) => self.group(at, parts, &measures, most_planes)?,
                Layout::Repeat {
                    part,
                    count,
                    plane_step,
                    offset_step,
                } => {
                    let inner = &measures.spans[part.0 as usize];
                    let facts = measures.facts[part.0 as usize]
                        .checked_mul(u64::from(*count))
                        .ok_or(too_large)?;
                    let spans = repeat(inner, *count, *plane_step, *offset_step, most_planes);
                    (
                        facts,
                        spans.map_err(|overlap| {
                            if overlap {
                                LayoutDefect::CopiesOverlap { at }
                            } else {
                                too_large
                            }
                        })?,
                    )
                }
                Layout::Array(element) => {
                    if measures.facts[element.0 as usize] != 0 {
                        return Err(LayoutDefect::FactsInElement { at });
                    }
                    (1, measures.spans[element.0 as usize].clone())
                }
                Layout::Optional(inner) => {
                    let facts = measures.facts[inner.0 as usize].checked_add(1);
                    (
                        facts.ok_or(too_large)?,
                        measures.spans[inner.0 as usize].clone(),
                    )
                }
            };
            if !seen.insert(layout) {
                let first = self.definitions.iter().position(|known| known == layout);
                return Err(LayoutDefect::StatedTwice {
                    first: LayoutRef(first.unwrap_or(index) as u32),
                    again: at,
                });
            }
            measures.planes.push(spans.len() as u32);
            measures.facts.push(facts);
            measures.spans.push(spans);
        }
        Ok(measures)
    }

    fn group(
        &self,
        at: LayoutRef,
        parts: &[Part],
        measures: &Measures,
        most_planes: u32,
    ) -> Result<(u64, Vec<(u32, u32)>), LayoutDefect> {
        let too_large = LayoutDefect::TooLarge { at };
        let mut facts = 0u64;
        let mut placed: Vec<(u32, u32, u32, u32)> = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let place = part.layout.0 as usize;
            facts = facts.checked_add(measures.facts[place]).ok_or(too_large)?;
            for (plane, (start, end)) in measures.spans[place].iter().enumerate() {
                let plane = part.plane.0.checked_add(plane as u32).ok_or(too_large)?;
                let start = start.checked_add(part.offset).ok_or(too_large)?;
                let end = end.checked_add(part.offset).ok_or(too_large)?;
                if plane >= most_planes {
                    return Err(too_large);
                }
                placed.push((plane, start, end, index as u32));
            }
        }
        placed.sort_unstable();
        for pair in placed.windows(2) {
            let ((plane, _, end, first), (next, start, _, second)) = (pair[0], pair[1]);
            if plane == next && start < end && first != second {
                let (first, second) = (first.min(second), first.max(second));
                return Err(LayoutDefect::PartsOverlap { at, first, second });
            }
        }
        let planes = placed
            .iter()
            .map(|(plane, ..)| plane + 1)
            .max()
            .unwrap_or(0);
        let mut spans = vec![(u32::MAX, 0u32); planes as usize];
        for (plane, start, end, _) in placed {
            let span = &mut spans[plane as usize];
            *span = (span.0.min(start), span.1.max(end));
        }
        // Unused planes remain part of the group with empty spans.
        for span in &mut spans {
            if span.0 == u32::MAX {
                *span = (0, 0);
            }
        }
        Ok((facts, spans))
    }

    /// Test whether a layout matches a kind's structure and scalar
    /// representations. Both tables must be validated. Each layout–kind or
    /// layout–fiber pair is examined once, independently of sharing.
    ///
    /// Kinds with unspecified storage match no layout.
    pub fn fits(&self, layout: LayoutRef, kinds: &Kinds, kind: KindRef) -> bool {
        self.holds(
            layout,
            kinds,
            Representation::Kind(kind),
            &mut HashMap::new(),
        )
    }

    fn holds(
        &self,
        layout: LayoutRef,
        kinds: &Kinds,
        held: Representation,
        known: &mut HashMap<(LayoutRef, Representation), bool>,
    ) -> bool {
        if let Some(answer) = known.get(&(layout, held)) {
            return *answer;
        }
        let Some(how) = self.get(layout) else {
            return false;
        };
        let answer = match (how, held.form(kinds)) {
            (Layout::Utf8, RepresentationForm::String) => true,
            (Layout::Scalar(Scalar::I64), RepresentationForm::Endpoint) => true,
            (Layout::Scalar(scalar), RepresentationForm::Scalar(primitive)) => {
                scalar.stores(primitive)
            }
            (Layout::Array(element), RepresentationForm::Array(fiber)) => {
                self.holds(*element, kinds, Representation::Fiber(fiber), known)
            }
            (Layout::Optional(inner), RepresentationForm::Optional(kind)) => {
                self.holds(*inner, kinds, Representation::Kind(kind), known)
            }
            (Layout::Group(parts), RepresentationForm::Each(members)) => {
                let mut pairs = parts.iter().zip(&members);
                parts.len() == members.len()
                    && pairs.all(|(part, held)| self.holds(part.layout, kinds, *held, known))
            }
            (Layout::Group(parts), RepresentationForm::Alike(member, count)) => {
                parts.len() as u64 == u64::from(count)
                    && parts
                        .iter()
                        .all(|part| self.holds(part.layout, kinds, member, known))
            }
            // A repeat represents a group of identical parts.
            (Layout::Repeat { part, count, .. }, RepresentationForm::Each(members)) => {
                *count as usize == members.len()
                    && members
                        .iter()
                        .all(|held| self.holds(*part, kinds, *held, known))
            }
            (Layout::Repeat { part, count, .. }, RepresentationForm::Alike(member, width)) => {
                *count == width && self.holds(*part, kinds, member, known)
            }
            _ => false,
        };
        known.insert((layout, held), answer);
        answer
    }
}

impl Representation {
    /// The structure this representation requires of its layout, one level
    /// down. Nothing is expanded further and no stored value is read.
    pub fn form(self, kinds: &Kinds) -> RepresentationForm {
        let alike =
            |primitive, count| RepresentationForm::Alike(Representation::Scalar(primitive), count);
        let fibers = |fibers: Vec<FiberRef>| fibers.into_iter().map(Representation::Fiber);
        match self {
            Representation::Endpoint => RepresentationForm::Endpoint,
            Representation::Scalar(primitive) => RepresentationForm::Scalar(primitive),
            Representation::Field(Field::Real) => RepresentationForm::Scalar(Primitive::Real),
            Representation::Field(Field::Rational) => alike(Primitive::Int, 2),
            Representation::Field(Field::Complex) => alike(Primitive::Real, 2),
            Representation::Fiber(fiber) => match kinds.get_fiber(fiber) {
                Some(Fiber::Bool) => RepresentationForm::Scalar(Primitive::Bool),
                Some(Fiber::Int) => RepresentationForm::Scalar(Primitive::Int),
                Some(Fiber::Real) => RepresentationForm::Scalar(Primitive::Real),
                Some(Fiber::Rational) => alike(Primitive::Int, 2),
                Some(Fiber::Complex) => alike(Primitive::Real, 2),
                Some(Fiber::Color) => alike(Primitive::Real, 4),
                Some(Fiber::Vector { over, count }) => {
                    RepresentationForm::Alike(Representation::Field(*over), *count)
                }
                Some(product @ Fiber::Product(_)) => {
                    RepresentationForm::Each(fibers(Kinds::parts(product)).collect())
                }
                // An Int tag, then every variant's payload in declared order.
                Some(sum @ Fiber::Sum(_)) => {
                    let tag = std::iter::once(Representation::Scalar(Primitive::Int));
                    RepresentationForm::Each(tag.chain(fibers(Kinds::parts(sum))).collect())
                }
                _ => RepresentationForm::Unknown,
            },
            Representation::Kind(kind) => match kinds.get(kind) {
                Some(Kind::String) => RepresentationForm::String,
                Some(Kind::Range(form)) => {
                    RepresentationForm::Alike(Representation::Endpoint, form.endpoint_count())
                }
                Some(Kind::Fiber(fiber)) => Representation::Fiber(*fiber).form(kinds),
                Some(Kind::Array { element, .. }) => RepresentationForm::Array(*element),
                Some(Kind::Optional(inner)) => RepresentationForm::Optional(*inner),
                Some(members @ (Kind::Struct(_) | Kind::Tuple(_))) => RepresentationForm::Each(
                    Kinds::children(members)
                        .into_iter()
                        .map(Representation::Kind)
                        .collect(),
                ),
                // An Int tag, then every variant's payload in declared order,
                // as for a Sum fiber.
                Some(sum @ Kind::Sum(_)) => {
                    let tag = std::iter::once(Representation::Scalar(Primitive::Int));
                    let payloads = Kinds::children(sum).into_iter().map(Representation::Kind);
                    RepresentationForm::Each(tag.chain(payloads).collect())
                }
                None => RepresentationForm::Unknown,
            },
        }
    }
}

/// Compute spans for `count` equally spaced copies of a layout. An error
/// distinguishes overlapping copies from a representation limit.
fn repeat(
    inner: &[(u32, u32)],
    count: u32,
    plane_step: u32,
    offset_step: u32,
    most_planes: u32,
) -> Result<Vec<(u32, u32)>, bool> {
    if count == 0 || inner.is_empty() {
        return Ok(Vec::new());
    }
    let last = count - 1;
    if plane_step == 0 {
        // Copies sharing planes must have non-overlapping byte spans.
        let clear = inner.iter().all(|(start, end)| offset_step >= end - start);
        if count > 1 && !clear {
            return Err(true);
        }
        let reach = last.checked_mul(offset_step).ok_or(false)?;
        return inner
            .iter()
            .map(|(start, end)| Ok((*start, end.checked_add(reach).ok_or(false)?)))
            .collect();
    }
    // Copies occupy separate planes.
    if count > 1 && (plane_step as usize) < inner.len() {
        return Err(true);
    }
    let planes = last
        .checked_mul(plane_step)
        .and_then(|reach| reach.checked_add(inner.len() as u32))
        .filter(|planes| *planes <= most_planes)
        .ok_or(false)?;
    let mut spans = vec![(0u32, 0u32); planes as usize];
    for copy in 0..count {
        let shift = copy.checked_mul(offset_step).ok_or(false)?;
        for (plane, (start, end)) in inner.iter().enumerate() {
            let place = (copy * plane_step) as usize + plane;
            spans[place] = (
                start.checked_add(shift).ok_or(false)?,
                end.checked_add(shift).ok_or(false)?,
            );
        }
    }
    Ok(spans)
}

// Units: compiled code descriptions

fn grid(mut counts: impl DoubleEndedIterator<Item = u64> + Clone) -> Option<[u64; 3]> {
    if counts.clone().any(|count| count == 0) {
        return Some([0, 1, 1]);
    }
    let x = counts.next_back().unwrap_or(1);
    let y = counts.next_back().unwrap_or(1);
    let z = counts.try_fold(1u64, u64::checked_mul)?;
    x.checked_mul(y)?.checked_mul(z)?;
    Some([x, y, z])
}

impl ShapeValue {
    /// The element count of a length or domain. Returns `None` for presence
    /// or a count exceeding 64 bits.
    pub fn count(&self) -> Option<u64> {
        match self {
            ShapeValue::Presence(_) => None,
            ShapeValue::Length(length) | ShapeValue::EncodedLength(length) => Some(*length),
            ShapeValue::Domain(axes) if axes.iter().any(|axis| axis.extent == 0) => Some(0),
            ShapeValue::Domain(axes) => axes
                .iter()
                .try_fold(1u64, |count, axis| count.checked_mul(axis.extent)),
        }
    }

    fn axis_sizes(&self) -> Option<impl DoubleEndedIterator<Item = u64> + Clone + '_> {
        let (length, axes) = match self {
            Self::Length(n) => (Some(*n), &[][..]),
            Self::Domain(axes) => (None, axes.as_slice()),
            Self::Presence(_) | Self::EncodedLength(_) => return None,
        };
        Some(
            length
                .into_iter()
                .chain(axes.iter().map(|axis| axis.extent)),
        )
    }

    /// Logical thread counts along x, y and z for a whole extent. The
    /// last two domain axes map to x and y. The leading axes map to z as
    /// one row-major ordinal. Empty domains require no launch. A length
    /// uses x alone. Non-dispatch shapes and overflowing site counts
    /// have no launch dimensions.
    pub fn launch_dimensions(&self) -> Option<[u64; 3]> {
        grid(self.axis_sizes()?)
    }

    /// Whether this denotes Optional absence. An absent value has neither
    /// storage nor applicable inner shape values.
    pub fn is_absent(&self) -> bool {
        matches!(self, ShapeValue::Presence(false))
    }

    /// Whether a length or domain contains zero elements. Emptiness denotes a
    /// present value, distinct from absence.
    pub fn is_empty(&self) -> bool {
        self.count() == Some(0)
    }

    pub fn is(&self, field: ShapeField) -> bool {
        match (self, field) {
            (ShapeValue::Presence(_), ShapeField::Presence) => true,
            (ShapeValue::Length(_), ShapeField::Length) => true,
            (ShapeValue::EncodedLength(_), ShapeField::EncodedLength) => true,
            (ShapeValue::Domain(axes), ShapeField::Domain { rank }) => axes.len() == rank,
            _ => false,
        }
    }
}

impl WindowLayout {
    fn end(self) -> Option<u32> {
        self.start.checked_add(match self.extent {
            ShapeField::Length => 2,
            ShapeField::Domain { .. } => self.extent.checked_words()?,
            ShapeField::Presence | ShapeField::EncodedLength => return None,
        })
    }

    fn check(
        self,
        words: usize,
        extent: &ShapeValue,
        axes: Option<impl ExactSizeIterator<Item = WindowAxis>>,
    ) -> Option<()> {
        if words != self.end()? as usize || !extent.is(self.extent) {
            return None;
        }
        if let Some(axes) = axes {
            if axes.len() != (words - self.start as usize) / 2 {
                return None;
            }
            for (WindowAxis { first, count }, size) in axes.zip(extent.axis_sizes()?) {
                if first > size || count > size - first || (self.whole_only && count != size) {
                    return None;
                }
            }
        }
        Some(())
    }

    fn read<'a>(self, words: &'a [u64], extent: &ShapeValue) -> Option<Window<'a>> {
        let window = Window(words.get(self.start as usize..)?);
        self.check(words.len(), extent, Some(window.axes()))?;
        Some(window)
    }
}

impl Frame {
    /// Set the window of a stage with an extent. Passing no axes selects
    /// the whole extent. A mismatched frame or extent, a wrong rank, an
    /// out-of-bounds interval, or a partial window for a shape producer
    /// returns `None` without changing any words.
    pub fn set_window(
        &self,
        words: &mut [u64],
        extent: &ShapeValue,
        axes: Option<&[WindowAxis]>,
    ) -> Option<()> {
        let layout = self.window?;
        if words.len() != self.words as usize {
            return None;
        }
        layout.check(words.len(), extent, axes.map(|axes| axes.iter().copied()))?;
        let pairs = words[layout.start as usize..].chunks_exact_mut(2);
        for (i, (pair, size)) in pairs.zip(extent.axis_sizes()?).enumerate() {
            let axis = axes.map_or(
                WindowAxis {
                    first: 0,
                    count: size,
                },
                |axes| axes[i],
            );
            pair.copy_from_slice(&[axis.first, axis.count]);
        }
        Some(())
    }

    /// Read a launch window from this exact frame, validating all its
    /// intervals against the full bound extent. A scalar stage has no window.
    pub fn checked_window<'a>(&self, words: &'a [u64], extent: &ShapeValue) -> Option<Window<'a>> {
        if words.len() != self.words as usize {
            return None;
        }
        self.window?.read(words, extent)
    }
}

impl<'a> Window<'a> {
    /// The window's offsets and counts in domain order.
    pub fn axes(
        self,
    ) -> impl DoubleEndedIterator<Item = WindowAxis> + ExactSizeIterator + Clone + 'a {
        self.0.chunks_exact(2).map(|pair| WindowAxis {
            first: pair[0],
            count: pair[1],
        })
    }

    /// Whether this launch visits no sites.
    pub fn is_empty(self) -> bool {
        self.axes().any(|axis| axis.count == 0)
    }

    /// Logical thread counts from the window's counts, in the order of
    /// [`ShapeValue::launch_dimensions`]. A valid window may still have
    /// more sites than a 64-bit launch can represent.
    pub fn launch_dimensions(self) -> Option<[u64; 3]> {
        grid(self.axes().map(|axis| axis.count))
    }
}

impl Checked {
    pub fn unit(&self) -> &Unit {
        &self.unit
    }

    /// Shape dependencies governing the result portion stored in a slot.
    /// Array domains govern their planes; Optional presence governs its
    /// contents. Writers must consume all these dependencies. Returns an
    /// empty slice for non-result storage or fixed shape.
    pub fn governing(&self, slot: Slot) -> &[ShapeRef] {
        self.governs.get(slot.0 as usize).map_or(&[], Vec::as_slice)
    }

    /// The declared producer, or `None` if absent. A checked unit has at most
    /// one producer per shape value.
    pub fn producer(&self, shape: ShapeRef) -> Option<Producer> {
        let named = ShapeEntry::Runtime(shape);
        let brings = |input: &InputPort| input.shape.contains(&named);
        let determines = |stage: &Stage| stage.determines.contains(&shape);
        let input = self.unit.inputs.iter().position(brings);
        let stage = self.unit.stages.iter().position(determines);
        let input = input.map(|input| Producer::Input(input as u32));
        input.or(stage.map(|stage| Producer::Stage(stage as u32)))
    }

    /// All declared consumers of a shape value.
    pub fn consumers(&self, shape: ShapeRef) -> Vec<Consumer> {
        let unit = &self.unit;
        let named = ShapeEntry::Runtime(shape);
        let mut consumers = Vec::new();
        for (index, stage) in unit.stages.iter().enumerate() {
            if stage.uses.contains(&shape) {
                consumers.push(Consumer::Stage(index as u32));
            }
            if stage.extent == Some(named.clone()) {
                consumers.push(Consumer::Extent(index as u32));
            }
        }
        for (index, input) in unit.inputs.iter().enumerate() {
            if input.assumes.iter().any(|assumed| assumed.equals == shape) {
                consumers.push(Consumer::Input(index as u32));
            }
        }
        for (index, storage) in unit.storage.iter().enumerate() {
            if let Storage::Output(need) | Storage::Scratch(need) = storage {
                if need.capacity.0.contains(&named) {
                    consumers.push(Consumer::Capacity(Slot(index as u32)));
                }
            }
        }
        for (index, output) in unit.outputs.iter().enumerate() {
            if output.shape.contains(&named) {
                consumers.push(Consumer::Result(index as u32));
            }
        }
        for (index, selection) in unit.selected.iter().enumerate() {
            // An Optional's presence is the first of its shape values.
            let first = &unit.inputs[selection.first as usize];
            if selection.condition.is_none()
                && selection.otherwise.is_some()
                && first.shape.first() == Some(&named)
            {
                consumers.push(Consumer::Selection(index as u32));
            }
        }
        consumers
    }
}

/// Description fields shared by input and output ports.
struct Stated<'a> {
    at: PortRef,
    kind: KindRef,
    layout: LayoutRef,
    shape: &'a [ShapeEntry],
    planes: &'a [Slot],
}

/// Shape dependencies governing each plane of a port.
struct Governed<'a> {
    layouts: &'a Layouts,
    measures: &'a Measures,
    shape: &'a [ShapeEntry],
    /// The shape fields governing each occupied plane.
    over: Vec<Option<Vec<usize>>>,
    /// Planes that hold part of a value fixed as absent.
    absent_planes: Vec<bool>,
    /// Shape fields belonging to a part fixed as absent.
    absent_facts: Vec<bool>,
}

impl Governed<'_> {
    /// Traverse a layout at the specified plane and shape-field index `fact`.
    /// Only constituents with shape fields are traversed; other constituents
    /// form a contiguous plane range. An error identifies a plane shared by
    /// parts with different shape dependencies.
    fn walk(
        &mut self,
        layout: LayoutRef,
        plane: u32,
        fact: usize,
        enclosing: &mut Vec<usize>,
        absent: bool,
    ) -> Result<(), u32> {
        let place = layout.0 as usize;
        let planes = self.measures.planes[place];
        let facts = self.measures.facts[place] as usize;
        if absent {
            self.absent_facts[fact..fact + facts].fill(true);
        }
        match self.layouts.get(layout) {
            Some(Layout::Optional(inner)) => {
                let fixed_absent = ShapeEntry::Fixed(ShapeValue::Presence(false));
                let absent = absent || self.shape[fact] == fixed_absent;
                enclosing.push(fact);
                self.walk(*inner, plane, fact + 1, enclosing, absent)?;
                enclosing.pop();
            }
            Some(Layout::Array(_) | Layout::Utf8) => {
                enclosing.push(fact);
                self.place(plane, planes, enclosing, absent)?;
                enclosing.pop();
            }
            Some(Layout::Group(parts)) if facts > 0 => {
                let mut next = fact;
                for part in parts {
                    self.walk(part.layout, plane + part.plane.0, next, enclosing, absent)?;
                    next += self.measures.facts[part.layout.0 as usize] as usize;
                }
            }
            Some(Layout::Repeat {
                part,
                count,
                plane_step,
                ..
            }) if facts > 0 => {
                let each = self.measures.facts[part.0 as usize] as usize;
                for copy in 0..*count {
                    let plane = plane + copy * plane_step;
                    self.walk(*part, plane, fact + copy as usize * each, enclosing, absent)?;
                }
            }
            _ => self.place(plane, planes, enclosing, absent)?,
        }
        Ok(())
    }

    fn place(
        &mut self,
        plane: u32,
        planes: u32,
        enclosing: &[usize],
        absent: bool,
    ) -> Result<(), u32> {
        for plane in plane..plane + planes {
            let at = plane as usize;
            match &self.over[at] {
                None => self.over[at] = Some(enclosing.to_vec()),
                Some(already) if already == enclosing => {}
                Some(_) => return Err(plane),
            }
            self.absent_planes[at] = absent;
        }
        Ok(())
    }
}

fn runtime_shape(entry: &ShapeEntry) -> Option<ShapeRef> {
    match entry {
        ShapeEntry::Runtime(field) => Some(*field),
        ShapeEntry::Fixed(_) => None,
    }
}

fn require_governing_shapes(
    index: u32,
    stage: &Stage,
    fields: impl IntoIterator<Item = ShapeRef>,
) -> Result<(), Defect> {
    for field in fields {
        if !stage.uses.contains(&field) {
            return Err(Defect::GoverningShapeUnused {
                stage: index,
                field,
            });
        }
    }
    Ok(())
}

impl ShapeField {
    fn checked_words(self) -> Option<u32> {
        match self {
            ShapeField::Presence | ShapeField::Length | ShapeField::EncodedLength => Some(1),
            ShapeField::Domain { rank } => u32::try_from(rank).ok()?.checked_mul(2),
        }
    }

    /// The word count for a representable shape-field category in a [`Frame`].
    pub fn words(self) -> u32 {
        self.checked_words().expect("shape fits a frame")
    }
}

impl FrameValue {
    /// The value in `frame`, or none for a word outside it.
    fn value(self, frame: &[u64]) -> Option<u64> {
        match self {
            FrameValue::Word(word) => frame.get(word as usize).copied(),
            FrameValue::Constant(constant) => Some(constant),
        }
    }
}

impl CoordinateSpan {
    /// Whether the required axis can supply source coordinates on the bound
    /// domain. An absent axis or a value of the wrong kind fails the test.
    pub fn holds(&self, domain: &ShapeValue) -> bool {
        let ShapeValue::Domain(axes) = domain else {
            return false;
        };
        let Some(axis) = axes.get(self.axis) else {
            return false;
        };
        axes.iter().any(|axis| axis.extent == 0)
            || FrameTest::IntSpan {
                origin: FrameValue::Constant(axis.origin as u64),
                extent: FrameValue::Constant(axis.extent),
                least: 0,
                greatest: 0,
            }
            .holds(&[])
    }
}

impl FrameTest {
    /// The words the test reads.
    fn words(&self) -> impl Iterator<Item = u32> {
        let values: Vec<FrameValue> = match self {
            FrameTest::Equal(a, b) => vec![*a, *b],
            FrameTest::IntSpan { origin, extent, .. } => vec![*origin, *extent],
            FrameTest::Product { extents, .. } => extents.clone(),
        };
        values.into_iter().filter_map(|value| match value {
            FrameValue::Word(word) => Some(word),
            FrameValue::Constant(_) => None,
        })
    }

    /// Whether the test holds of `frame`, the words of one launch laid out
    /// as [`Stage::frame`] gives them. With an empty frame, only a test of
    /// constants alone can hold, so a planner decides those the same way.
    pub fn holds(&self, frame: &[u64]) -> bool {
        match self {
            FrameTest::Equal(a, b) => {
                matches!((a.value(frame), b.value(frame)), (Some(a), Some(b)) if a == b)
            }
            FrameTest::IntSpan {
                origin,
                extent,
                least,
                greatest,
            } => match (origin.value(frame), extent.value(frame)) {
                (Some(_), Some(0)) => true,
                (Some(origin), Some(extent)) => {
                    let origin = i128::from(origin as i64);
                    let first = origin + i128::from(*least);
                    let last = origin + i128::from(extent) - 1 + i128::from(*greatest);
                    first >= i128::from(i32::MIN) && last <= i128::from(i32::MAX)
                }
                _ => false,
            },
            FrameTest::Product { extents, most } => {
                // Every word is read first, so a missing one fails even
                // after a zero; a zero factor is found before multiplying.
                let Some(extents) = extents
                    .iter()
                    .map(|extent| extent.value(frame))
                    .collect::<Option<Vec<u64>>>()
                else {
                    return false;
                };
                extents.contains(&0)
                    || extents
                        .iter()
                        .try_fold(1u64, |product, extent| product.checked_mul(*extent))
                        .is_some_and(|product| product <= *most)
            }
        }
    }
}

impl FastEntry {
    /// Whether every test holds of `frame`, the words of one launch laid out
    /// as [`Stage::frame`] gives them.
    pub fn holds(&self, frame: &[u64]) -> bool {
        self.tests.iter().all(|test| test.holds(frame))
    }

    /// The words the tests read.
    pub fn words(&self) -> impl Iterator<Item = u32> + '_ {
        self.tests.iter().flat_map(FrameTest::words)
    }
}

impl Stage {
    /// Whether this stage's CUDA kernels take `frame` by value. A stage with
    /// an extent never writes its frame, so a frame within
    /// [`CUDA_VALUE_FRAME_WORDS`] is passed as the launch's own parameter, as
    /// a handwritten kernel passes its arguments. A stage without an extent
    /// may determine shape words, so it keeps a writable frame in device
    /// memory.
    pub fn cuda_frame_by_value(&self, frame: &Frame) -> bool {
        self.extent.is_some() && frame.words <= CUDA_VALUE_FRAME_WORDS
    }

    /// Derive the launch frame from the unit's shape-field table. The
    /// referenced shapes and the frame's word count must be valid, as
    /// guaranteed by a checked unit.
    pub fn frame(&self, shape_fields: &[ShapeField]) -> Frame {
        self.checked_frame(shape_fields)
            .expect("checked stage frame")
    }

    fn checked_frame(&self, shape_fields: &[ShapeField]) -> Option<Frame> {
        let prefix = self.reads.len().checked_add(self.writes.len())?;
        let mut words = u32::try_from(prefix).ok()?;
        let slots = self.reads.iter().chain(&self.writes).copied().collect();
        let mut shapes = Vec::new();
        for shape in self.uses.iter().chain(&self.determines) {
            shapes.push((*shape, words));
            let field = shape_fields.get(shape.0 as usize)?;
            words = words.checked_add(field.checked_words()?)?;
        }
        let window = if let Some(extent) = &self.extent {
            let layout = WindowLayout {
                start: words,
                extent: match extent {
                    ShapeEntry::Fixed(value) => value_field(value),
                    ShapeEntry::Runtime(shape) => *shape_fields.get(shape.0 as usize)?,
                },
                whole_only: !self.determines.is_empty(),
            };
            words = layout.end()?;
            Some(layout)
        } else {
            None
        };
        Some(Frame {
            window,
            slots,
            shapes,
            words,
        })
    }
}

impl StoragePlan {
    /// The canonical path of the stored intermediate Arrays.
    pub fn path(&self) -> String {
        if self.stored.is_empty() {
            return "-".into();
        }
        self.stored
            .iter()
            .map(|candidate| candidate.identity.as_str())
            .collect::<Vec<_>>()
            .join("/")
    }
}

impl Unit {
    /// Validate the description's structure and supported representations.
    pub fn check(self) -> Result<Checked, Refusal> {
        match self.well_formed() {
            Ok(Ok(checked)) => Ok(checked),
            Ok(Err(unsupported)) => Err(Refusal::Unsupported(unsupported)),
            Err(defect) => Err(Refusal::Defect(defect)),
        }
    }

    /// Return a detected defect, the validated description, or the first
    /// unsupported port.
    fn well_formed(self) -> Result<Result<Checked, Unsupported>, Defect> {
        let plan = &self.storage_plan;
        if plan.stored.len() > plan.candidates
            || plan.stored.iter().any(|entry| entry.identity.is_empty())
            || plan
                .stored
                .windows(2)
                .any(|pair| pair[0].identity >= pair[1].identity)
        {
            return Err(Defect::StoragePlan);
        }
        let storage = |slot: Slot| {
            self.storage
                .get(slot.0 as usize)
                .ok_or(Defect::UnknownSlot(slot))
        };
        let exists = |entry: &ShapeEntry| match entry {
            ShapeEntry::Runtime(field) if field.0 as usize >= self.shape_fields.len() => {
                Err(Defect::UnknownShapeField(*field))
            }
            _ => Ok(()),
        };
        for (index, entry) in self.storage.iter().enumerate() {
            match entry {
                Storage::Input(need) | Storage::Output(need) | Storage::Scratch(need) => {
                    for entry in &need.capacity.0 {
                        exists(entry)?;
                        let presence = match entry {
                            ShapeEntry::Fixed(value) => matches!(value, ShapeValue::Presence(_)),
                            ShapeEntry::Runtime(field) => {
                                self.shape_fields[field.0 as usize] == ShapeField::Presence
                            }
                        };
                        if presence {
                            return Err(Defect::CapacityNotACount(Slot(index as u32)));
                        }
                    }
                }
                Storage::Alias(of) => {
                    if !matches!(storage(*of)?, Storage::Input(_)) {
                        return Err(Defect::AliasOfNonInput(Slot(index as u32)));
                    }
                }
            }
        }

        // Validate unique kind and layout definitions.
        self.kinds.check().map_err(Defect::Kind)?;
        let scalars = self.kinds.scalar_counts();
        let facts = self.kinds.shape_field_counts();
        // A table may hold layouts this unit does not use, so no layout is
        // limited by the unit's storage; each port's planes are counted below.
        let measures = self.layouts.measure(u32::MAX).map_err(Defect::Layout)?;

        // Shape values originate from bound inputs or stages.
        let mut produced = vec![false; self.shape_fields.len()];
        // Track slot shape dependencies and result shape fields.
        let mut governs: Vec<Vec<ShapeRef>> = vec![Vec::new(); self.storage.len()];
        let mut owed: Vec<ShapeRef> = Vec::new();

        let inputs = self.inputs.iter().enumerate().map(|(index, port)| Stated {
            at: PortRef::Input(index as u32),
            kind: port.kind,
            layout: port.layout,
            shape: &port.shape,
            planes: &port.planes,
        });
        let outputs = self.outputs.iter().enumerate().map(|(index, port)| Stated {
            at: PortRef::Output(index as u32),
            kind: port.kind,
            layout: port.layout,
            shape: &port.shape,
            planes: &port.planes,
        });
        for port in inputs.chain(outputs) {
            let at = port.at;
            let input = matches!(at, PortRef::Input(_));

            // Check layout compatibility, shape-field count and plane count.
            let kind = port.kind.0 as usize;
            let layout = port.layout.0 as usize;
            match scalars.get(kind) {
                None => return Err(Defect::UnknownKind(at)),
                Some(None) => return Ok(Err(Unsupported { port: at })),
                Some(Some(_)) => {}
            }
            if layout >= self.layouts.definitions.len() {
                return Err(Defect::UnknownLayout(at));
            }
            let entries = port.shape.len() as u64;
            let mismatch = Defect::KindMismatch(at);
            if facts[kind] != Some(entries)
                || measures.facts[layout] != entries
                || measures.planes[layout] as usize != port.planes.len()
                || !self.layouts.fits(port.layout, &self.kinds, port.kind)
            {
                return Err(mismatch);
            }
            for (field, entry) in self.kinds.shape_fields(port.kind).iter().zip(port.shape) {
                exists(entry)?;
                let fits = match entry {
                    ShapeEntry::Fixed(value) => value.is(*field),
                    ShapeEntry::Runtime(at) => self.shape_fields[at.0 as usize] == *field,
                };
                if !fits {
                    return Err(mismatch);
                }
            }

            // Check each plane's storage role, exclusivity and element size.
            let mut used: Vec<Slot> = Vec::new();
            for (plane, slot) in port.planes.iter().enumerate() {
                let stated = storage(*slot)?;
                let right_sort = match stated {
                    Storage::Input(_) => input,
                    Storage::Output(_) | Storage::Alias(_) => !input,
                    Storage::Scratch(_) => false,
                };
                if !right_sort && input {
                    return Err(Defect::InputPlaneNotInput(*slot));
                } else if !right_sort {
                    return Err(Defect::OutputPlaneNotResult(*slot));
                }
                let (backing, held) = match stated {
                    Storage::Alias(of) => (*of, storage(*of)?),
                    other => (*slot, other),
                };
                let (Storage::Input(need) | Storage::Output(need) | Storage::Scratch(need)) = held
                else {
                    return Err(Defect::AliasOfNonInput(*slot));
                };
                let plane = plane as u32;
                if used.contains(&backing) {
                    return Err(Defect::PlaneRepeated {
                        port: at,
                        plane: Plane(plane),
                    });
                }
                used.push(backing);
                if measures.spans[layout][plane as usize].1 > need.element_bytes {
                    return Err(Defect::OutsideElement {
                        port: at,
                        plane: Plane(plane),
                    });
                }
            }

            // Collect each plane's shape dependencies.
            let mut governed = Governed {
                layouts: &self.layouts,
                measures: &measures,
                shape: &port.shape,
                over: vec![None; port.planes.len()],
                absent_planes: vec![false; port.planes.len()],
                absent_facts: vec![false; port.shape.len()],
            };
            governed
                .walk(port.layout, 0, 0, &mut Vec::new(), false)
                .map_err(|plane| Defect::PlaneSharedAcrossParts {
                    port: at,
                    plane: Plane(plane),
                })?;
            let runtime = |fact: usize| runtime_shape(&port.shape[fact]);
            if input {
                for field in (0..port.shape.len()).filter_map(runtime) {
                    produced[field.0 as usize] = true;
                }
                continue;
            }
            for (plane, slot) in port.planes.iter().enumerate() {
                if !governed.absent_planes[plane] {
                    let over = governed.over[plane].iter().flatten();
                    governs[slot.0 as usize].extend(over.filter_map(|fact| runtime(*fact)));
                }
            }
            let applies = (0..port.shape.len()).filter(|fact| !governed.absent_facts[*fact]);
            owed.extend(applies.filter_map(runtime));
        }

        // Selections require compatible input kinds and identical layouts.
        for (index, selection) in self.selected.iter().enumerate() {
            let at = PortRef::Selected(index as u32);
            let input = |index: u32| {
                self.inputs
                    .get(index as usize)
                    .ok_or(Defect::UnknownInput(at))
            };
            let first = input(selection.first)?;
            if let Some(condition) = selection.condition {
                let false_arm = selection.otherwise.ok_or(Defect::KindMismatch(at))?;
                let used = [condition, selection.first, false_arm]
                    .into_iter()
                    .collect::<BTreeSet<_>>();
                let condition = input(condition)?;
                let arm = input(false_arm)?;
                if self.inputs.len() != used.len()
                    || self.selected.len() != 1
                    || !self.stages.is_empty()
                    || !self.outputs.is_empty()
                    || !matches!(self.kinds.get(condition.kind),
                        Some(Kind::Fiber(fiber)) if self.kinds.get_fiber(*fiber) == Some(&Fiber::Bool))
                    || self.layouts.get(condition.layout) != Some(&Layout::Scalar(Scalar::I32))
                    || first.kind != selection.kind
                    || arm.kind != selection.kind
                    || first.layout != arm.layout
                {
                    return Err(Defect::KindMismatch(at));
                }
                continue;
            }
            let fits = match selection.otherwise {
                None => first.kind == selection.kind,
                Some(otherwise) => {
                    let otherwise = input(otherwise)?;
                    let holds = match self.kinds.get(first.kind) {
                        Some(Kind::Optional(holds)) => Some(*holds),
                        _ => None,
                    };
                    let kept = match self.layouts.get(first.layout) {
                        Some(Layout::Optional(kept)) => Some(*kept),
                        _ => None,
                    };
                    // The fallback may be the inner kind or its Optional
                    // form; its kind determines the result.
                    let whole = holds == Some(otherwise.kind) && kept == Some(otherwise.layout);
                    let optional = holds.is_some()
                        && first.kind == otherwise.kind
                        && first.layout == otherwise.layout;
                    otherwise.kind == selection.kind && (whole || optional)
                }
            };
            if !fits {
                return Err(Defect::KindMismatch(at));
            }
        }

        // What an input assumes of its shape is a value some stage
        // determines, of the sort of the field it is assumed for.
        let mut assumes: Vec<Vec<ShapeRef>> = vec![Vec::new(); self.storage.len()];
        for (index, port) in self.inputs.iter().enumerate() {
            let stated = self.kinds.shape_fields(port.kind);
            for assumed in &port.assumes {
                let field = stated.get(assumed.field as usize);
                let named = self.shape_fields.get(assumed.equals.0 as usize);
                let determined = self
                    .stages
                    .iter()
                    .any(|stage| stage.determines.contains(&assumed.equals));
                if field.is_none() || field != named || !determined {
                    return Err(Defect::AssumedShapeUnknown {
                        input: index as u32,
                        equals: assumed.equals,
                    });
                }
                for slot in &port.planes {
                    assumes[slot.0 as usize].push(assumed.equals);
                }
            }
        }

        // A fast entry's name means one function in one role.
        let stage_entries: HashSet<&str> = self
            .stages
            .iter()
            .map(|stage| stage.entry.as_str())
            .collect();
        let mut fast_entries: HashMap<&str, &str> = HashMap::new();
        // Track which slots have been written, for first provision.
        let mut written = vec![false; self.storage.len()];
        for (index, stage) in self.stages.iter().enumerate() {
            let index = index as u32;
            let late = |field: ShapeRef| Defect::ShapeNotYetKnown {
                stage: index,
                field,
            };
            let place = |field: &ShapeRef| match field.0 as usize {
                place if place < self.shape_fields.len() => Ok(place),
                _ => Err(Defect::UnknownShapeField(*field)),
            };
            for field in &stage.uses {
                if !produced[place(field)?] {
                    return Err(late(*field));
                }
            }
            for span in &stage.requires {
                let rank = match &span.domain {
                    ShapeEntry::Fixed(ShapeValue::Domain(axes)) => axes.len(),
                    ShapeEntry::Runtime(field) if stage.uses.contains(field) => {
                        let ShapeField::Domain { rank } = self.shape_fields[place(field)?] else {
                            return Err(Defect::CoordinateSpan(index));
                        };
                        rank
                    }
                    _ => return Err(Defect::CoordinateSpan(index)),
                };
                if span.axis >= rank {
                    return Err(Defect::CoordinateSpan(index));
                }
            }
            // The runtime holds a stage's extent before it launches it.
            match &stage.extent {
                None => {}
                Some(ShapeEntry::Fixed(ShapeValue::Presence(_) | ShapeValue::EncodedLength(_))) => {
                    return Err(Defect::ExtentNotACount(index));
                }
                Some(ShapeEntry::Fixed(_)) => {}
                Some(ShapeEntry::Runtime(field)) => {
                    let at = place(field)?;
                    if matches!(
                        self.shape_fields[at],
                        ShapeField::Presence | ShapeField::EncodedLength
                    ) {
                        return Err(Defect::ExtentNotACount(index));
                    }
                    if !produced[at] {
                        return Err(late(*field));
                    }
                    if !stage.uses.contains(field) {
                        return Err(Defect::ExtentUnused(index));
                    }
                }
            }
            if stage.extent.is_some() {
                if let Some(slot) = stage.writes.iter().find(|slot| stage.reads.contains(slot)) {
                    return Err(Defect::ReadsWhatItWrites {
                        stage: index,
                        slot: *slot,
                    });
                }
            }
            for slot in &stage.reads {
                // An alias reads the same input storage and requires the
                // same assumed shape to have been determined.
                let backing = match storage(*slot)? {
                    Storage::Alias(input) => input,
                    _ => slot,
                };
                if let Some(field) = assumes[backing.0 as usize]
                    .iter()
                    .find(|field| !produced[field.0 as usize])
                {
                    return Err(late(*field));
                }
            }
            for slot in &stage.writes {
                let (Storage::Output(need) | Storage::Scratch(need)) = storage(*slot)? else {
                    return Err(Defect::WritesShared {
                        stage: index,
                        slot: *slot,
                    });
                };
                // Storage provision consumes capacity dependencies.
                if !written[slot.0 as usize] {
                    for entry in &need.capacity.0 {
                        match entry {
                            ShapeEntry::Runtime(field) if !produced[field.0 as usize] => {
                                return Err(late(*field));
                            }
                            _ => {}
                        }
                    }
                }
                // Result writes consume the governing shape values.
                require_governing_shapes(index, stage, governs[slot.0 as usize].iter().copied())?;
            }
            for field in &stage.determines {
                if std::mem::replace(&mut produced[place(field)?], true) {
                    return Err(Defect::ShapeProducedTwice(*field));
                }
            }
            let frame = stage
                .checked_frame(&self.shape_fields)
                .ok_or(Defect::FrameTooLarge(index))?;
            if let Some(fast) = &stage.fast {
                let named_for = *fast_entries
                    .entry(fast.entry.as_str())
                    .or_insert(stage.entry.as_str());
                if fast.entry.is_empty()
                    || stage_entries.contains(fast.entry.as_str())
                    || named_for != stage.entry
                    || fast.words().any(|word| word >= frame.words)
                {
                    return Err(Defect::FastEntry(index));
                }
            }
            for slot in &stage.writes {
                written[slot.0 as usize] = true;
            }
        }
        match owed.into_iter().find(|field| !produced[field.0 as usize]) {
            Some(field) => Err(Defect::ResultShapeUnknown(field)),
            None => Ok(Ok(Checked {
                unit: self,
                governs,
            })),
        }
    }
}

impl HostCode {
    /// Check native operations and their exact correspondence to a checked unit.
    /// This checks descriptions, not the results of executing a formatter.
    pub fn check(&self, checked: &Checked) -> Result<(), HostDefect> {
        let unit = checked.unit();
        if let [HostStage::CompareUtf8 {
            inputs,
            lengths,
            output,
            ..
        }] = self.stages.as_slice()
        {
            let (reads, uses) = if inputs[0] == inputs[1] {
                if lengths[0] != lengths[1] {
                    return Err(HostDefect::Stage { index: 0 });
                }
                (&inputs[..1], &lengths[..1])
            } else {
                (&inputs[..], &lengths[..])
            };
            return self.check_utf8_scalar(unit, reads, uses, *output, Fiber::Bool);
        }
        if let [HostStage::LookupInt {
            key,
            length,
            output,
            entries,
        }] = self.stages.as_slice()
        {
            if !entries.windows(2).all(|pair| pair[0].0 < pair[1].0) {
                return Err(HostDefect::Stage { index: 0 });
            }
            return self.check_utf8_scalar(unit, &[*key], &[*length], *output, Fiber::Int);
        }
        if !unit.selected.is_empty() {
            return Err(HostDefect::Inputs);
        }
        let mut inputs = BTreeMap::new();
        for port in &unit.inputs {
            let [slot] = port.planes.as_slice() else {
                return Err(HostDefect::Inputs);
            };
            let Some((scalar, boolean)) = unit.text_scalar(port) else {
                return Err(HostDefect::Inputs);
            };
            let bytes = if scalar == Scalar::F64 { 8 } else { 4 };
            let Some(Storage::Input(need)) = unit.storage.get(slot.0 as usize) else {
                return Err(HostDefect::Storage { slot: *slot });
            };
            if !matches!(need.memory, Memory::Linear | Memory::Device(0))
                || need.element_bytes != bytes
                || need.align != bytes
                || !need.capacity.0.is_empty()
                || !port.shape.is_empty()
                || !port.assumes.is_empty()
                || inputs.insert(slot.0, boolean).is_some()
            {
                return Err(HostDefect::Storage { slot: *slot });
            }
        }
        let mut referenced = BTreeSet::new();
        for (index, operation) in self.text.iter().enumerate() {
            let at = TextRef(index as u32);
            match operation {
                TextOp::Literal(_) => {}
                TextOp::Concat(parts) => {
                    for names in parts {
                        if names.0 as usize >= index {
                            return Err(HostDefect::TextReference { at, names: *names });
                        }
                    }
                }
                TextOp::Format { value, format } => {
                    check_text_format(at, *format, matches!(value, TextScalar::Bool(_)))?;
                }
                TextOp::FormatInput { slot, format } => {
                    let boolean = inputs
                        .get(&slot.0)
                        .ok_or(HostDefect::Storage { slot: *slot })?;
                    check_text_format(at, *format, *boolean)?;
                    referenced.insert(slot.0);
                }
            }
        }
        let reads: Vec<_> = referenced.into_iter().map(Slot).collect();
        if reads.len() != inputs.len() {
            return Err(HostDefect::Inputs);
        }
        if !reads.is_empty() {
            let [HostStage::Measure { text, .. }, HostStage::Fill { text: filled, .. }] =
                self.stages.as_slice()
            else {
                return Err(HostDefect::StageCount);
            };
            if text != filled {
                return Err(HostDefect::Stage { index: 1 });
            }
            let mut seen = BTreeSet::new();
            let mut needed = BTreeSet::new();
            let mut pending = vec![*text];
            while let Some(reference) = pending.pop() {
                if !seen.insert(reference.0) {
                    continue;
                }
                match self.text.get(reference.0 as usize) {
                    Some(TextOp::Concat(parts)) => pending.extend(parts),
                    Some(TextOp::FormatInput { slot, .. }) => {
                        needed.insert(slot.0);
                    }
                    Some(_) => {}
                    None => return Err(HostDefect::Stage { index: 0 }),
                }
            }
            if needed.len() != reads.len() {
                return Err(HostDefect::Inputs);
            }
        }
        for (index, storage) in unit.storage.iter().enumerate() {
            let slot = Slot(index as u32);
            if inputs.contains_key(&slot.0) {
                continue;
            }
            let Storage::Output(need) = storage else {
                return Err(HostDefect::Storage { slot });
            };
            if need.memory != Memory::Host || need.element_bytes != 1 || need.align != 1 {
                return Err(HostDefect::Storage { slot });
            }
        }
        let mut demands = BTreeSet::new();
        for (index, port) in unit.outputs.iter().enumerate() {
            if !demands.insert(port.demand)
                || !matches!(port.demand, Demand::Value(Node::Derived(_)))
                || !matches!(unit.kinds.get(port.kind), Some(Kind::String))
                || !matches!(unit.layouts.get(port.layout), Some(Layout::Utf8))
                || port.planes.len() != 1
                || port.shape.len() != 1
            {
                return Err(HostDefect::Output {
                    index: index as u32,
                });
            }
            let Some(Storage::Output(need)) = unit.storage.get(port.planes[0].0 as usize) else {
                return Err(HostDefect::Output {
                    index: index as u32,
                });
            };
            if need.capacity.0 != port.shape {
                return Err(HostDefect::Output {
                    index: index as u32,
                });
            }
        }
        if self.stages.len() != unit.stages.len() {
            return Err(HostDefect::StageCount);
        }
        let mut measurements = HashMap::new();
        let mut filled = HashSet::new();
        for (index, (operation, stage)) in self.stages.iter().zip(&unit.stages).enumerate() {
            let defect = HostDefect::Stage {
                index: index as u32,
            };
            if stage.reads != reads || stage.extent.is_some() {
                return Err(defect);
            }
            let (text, valid) = match operation {
                HostStage::CompareUtf8 { .. } | HostStage::LookupInt { .. } => return Err(defect),
                HostStage::Measure { text, output } => {
                    let valid = unit.shape_fields.get(output.0 as usize)
                        == Some(&ShapeField::EncodedLength)
                        && stage.writes.is_empty()
                        && stage.uses.is_empty()
                        && stage.determines == [*output];
                    measurements.insert(output.0, *text);
                    (*text, valid)
                }
                HostStage::Fill {
                    text,
                    output,
                    length,
                } => {
                    let uses = match length {
                        ShapeEntry::Fixed(ShapeValue::EncodedLength(length)) if matches!(self.text.get(text.0 as usize), Some(TextOp::Literal(value)) if value.len() as u64 == *length) => {
                            Vec::new()
                        }
                        ShapeEntry::Runtime(reference)
                            if measurements.get(&reference.0) == Some(text) =>
                        {
                            vec![*reference]
                        }
                        _ => return Err(defect),
                    };
                    let Some(Storage::Output(need)) = unit.storage.get(output.0 as usize) else {
                        return Err(defect);
                    };
                    let result = unit
                        .outputs
                        .iter()
                        .any(|port| port.planes == [*output] && port.shape == [length.clone()]);
                    let valid = stage.writes == [*output]
                        && stage.uses == uses
                        && stage.determines.is_empty()
                        && need.capacity.0 == [length.clone()]
                        && result
                        && filled.insert(output.0);
                    (*text, valid)
                }
            };
            if !valid || text.0 as usize >= self.text.len() {
                return Err(defect);
            }
        }
        for (index, _) in unit.storage.iter().enumerate() {
            if !inputs.contains_key(&(index as u32)) && !filled.contains(&(index as u32)) {
                return Err(HostDefect::Storage {
                    slot: Slot(index as u32),
                });
            }
        }
        Ok(())
    }

    fn check_utf8_scalar(
        &self,
        unit: &Unit,
        reads: &[Slot],
        uses: &[ShapeRef],
        output: Slot,
        fiber: Fiber,
    ) -> Result<(), HostDefect> {
        let [stage] = unit.stages.as_slice() else {
            return Err(HostDefect::StageCount);
        };
        let defect = HostDefect::Stage { index: 0 };
        if !self.text.is_empty()
            || !unit.selected.is_empty()
            || stage.reads != reads
            || stage.uses != uses
            || stage.writes != [output]
            || !stage.determines.is_empty()
            || stage.extent.is_some()
        {
            return Err(defect);
        }
        if unit.inputs.len() != reads.len() || unit.storage.len() != reads.len() + 1 {
            return Err(HostDefect::Inputs);
        }
        for (&slot, &length) in reads.iter().zip(uses) {
            let shape = [ShapeEntry::Runtime(length)];
            let input = unit.inputs.iter().any(|port| {
                matches!(port.node, Node::Derived(_))
                    && port.planes == [slot]
                    && port.shape == shape
                    && port.assumes.is_empty()
                    && matches!(unit.kinds.get(port.kind), Some(Kind::String))
                    && matches!(unit.layouts.get(port.layout), Some(Layout::Utf8))
            });
            let Some(Storage::Input(need)) = unit.storage.get(slot.0 as usize) else {
                return Err(HostDefect::Storage { slot });
            };
            if !input
                || need.memory != Memory::Host
                || need.element_bytes != 1
                || need.align != 1
                || need.capacity.0 != shape
            {
                return Err(HostDefect::Storage { slot });
            }
        }
        let [port] = unit.outputs.as_slice() else {
            return Err(HostDefect::Output { index: 0 });
        };
        let result_kind = matches!(unit.kinds.get(port.kind),
            Some(Kind::Fiber(found)) if unit.kinds.get_fiber(*found) == Some(&fiber));
        if !matches!(port.demand, Demand::Value(Node::Derived(_)))
            || !result_kind
            || !matches!(
                unit.layouts.get(port.layout),
                Some(Layout::Scalar(Scalar::I32))
            )
            || port.planes != [output]
            || !port.shape.is_empty()
        {
            return Err(HostDefect::Output { index: 0 });
        }
        let Some(Storage::Output(need)) = unit.storage.get(output.0 as usize) else {
            return Err(HostDefect::Storage { slot: output });
        };
        if !matches!(need.memory, Memory::Linear | Memory::Device(0))
            || need.element_bytes != 4
            || need.align != 4
            || !need.capacity.0.is_empty()
        {
            return Err(HostDefect::Storage { slot: output });
        }
        Ok(())
    }
}

fn check_text_format(at: TextRef, format: TextFormat, boolean: bool) -> Result<(), HostDefect> {
    if format.digits.is_some_and(|digits| digits > 17) || boolean && format != TextFormat::default()
    {
        return Err(HostDefect::Format { at });
    }
    Ok(())
}

impl Unit {
    /// The physical scalar and whether it is a Bool read by native formatting.
    pub fn text_scalar(&self, port: &InputPort) -> Option<(Scalar, bool)> {
        let Kind::Fiber(fiber) = self.kinds.get(port.kind)? else {
            return None;
        };
        let Layout::Scalar(scalar) = self.layouts.get(port.layout)? else {
            return None;
        };
        match (self.kinds.get_fiber(*fiber)?, scalar) {
            (Fiber::Bool, Scalar::I32) => Some((*scalar, true)),
            (Fiber::Int, Scalar::I32) | (Fiber::Real, Scalar::F32 | Scalar::F64) => {
                Some((*scalar, false))
            }
            _ => None,
        }
    }
}

// Sites: a unit's computation, one site at a time

/// The most leaves a field's element may have: one for each [`Leaf`].
const MOST_LEAVES: u64 = 1 << 32;

/// What the check of a [`Sites`] description has found of one field.
struct Known {
    /// The element's fiber and the layout of one element.
    element: FiberRef,
    layout: LayoutRef,
    /// The element's leaf count.
    leaves: u64,
    /// The domain's axis count.
    rank: usize,
    /// The domain's shape entry, by which fields compare domains.
    domain: ShapeEntry,
    /// Whether maps write the field: an output or scratch field.
    written: bool,
}

impl EmittedSites {
    /// Check a description against the unit it was emitted with, and the
    /// site code's target against the unit's code, and keep the three
    /// together; or refuse, with the first defect in the order
    /// [`SiteDefect`] states, and hand the unit back.
    pub fn try_new(emitted: Emitted, sites: Sites, code: SiteCode) -> Result<Self, SiteRefusal> {
        Self::try_new_with_axis_extents(emitted, sites, code, Vec::new())
    }

    /// Check the ordinary site bundle and its optional scalar extent relations.
    pub fn try_new_with_axis_extents(
        emitted: Emitted,
        sites: Sites,
        code: SiteCode,
        axis_extents: Vec<SiteAxisExtent>,
    ) -> Result<Self, SiteRefusal> {
        let same_target = matches!(
            (&emitted.code, &code),
            (Code::Wasm(_), SiteCode::Wasm(_))
                | (Code::Metal(_), SiteCode::Metal(_))
                | (Code::Cuda(_), SiteCode::Cuda(_))
        );
        let checked = if same_target {
            consistent(&emitted.unit, &sites)
                .and_then(|()| check_axis_extents(&emitted.unit, &axis_extents))
        } else {
            Err(SiteDefect::Target)
        };
        match checked {
            Ok(()) => Ok(Self {
                emitted,
                sites,
                code,
                axis_extents,
            }),
            Err(defect) => Err(SiteRefusal { defect, emitted }),
        }
    }

    /// [`EmittedSites::try_new`], dropping the unit on a refusal.
    pub fn new(emitted: Emitted, sites: Sites, code: SiteCode) -> Result<Self, SiteDefect> {
        Self::try_new(emitted, sites, code).map_err(|refusal| refusal.defect)
    }

    /// The unit, as [`Supplier::unit`] supplies it for the same demands and
    /// target.
    pub fn emitted(&self) -> &Emitted {
        &self.emitted
    }

    /// The restatement, consistent with that unit.
    pub fn sites(&self) -> &Sites {
        &self.sites
    }

    /// Scalar extent relations checked against the ordinary input ports.
    pub fn axis_extents(&self) -> &[SiteAxisExtent] {
        &self.axis_extents
    }

    /// The functions, for the target of the unit's code.
    pub fn code(&self) -> &SiteCode {
        &self.code
    }

    /// The three parts, taken out of the bundle: the unit with its code, the
    /// restatement and the functions. A caller can then hand the unit's code
    /// to [`Backend::prepare`] once and keep the description and the site
    /// code beside the checked unit it holds. The parts leave the bundle,
    /// and only [`EmittedSites::try_new`] puts parts together again.
    /// Read the optional extent relations before taking the parts when
    /// specializing inputs. The ordinary unit still binds every scalar.
    pub fn into_parts(self) -> (Emitted, Sites, SiteCode) {
        (self.emitted, self.sites, self.code)
    }
}

fn check_axis_extents(checked: &Checked, extents: &[SiteAxisExtent]) -> Result<(), SiteDefect> {
    let unit = checked.unit();
    let mut seen = HashSet::new();
    for (index, relation) in extents.iter().enumerate() {
        let defect = SiteDefect::AxisExtent(index as u32);
        let scalar = unit
            .inputs
            .get(relation.scalar_input as usize)
            .ok_or(defect)?;
        let domain = unit
            .inputs
            .get(relation.domain_input as usize)
            .ok_or(defect)?;
        if !seen.insert(relation.scalar_input)
            || !matches!(scalar.node, Node::Derived(_))
            || !matches!(unit.kinds.get(scalar.kind), Some(Kind::Fiber(f)) if unit.kinds.get_fiber(*f) == Some(&Fiber::Int))
            || unit.layouts.get(scalar.layout) != Some(&Layout::Scalar(Scalar::I32))
        {
            return Err(defect);
        }
        let Some(Kind::Array { axes, .. }) = unit.kinds.get(domain.kind) else {
            return Err(defect);
        };
        let axis = relation.axis as usize;
        if axis >= axes.len() {
            return Err(defect);
        }
        match domain.shape.as_slice() {
            [ShapeEntry::Runtime(shape)]
                if matches!(checked.producer(*shape), Some(Producer::Input(_))) => {}
            [ShapeEntry::Fixed(ShapeValue::Domain(values))]
                if values
                    .get(axis)
                    .is_some_and(|value| i32::try_from(value.extent).is_ok()) => {}
            _ => return Err(defect),
        }
    }
    Ok(())
}

/// Check a description against its unit, after the target.
fn consistent(checked: &Checked, sites: &Sites) -> Result<(), SiteDefect> {
    let unit = checked.unit();
    if !unit.selected.is_empty() {
        return Err(SiteDefect::Selected);
    }
    let supplied = |shape: ShapeRef| matches!(checked.producer(shape), Some(Producer::Input(_)));
    for (index, port) in unit.inputs.iter().enumerate() {
        if port.assumes.iter().any(|assumed| !supplied(assumed.equals)) {
            return Err(SiteDefect::Assumes {
                input: index as u32,
            });
        }
    }

    let counts = unit.kinds.fiber_scalars();
    let mut fields: Vec<Known> = Vec::with_capacity(sites.fields.len());
    let mut ports: HashSet<(bool, u32)> = HashSet::new();
    let mut named = vec![false; unit.outputs.len()];
    for (index, field) in sites.fields.iter().enumerate() {
        let at = index as u32;
        let known = match *field {
            SiteField::Input(port) | SiteField::Output(port) => {
                let output = matches!(field, SiteField::Output(_));
                let stated = if output {
                    let port = unit.outputs.get(port as usize);
                    port.map(|port| (port.kind, port.layout, &port.shape))
                } else {
                    let port = unit.inputs.get(port as usize);
                    port.map(|port| (port.kind, port.layout, &port.shape))
                };
                let known = stated.and_then(|(kind, layout, shape)| {
                    port_field(unit, &counts, kind, layout, shape, output)
                });
                let known = known.ok_or(SiteDefect::Field(at))?;
                if !ports.insert((output, port)) {
                    return Err(SiteDefect::Repeated(at));
                }
                if output {
                    named[port as usize] = true;
                }
                known
            }
            SiteField::Scratch {
                element,
                layout,
                domain,
            } => {
                let held = Representation::Fiber(element);
                let fits = unit
                    .layouts
                    .holds(layout, &unit.kinds, held, &mut HashMap::new());
                let leaves = counts.get(element.0 as usize).copied().flatten();
                let (Some(of), Some(leaves), true) = (fields.get(domain as usize), leaves, fits)
                else {
                    return Err(SiteDefect::Scratch(at));
                };
                if leaves > MOST_LEAVES {
                    return Err(SiteDefect::Scratch(at));
                }
                Known {
                    element,
                    layout,
                    leaves,
                    rank: of.rank,
                    domain: of.domain.clone(),
                    written: true,
                }
            }
        };
        if let ShapeEntry::Runtime(shape) = known.domain {
            if !supplied(shape) {
                return Err(SiteDefect::Unresolved(at));
            }
        }
        fields.push(known);
    }
    if named.contains(&false) {
        return Err(SiteDefect::Outputs);
    }

    // The tests' frame holds the words of each shape value used, in order.
    let mut words = 0u64;
    for (index, entry) in sites.uses.iter().enumerate() {
        let field = match entry {
            ShapeEntry::Fixed(value) => Some(value_field(value)),
            ShapeEntry::Runtime(shape) => unit
                .shape_fields
                .get(shape.0 as usize)
                .copied()
                .filter(|_| supplied(*shape)),
        };
        let field = field.ok_or(SiteDefect::Use(index as u32))?;
        words = words.saturating_add(frame_words(field));
    }
    for (index, test) in sites.tests.iter().enumerate() {
        if test.words().any(|word| u64::from(word) >= words) {
            return Err(SiteDefect::Test(index as u32));
        }
    }

    // A name means one function in one role.
    let stages: HashSet<&str> = unit
        .stages
        .iter()
        .flat_map(|stage| {
            let fast = stage.fast.as_ref().map(|fast| fast.entry.as_str());
            std::iter::once(stage.entry.as_str()).chain(fast)
        })
        .collect();
    let mut entries: HashSet<&str> = HashSet::new();
    // Leaves yielded by earlier maps, as field and leaf places.
    let mut written: HashSet<(u32, u32)> = HashSet::new();
    for (index, map) in sites.maps.iter().enumerate() {
        let at = index as u32;
        let entry = map.entry.as_str();
        if entry.is_empty() || stages.contains(entry) || !entries.insert(entry) {
            return Err(SiteDefect::Entry { map: at });
        }

        let unknown = SiteDefect::Unknown { map: at };
        let over = fields.get(map.over as usize).ok_or(unknown)?;
        let field_leaf = |field: u32, leaf: Leaf| {
            let known = fields.get(field as usize)?;
            leaf_most(unit, &counts, known.layout, known.element, leaf)
        };
        // The largest value of each operand's leaf.
        let mut most = Vec::with_capacity(map.operands.len());
        for operand in &map.operands {
            let found = match operand {
                Operand::Read { field, leaf, .. } => field_leaf(*field, *leaf),
                Operand::Scalar { input, leaf } => {
                    unit.inputs.get(*input as usize).and_then(|port| {
                        match unit.kinds.get(port.kind) {
                            Some(Kind::Fiber(fiber)) => {
                                leaf_most(unit, &counts, port.layout, *fiber, *leaf)
                            }
                            _ => None,
                        }
                    })
                }
            };
            most.push(found.ok_or(unknown)?);
        }
        for result in &map.results {
            field_leaf(result.field, result.leaf).ok_or(unknown)?;
        }

        let reads = || {
            map.operands
                .iter()
                .enumerate()
                .filter_map(|(place, operand)| match operand {
                    Operand::Read {
                        field,
                        leaf,
                        offset,
                        miss,
                    } => Some((place, *field, *leaf, offset, *miss)),
                    Operand::Scalar { .. } => None,
                })
        };
        for (place, field, _, offset, _) in reads() {
            let rank = fields[field as usize].rank;
            if offset.len() != rank || rank != over.rank {
                return Err(SiteDefect::Rank {
                    map: at,
                    operand: place as u32,
                });
            }
        }
        for (place, _, _, _, miss) in reads() {
            if miss.is_some_and(|bits| bits > most[place]) {
                return Err(SiteDefect::Miss {
                    map: at,
                    operand: place as u32,
                });
            }
        }
        for (place, field, leaf, _, _) in reads() {
            if fields[field as usize].written && !written.contains(&(field, leaf.0)) {
                return Err(SiteDefect::ReadsUnwritten {
                    map: at,
                    operand: place as u32,
                });
            }
        }
        for (place, result) in map.results.iter().enumerate() {
            let known = &fields[result.field as usize];
            if !known.written || known.domain != over.domain {
                return Err(SiteDefect::Result {
                    map: at,
                    result: place as u32,
                });
            }
        }
        written.extend(
            map.results
                .iter()
                .map(|result| (result.field, result.leaf.0)),
        );
    }

    // Every leaf of a written field is yielded exactly once.
    let mut yields: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for result in sites.maps.iter().flat_map(|map| &map.results) {
        let count = yields.entry((result.field, result.leaf.0)).or_insert(0);
        *count = count.saturating_add(1);
    }
    for (index, known) in fields.iter().enumerate() {
        if !known.written {
            continue;
        }
        let field = index as u32;
        // Below `MOST_LEAVES`, every leaf has a place in a `u32`.
        let defect = |leaf: u64| SiteDefect::Written {
            field,
            leaf: Leaf(leaf as u32),
        };
        let mut next = 0u64;
        for (&(_, leaf), &count) in yields.range((field, 0)..=(field, u32::MAX)) {
            let leaf = u64::from(leaf);
            if leaf > next {
                return Err(defect(next));
            }
            if count > 1 {
                return Err(defect(leaf));
            }
            next = leaf + 1;
        }
        if next < known.leaves {
            return Err(defect(next));
        }
    }
    Ok(())
}

/// What the check knows of a port named as a field, or `None` if the port
/// is not an Array with closed and periodic axes whose leaves a [`Leaf`]
/// can number.
fn port_field(
    unit: &Unit,
    counts: &[Option<u64>],
    kind: KindRef,
    layout: LayoutRef,
    shape: &[ShapeEntry],
    written: bool,
) -> Option<Known> {
    let Some(Kind::Array { element, axes }) = unit.kinds.get(kind) else {
        return None;
    };
    let Some(Layout::Array(part)) = unit.layouts.get(layout) else {
        return None;
    };
    let bounded = |axis: &AxisKind| matches!(axis, AxisKind::Closed | AxisKind::Periodic);
    let leaves = counts.get(element.0 as usize).copied().flatten()?;
    if !axes.iter().all(bounded) || leaves > MOST_LEAVES {
        return None;
    }
    Some(Known {
        element: *element,
        layout: *part,
        leaves,
        rank: axes.len(),
        // An Array's one shape field is its domain.
        domain: shape.first()?.clone(),
        written,
    })
}

/// The shape field whose value this is.
fn value_field(value: &ShapeValue) -> ShapeField {
    match value {
        ShapeValue::Presence(_) => ShapeField::Presence,
        ShapeValue::Length(_) => ShapeField::Length,
        ShapeValue::EncodedLength(_) => ShapeField::EncodedLength,
        ShapeValue::Domain(axes) => ShapeField::Domain { rank: axes.len() },
    }
}

/// The words a shape field takes in a frame, as [`Frame`] lays them out,
/// counted without a limit.
fn frame_words(field: ShapeField) -> u64 {
    match field {
        ShapeField::Presence | ShapeField::Length | ShapeField::EncodedLength => 1,
        ShapeField::Domain { rank } => (rank as u64).saturating_mul(2),
    }
}

/// The largest value, as bits, of one leaf of a fiber whose element has the
/// given layout, or `None` if the element has no such leaf. A Bool holds 0
/// or 1, and a Sum's tag the position of one of its variants; any other
/// leaf holds every value of its stored width. The layout must fit the
/// fiber.
///
/// The leaf is found by descending through the layout's parts, so a widely
/// shared fiber is never expanded.
fn leaf_most(
    unit: &Unit,
    counts: &[Option<u64>],
    layout: LayoutRef,
    fiber: FiberRef,
    leaf: Leaf,
) -> Option<u64> {
    let width = |held: Representation| match held {
        Representation::Fiber(fiber) => counts.get(fiber.0 as usize).copied().flatten(),
        Representation::Field(field) => Some(field.scalars()),
        Representation::Scalar(_) | Representation::Endpoint => Some(1),
        Representation::Kind(_) => None,
    };
    let mut layout = layout;
    let mut held = Representation::Fiber(fiber);
    let mut leaf = u64::from(leaf.0);
    // The variant count of the Sum whose tag the descent has entered.
    let mut tag: Option<u64> = None;
    loop {
        let how = unit.layouts.get(layout)?;
        let (place, member) = match held.form(&unit.kinds) {
            RepresentationForm::Scalar(primitive) => {
                let Layout::Scalar(scalar) = how else {
                    return None;
                };
                return (leaf == 0).then_some(match (tag, primitive, scalar) {
                    (Some(variants), ..) => variants.saturating_sub(1),
                    (None, Primitive::Bool, _) => 1,
                    (None, _, Scalar::I32 | Scalar::F32) => u64::from(u32::MAX),
                    (None, _, Scalar::I64 | Scalar::F64) => u64::MAX,
                });
            }
            RepresentationForm::Each(members) => {
                let mut place = 0u64;
                loop {
                    let member = *members.get(usize::try_from(place).ok()?)?;
                    let width = width(member)?;
                    if leaf < width {
                        break (place, member);
                    }
                    leaf -= width;
                    place += 1;
                }
            }
            RepresentationForm::Alike(member, copies) => {
                let width = width(member)?;
                let place = leaf.checked_div(width)?;
                if place >= u64::from(copies) {
                    return None;
                }
                leaf %= width;
                (place, member)
            }
            _ => return None,
        };
        // A Sum fiber's first member is its tag.
        tag = match (place, held) {
            (0, Representation::Fiber(fiber)) => match unit.kinds.get_fiber(fiber) {
                Some(Fiber::Sum(variants)) => Some(variants.len() as u64),
                _ => None,
            },
            _ => None,
        };
        held = member;
        layout = match how {
            Layout::Group(parts) => parts.get(usize::try_from(place).ok()?)?.layout,
            Layout::Repeat { part, count, .. } if place < u64::from(*count) => *part,
            _ => return None,
        };
    }
}

// Backend: a target's device for the runtime

impl Entries {
    pub fn of(unit: &Unit) -> Self {
        let mut names: Vec<String> = unit
            .stages
            .iter()
            .map(|stage| stage.entry.clone())
            .collect();
        let mut stages: Vec<usize> = (0..unit.stages.len()).collect();
        let mut fast = Vec::with_capacity(unit.stages.len());
        let mut windows = Vec::with_capacity(unit.stages.len());
        for (index, stage) in unit.stages.iter().enumerate() {
            windows.push(stage.frame(&unit.shape_fields).window);
            fast.push(stage.fast.as_ref().map(|entry| {
                names.push(entry.entry.clone());
                stages.push(index);
                (names.len() - 1, entry.clone())
            }));
        }
        Self {
            names,
            stages,
            fast,
            windows,
        }
    }

    /// Every entry, by its number.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The stage an entry belongs to.
    pub fn stage(&self, entry: usize) -> usize {
        self.stages[entry]
    }

    /// Validate the window of either entry against the full extent held for
    /// this launch. A stage without an extent has no window.
    pub fn checked_window<'a>(
        &self,
        entry: usize,
        frame: &'a [u64],
        extent: &ShapeValue,
    ) -> Option<Window<'a>> {
        self.windows[*self.stages.get(entry)?]?.read(frame, extent)
    }

    /// The number of the entry a stage launches with these frame words: its
    /// fast entry where the frame passes every one of that entry's tests,
    /// and otherwise its own, which is correct for every frame.
    pub fn launched(&self, stage: usize, frame: &[u64]) -> usize {
        match &self.fast[stage] {
            Some((at, fast)) if fast.holds(frame) => *at,
            _ => stage,
        }
    }
}

impl<B: Backend + ?Sized> Backend for Box<B> {
    fn target(&self) -> Target {
        (**self).target()
    }

    fn supports_request_settlement(&self) -> bool {
        (**self).supports_request_settlement()
    }

    fn now(&self) -> std::time::Duration {
        (**self).now()
    }

    fn memories(&self) -> Vec<Memory> {
        (**self).memories()
    }

    fn reserved(&self, memory: Memory) -> u64 {
        (**self).reserved(memory)
    }

    fn alignment(&self, memory: Memory) -> u64 {
        (**self).alignment(memory)
    }

    fn memory_bytes(&self, memory: Memory) -> u64 {
        (**self).memory_bytes(memory)
    }

    fn arena_generation(&self, memory: Memory) -> Option<u64> {
        (**self).arena_generation(memory)
    }

    fn grow(&mut self, memory: Memory, bytes: u64) -> Result<bool, Fault> {
        (**self).grow(memory, bytes)
    }

    fn prepare(&mut self, unit: &Checked, code: Code) -> Result<Prepared, CodeRefusal> {
        (**self).prepare(unit, code)
    }

    fn release(&mut self, prepared: Prepared) {
        (**self).release(prepared)
    }

    fn code_held(&self) -> usize {
        (**self).code_held()
    }

    fn compact(&mut self, memory: Memory) -> Result<bool, Fault> {
        (**self).compact(memory)
    }

    fn submit(
        &mut self,
        prepared: Prepared,
        entry: usize,
        frame: &[u64],
        extent: Option<&ShapeValue>,
        keep: bool,
        events: &mut dyn FnMut(DeviceEvent<'_>),
    ) -> Result<Submitted, Fault> {
        (**self).submit(prepared, entry, frame, extent, keep, events)
    }

    fn wait(
        &mut self,
        ticket: Submitted,
        kept: Option<&mut [u64]>,
        events: &mut dyn FnMut(DeviceEvent<'_>),
    ) -> Result<(), SettlementFailure> {
        (**self).wait(ticket, kept, events)
    }

    fn finish(&mut self, events: &mut dyn FnMut(DeviceEvent<'_>)) -> Result<(), SettlementFailure> {
        (**self).finish(events)
    }

    fn waits(&self) -> u64 {
        (**self).waits()
    }

    fn read(&self, memory: Memory, offset: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        (**self).read(memory, offset, bytes)
    }

    fn retain_read(
        &mut self,
        region: Region<Memory>,
        bytes: u64,
        keep: std::sync::Arc<dyn Send + Sync>,
    ) -> Result<Option<backend::NativeRead>, Fault> {
        (**self).retain_read(region, bytes, keep)
    }

    fn write(&mut self, memory: Memory, offset: u64, bytes: &[u8]) -> Result<(), Fault> {
        (**self).write(memory, offset, bytes)
    }

    fn retained_run_bytes(&self, memory: Memory) -> Option<u64> {
        (**self).retained_run_bytes(memory)
    }

    fn peak_additional_run_bytes(
        &self,
        operation: RunOperation<'_>,
        memory: Memory,
    ) -> Result<Option<u64>, Fault> {
        (**self).peak_additional_run_bytes(operation, memory)
    }

    fn take_run_high_water(&mut self) -> Option<u64> {
        (**self).take_run_high_water()
    }
}

impl Fault {
    /// How the run stops for this fault.
    pub fn stop(&self) -> Stop {
        match self.cause {
            Cause::Code => Stop::Invariant,
            Cause::Device => Stop::Device,
        }
    }
}
