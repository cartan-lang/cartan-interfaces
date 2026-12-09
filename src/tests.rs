//! Tests for structural validation.

mod decisions {
    use crate::*;
    use std::sync::Arc;

    #[test]
    fn a_step_decision_checks_its_scalar_and_the_writes_of_each_arm() {
        let mut program = Program::default();
        let fiber = program.kinds.fiber(Fiber::Int);
        let int = program.kinds.define(Kind::Fiber(fiber));
        let fiber = program.kinds.fiber(Fiber::Bool);
        let boolean = program.kinds.define(Kind::Fiber(fiber));
        let (x, h) = (StateId(1), StateId(2));
        for (node, label) in [(Node::State(x), "x"), (Node::State(h), "h")] {
            program.declared.push(Declared {
                node,
                label: label.into(),
                kind: int,
                written: None,
            });
        }
        let text = Arc::new(SourceText {
            name: Some("model.cart".into()),
            text: "ok stiff stop".into(),
        });
        let site = |bytes| WrittenRange {
            source: text.clone(),
            bytes,
        };
        let decide = StepDecision {
            expression: Expression {
                node: Node::Derived(DerivedId(7)),
                kind: int,
            },
            arms: vec![
                StepArm {
                    variant: "ok".into(),
                    location: site(0..2),
                    action: StepAction::Commit { writes: vec![x, h] },
                },
                StepArm {
                    variant: "stiff".into(),
                    location: site(3..8),
                    action: StepAction::Commit { writes: vec![h] },
                },
                StepArm {
                    variant: "stop".into(),
                    location: site(9..13),
                    action: StepAction::Exit,
                },
            ],
        };
        let update = |decision| Update {
            id: UpdateId(0),
            writes: vec![x, h],
            decision,
        };
        assert_eq!(update(None).check_decision(&program), Ok(()));
        let checked = |d| update(Some(d)).check_decision(&program);
        assert_eq!(checked(decide.clone()), Ok(()));
        // Several arms write, and an arm that writes nothing still steps.
        let mut quiet = decide.clone();
        quiet.arms[2].action = StepAction::Commit { writes: vec![] };
        assert_eq!(checked(quiet), Ok(()));
        let mut bad = decide.clone();
        bad.expression.kind = boolean;
        assert_eq!(checked(bad), Err(DecisionDefect::Kind));
        let mut bad = decide.clone();
        bad.arms.truncate(1);
        assert_eq!(checked(bad), Err(DecisionDefect::Arms));
        let mut bad = decide.clone();
        bad.arms[1].variant = "ok".into();
        assert_eq!(checked(bad), Err(DecisionDefect::Variant { arm: 1 }));
        let mut bad = decide.clone();
        bad.arms[0].location = site(3..99);
        assert_eq!(checked(bad), Err(DecisionDefect::Location { arm: 0 }));
        for writes in [vec![h, h], vec![StateId(0)]] {
            let mut bad = decide.clone();
            bad.arms[1].action = StepAction::Commit { writes };
            assert_eq!(checked(bad), Err(DecisionDefect::ArmWrites { arm: 1 }));
        }
        // `x` is in the write set, and no arm writes it.
        let mut bad = decide.clone();
        bad.arms[0].action = StepAction::Commit { writes: vec![h] };
        assert_eq!(checked(bad), Err(DecisionDefect::Writes));
        // An update without a decision has its write set checked too.
        for writes in [vec![], vec![x, x], vec![x, x, h], vec![x, h, StateId(0)]] {
            for decision in [None, Some(decide.clone())] {
                let mut bad = update(decision);
                bad.writes = writes.clone();
                assert_eq!(bad.check_decision(&program), Err(DecisionDefect::Writes));
            }
        }
    }
}

mod kind {
    use crate::*;

    fn named<R: Copy>(members: &[(&str, R)]) -> Vec<(String, R)> {
        members
            .iter()
            .map(|(name, member)| (name.to_string(), *member))
            .collect()
    }

    /// The kind corresponding to a single fiber.
    fn whole(kinds: &mut Kinds, fiber: Fiber) -> KindRef {
        let fiber = kinds.fiber(fiber);
        kinds.define(Kind::Fiber(fiber))
    }

    #[test]
    fn nested_structs_with_array_members_state_each_kind_once() {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let int = kinds.fiber(Fiber::Int);
        let particle = kinds.fiber(Fiber::Product(named(&[("mass", real), ("id", int)])));
        let field = kinds.define(Kind::Array {
            element: particle,
            axes: vec![AxisKind::Closed],
        });
        let time = kinds.define(Kind::Fiber(real));
        let level = named(&[("cells", field), ("ghosts", field), ("time", time)]);
        let level = kinds.define(Kind::Struct(level));
        let mesh = kinds.define(Kind::Struct(named(&[("coarse", level), ("fine", level)])));
        let pair = kinds.define(Kind::Tuple(vec![mesh, mesh]));
        assert_eq!(kinds.check(), Ok(()));

        // Nesting preserves three fiber definitions and five kind
        // definitions.
        assert_eq!((kinds.fibers.len(), kinds.kinds.len()), (3, 5));
        // Redefinition returns the existing reference without adding an
        // entry.
        assert_eq!(kinds.fiber(Fiber::Real), real);
        assert_eq!(kinds.define(Kind::Fiber(real)), time);
        assert_eq!((kinds.fibers.len(), kinds.kinds.len()), (3, 5));

        // Each level has two Arrays of two scalars and one Real.
        assert_eq!(
            kinds.scalar_counts()[pair.0 as usize],
            Some(2 * 2 * (2 + 2 + 1))
        );
        // Each Array member has its own domain: eight domains in total.
        let domains = vec![ShapeField::Domain { rank: 1 }; 8];
        assert_eq!(kinds.shape_fields(pair), domains);
    }

    #[test]
    fn sharing_keeps_a_doubling_kind_small() {
        // Forty Tuples, each holding the one before it twice.
        let mut kinds = Kinds::default();
        let mut kind = whole(&mut kinds, Fiber::Real);
        for _ in 0..40 {
            kind = kinds.define(Kind::Tuple(vec![kind, kind]));
        }
        assert_eq!(kinds.check(), Ok(()));
        assert_eq!(kinds.kinds.len(), 41);
        // Count 2^40 scalars without expanding their representation.
        assert_eq!(kinds.scalar_counts()[kind.0 as usize], Some(1 << 40));
        // Cross-table comparison visits each shared pair once.
        assert!(kinds.same(kind, &kinds.clone(), kind));
    }

    #[test]
    fn the_same_kind_in_two_tables_is_recognized_whatever_its_place() {
        let mut ours = Kinds::default();
        let real = whole(&mut ours, Fiber::Real);
        let ours_state = ours.define(Kind::Optional(real));
        let mut theirs = Kinds::default();
        whole(&mut theirs, Fiber::Int);
        let real = whole(&mut theirs, Fiber::Real);
        let theirs_state = theirs.define(Kind::Optional(real));
        assert_ne!(ours_state, theirs_state);
        assert!(ours.same(ours_state, &theirs, theirs_state));
        assert!(!ours.same(ours_state, &theirs, real));
    }

    #[test]
    fn a_struct_is_not_a_product_and_a_tuple_is_not_a_vector() {
        // The types exclude Arrays of Structs: an Array element must be a
        // fiber.
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let member = kinds.define(Kind::Fiber(real));
        let product = Fiber::Product(named(&[("x", real), ("y", real)]));
        let product = whole(&mut kinds, product);
        let structure = kinds.define(Kind::Struct(named(&[("x", member), ("y", member)])));
        let vector = Fiber::Vector {
            over: Field::Real,
            count: 2,
        };
        let vector = whole(&mut kinds, vector);
        let tuple = kinds.define(Kind::Tuple(vec![member, member]));
        assert_eq!(kinds.check(), Ok(()));
        assert!(!kinds.same(product, &kinds, structure));
        assert!(!kinds.same(vector, &kinds, tuple));
    }

    #[test]
    fn a_table_is_refused_for_each_broken_rule() {
        let fibers = |fibers: Vec<Fiber>| {
            let kinds = Vec::new();
            Kinds { fibers, kinds }.check()
        };
        let kinds = |kinds: Vec<Kind>| {
            let fibers = vec![Fiber::Real];
            Kinds { fibers, kinds }.check()
        };
        let variant = |name: &str| (name.to_string(), None);
        let (first, again) = (FiberRef(0), FiberRef(1));

        // A fiber may not refer to itself or to a later fiber.
        let itself = fibers(vec![Fiber::Product(named(&[("x", first)]))]);
        let defect = KindDefect::FiberNotYetStated {
            at: first,
            names: first,
        };
        assert_eq!(itself, Err(defect));
        // A Sum requires at least two distinctly named variants.
        let malformed = Err(KindDefect::Malformed { at: first });
        assert_eq!(fibers(vec![Fiber::Sum(vec![variant("Only")])]), malformed);
        let twice = vec![variant("Same"), variant("Same")];
        assert_eq!(fibers(vec![Fiber::Sum(twice)]), malformed);
        // A Vector requires at least one component over a supported field.
        let vector = |over, count| fibers(vec![Fiber::Vector { over, count }]);
        assert_eq!(vector(Field::Rational, 3), Ok(()));
        assert_eq!(vector(Field::Complex, 3), Ok(()));
        assert_eq!(vector(Field::Real, 0), malformed);
        // Fiber definitions are unique.
        let defect = KindDefect::FiberStatedTwice { first, again };
        assert_eq!(fibers(vec![Fiber::Real, Fiber::Real]), Err(defect));

        let (first, again) = (KindRef(0), KindRef(1));
        let real = Kind::Fiber(FiberRef(0));
        // Kind references must identify an existing fiber.
        let names = FiberRef(5);
        let defect = KindDefect::UnknownFiber { at: first, names };
        assert_eq!(kinds(vec![Kind::Fiber(names)]), Err(defect));
        // A kind may not refer to itself or to a later kind.
        let itself = kinds(vec![real.clone(), Kind::Optional(again)]);
        let defect = KindDefect::NotYetStated {
            at: again,
            names: again,
        };
        assert_eq!(itself, Err(defect));
        // An Optional never directly holds an Optional.
        let optional = Kind::Optional(first);
        let nested = kinds(vec![real.clone(), optional, Kind::Optional(again)]);
        assert_eq!(nested, Err(KindDefect::NestedOptional { at: KindRef(2) }));
        // Kind definitions are unique.
        let defect = KindDefect::StatedTwice { first, again };
        assert_eq!(kinds(vec![real.clone(), real]), Err(defect));
    }

    #[test]
    fn a_fiber_whose_storage_is_not_described_answers_nothing() {
        let mut kinds = Kinds::default();
        let at = kinds.fiber(Fiber::Vector {
            over: Field::Real,
            count: 3,
        });
        let facing = kinds.fiber(Fiber::SO3);
        let pose = kinds.fiber(Fiber::Product(named(&[("at", at), ("facing", facing)])));
        let [at, facing, pose] = [at, facing, pose].map(|fiber| kinds.define(Kind::Fiber(fiber)));
        assert_eq!(kinds.check(), Ok(()));
        // Unsupported storage propagates through composite kinds.
        let counts = kinds.scalar_counts();
        assert_eq!(counts[at.0 as usize], Some(3));
        assert_eq!(counts[facing.0 as usize], None);
        assert_eq!(counts[pose.0 as usize], None);
    }

    /// The Sum of an Int payload or a unit variant, as a Sum fiber and as a
    /// braced Sum, in one table.
    fn both_sums(kinds: &mut Kinds) -> (KindRef, KindRef) {
        let int = kinds.fiber(Fiber::Int);
        let fiber = kinds.fiber(Fiber::Sum(vec![
            ("ok".to_string(), Some(int)),
            ("retry".to_string(), None),
        ]));
        let fiber = kinds.define(Kind::Fiber(fiber));
        let payload = kinds.define(Kind::Fiber(int));
        let braced = kinds.define(Kind::Sum(vec![
            ("ok".to_string(), Some(payload)),
            ("retry".to_string(), None),
        ]));
        (fiber, braced)
    }

    #[test]
    fn a_braced_sum_is_not_a_sum_fiber_even_when_every_payload_is_one() {
        let mut kinds = Kinds::default();
        let (fiber, braced) = both_sums(&mut kinds);
        assert_eq!(kinds.check(), Ok(()));
        assert_ne!(fiber, braced);
        assert!(!kinds.same(fiber, &kinds, braced));
        // Each is written as a document writes it.
        assert_eq!(kinds.notation(fiber), "(ok: Int | retry)");
        assert_eq!(kinds.notation(braced), "{ok: Int | retry}");
        // Both hold a tag and one Int, and neither has a shape field.
        let counts = kinds.scalar_counts();
        assert_eq!(counts[fiber.0 as usize], Some(2));
        assert_eq!(counts[braced.0 as usize], Some(2));
        assert_eq!(kinds.shape_fields(braced), []);
        // A braced Sum is stated once, and found again in another table
        // wherever it stands there.
        let mut other = Kinds::default();
        let real = other.fiber(Fiber::Real);
        other.define(Kind::Fiber(real));
        let (_, again) = both_sums(&mut other);
        assert_ne!(again, braced);
        assert!(kinds.same(braced, &other, again));
        // A roster differing in a name or a payload is another Sum.
        let int = kinds.define(Kind::Fiber(FiberRef(0)));
        for variants in [
            vec![("ok", Some(int)), ("again", None)],
            vec![("ok", None), ("retry", None)],
            vec![("retry", None), ("ok", Some(int))],
        ] {
            let mut other = Kinds::default();
            let int = other.fiber(Fiber::Int);
            let int = other.define(Kind::Fiber(int));
            let variants = variants
                .into_iter()
                .map(|(name, payload)| (name.to_string(), payload.map(|_| int)))
                .collect();
            let differs = other.define(Kind::Sum(variants));
            assert_eq!(other.check(), Ok(()));
            assert!(!kinds.same(braced, &other, differs));
        }
    }

    #[test]
    fn a_braced_sum_holds_any_kind_and_keeps_each_payloads_shape_in_order() {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let cells = kinds.define(Kind::Array {
            element: real,
            axes: vec![AxisKind::Closed],
        });
        let text = kinds.define(Kind::String);
        let scalar = kinds.define(Kind::Fiber(real));
        let maybe = kinds.define(Kind::Optional(scalar));
        let report = kinds.define(Kind::Struct(named(&[("why", text), ("cells", cells)])));
        let trial = kinds.define(Kind::Sum(vec![
            ("success".to_string(), Some(cells)),
            ("retry".to_string(), None),
            ("failed".to_string(), Some(report)),
            ("partial".to_string(), Some(maybe)),
        ]));
        // A Sum may be a payload and a member, never an Array element.
        let nested = kinds.define(Kind::Sum(vec![
            ("trial".to_string(), Some(trial)),
            ("skipped".to_string(), None),
        ]));
        let held = kinds.define(Kind::Struct(named(&[
            ("outcome", nested),
            ("cells", cells),
        ])));
        assert_eq!(kinds.check(), Ok(()));
        // Every payload's shape fields in declared order; the tag has none.
        assert_eq!(
            kinds.shape_fields(trial),
            [
                ShapeField::Domain { rank: 1 },
                ShapeField::EncodedLength,
                ShapeField::Domain { rank: 1 },
                ShapeField::Presence,
            ]
        );
        assert_eq!(kinds.shape_fields(held).len(), 5);
        assert_eq!(kinds.shape_field_counts()[held.0 as usize], Some(5));
        assert_eq!(
            kinds.notation(held),
            "{outcome: {trial: {success: Array<Real, 1> | retry | \
             failed: {why: String, cells: Array<Real, 1>} | partial: Real|None} \
             | skipped}, cells: Array<Real, 1>}"
        );
    }

    #[test]
    fn a_braced_sum_needs_two_distinct_variants_and_earlier_payloads() {
        let kinds = |kinds: Vec<Kind>| {
            let fibers = vec![Fiber::Int];
            Kinds { fibers, kinds }.check()
        };
        let int = Kind::Fiber(FiberRef(0));
        let sum = |variants: &[(&str, Option<u32>)]| {
            Kind::Sum(
                variants
                    .iter()
                    .map(|(name, payload)| (name.to_string(), payload.map(KindRef)))
                    .collect(),
            )
        };
        let malformed = Err(KindDefect::MalformedKind { at: KindRef(1) });
        assert_eq!(
            kinds(vec![int.clone(), sum(&[("only", Some(0))])]),
            malformed
        );
        let twice = sum(&[("same", Some(0)), ("same", None)]);
        assert_eq!(kinds(vec![int.clone(), twice]), malformed);
        // A payload refers to an earlier kind.
        let later = sum(&[("ok", Some(1)), ("retry", None)]);
        let defect = KindDefect::NotYetStated {
            at: KindRef(1),
            names: KindRef(1),
        };
        assert_eq!(kinds(vec![int.clone(), later]), Err(defect));
        // A braced Sum is stated once.
        let ok = sum(&[("ok", Some(0)), ("retry", None)]);
        let defect = KindDefect::StatedTwice {
            first: KindRef(1),
            again: KindRef(2),
        };
        assert_eq!(kinds(vec![int, ok.clone(), ok]), Err(defect));
    }
}

mod layout {
    use crate::*;

    #[test]
    fn range_forms_keep_endpoint_width_and_compose_as_tuple_members() {
        let mut kinds = Kinds::default();
        let mut layouts = Layouts::default();
        let endpoint = layouts.define(Layout::Scalar(Scalar::I64));
        let short = layouts.define(Layout::Scalar(Scalar::I32));
        let mut members = Vec::new();
        let mut parts = Vec::new();
        let mut plane = 0;
        for (form, count) in [
            (AxisKind::Open, 0),
            (AxisKind::Closed, 2),
            (AxisKind::OpenAbove, 1),
            (AxisKind::OpenBelow, 1),
            (AxisKind::Periodic, 2),
        ] {
            let kind = kinds.define(Kind::Range(form));
            let group = |layout| (0..count).map(|i| part(layout, i, 0)).collect();
            let layout = layouts.define(Layout::Group(group(endpoint)));
            let narrow = layouts.define(Layout::Group(group(short)));
            assert!(layouts.fits(layout, &kinds, kind));
            assert_eq!(layouts.fits(narrow, &kinds, kind), count == 0);
            let wrong_arity = layouts.define(Layout::Group(
                (0..count + 1).map(|i| part(endpoint, i, 0)).collect(),
            ));
            assert!(!layouts.fits(wrong_arity, &kinds, kind));
            for &earlier in &members {
                assert!(!kinds.same(kind, &kinds, earlier));
            }
            let singleton = kinds.define(Kind::Tuple(vec![kind]));
            assert!(!kinds.same(kind, &kinds, singleton));
            assert_eq!(
                kinds.scalar_counts()[kind.0 as usize],
                Some(u64::from(count))
            );
            assert!(kinds.shape_fields(kind).is_empty());
            let optional = kinds.define(Kind::Optional(kind));
            assert_eq!(kinds.shape_fields(optional), vec![ShapeField::Presence]);
            members.push(kind);
            parts.push(part(layout, plane, 0));
            plane += count;
        }
        let tuple = kinds.define(Kind::Tuple(members));
        let layout = layouts.define(Layout::Group(parts));
        assert_eq!(kinds.check(), Ok(()));
        assert!(layouts.fits(layout, &kinds, tuple));
        let measured = layouts.measure(8).unwrap();
        assert_eq!(measured.facts[layout.0 as usize], 0);
        assert_eq!(measured.planes[layout.0 as usize], 6);
        let mut reordered = Kinds::default();
        let periodic = reordered.define(Kind::Range(AxisKind::Periodic));
        let expected = kinds.define(Kind::Range(AxisKind::Periodic));
        assert!(kinds.same(expected, &reordered, periodic));
    }

    fn part(layout: LayoutRef, plane: u32, offset: u32) -> Part {
        Part {
            layout,
            plane: Plane(plane),
            offset,
        }
    }

    /// Kinds for an Array whose Product element contains a Real and an Int.
    fn particles() -> (Kinds, KindRef) {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let int = kinds.fiber(Fiber::Int);
        let members = vec![("mass".to_string(), real), ("id".to_string(), int)];
        let particle = kinds.fiber(Fiber::Product(members));
        let field = kinds.define(Kind::Array {
            element: particle,
            axes: vec![AxisKind::Closed],
        });
        (kinds, field)
    }

    #[test]
    fn one_kind_may_be_laid_out_whole_or_by_component() {
        let (kinds, field) = particles();
        let mut layouts = Layouts::default();
        let real = layouts.define(Layout::Scalar(Scalar::F64));
        let int = layouts.define(Layout::Scalar(Scalar::I32));

        // Both Product components occupy one 12-byte element.
        let whole = layouts.define(Layout::Group(vec![part(real, 0, 0), part(int, 0, 8)]));
        let whole = layouts.define(Layout::Array(whole));
        // Each component occupies a separate plane.
        let apart = layouts.define(Layout::Group(vec![part(real, 0, 0), part(int, 1, 0)]));
        let apart = layouts.define(Layout::Array(apart));

        let measures = layouts.measure(8).unwrap();
        assert!(layouts.fits(whole, &kinds, field));
        assert!(layouts.fits(apart, &kinds, field));
        assert_eq!(measures.spans[whole.0 as usize], [(0, 12)]);
        assert_eq!(measures.spans[apart.0 as usize], [(0, 8), (0, 4)]);
        // Either layout gives the Array one shape field: its domain.
        assert_eq!(measures.facts[whole.0 as usize], 1);
        assert_eq!(measures.facts[apart.0 as usize], 1);
    }

    #[test]
    fn a_layout_must_follow_its_kind() {
        let (kinds, field) = particles();
        let mut layouts = Layouts::default();
        let real = layouts.define(Layout::Scalar(Scalar::F64));
        let long = layouts.define(Layout::Scalar(Scalar::I64));
        // Invalid integer representation of a Real.
        let wrong = layouts.define(Layout::Group(vec![part(long, 0, 0), part(long, 0, 8)]));
        let wrong = layouts.define(Layout::Array(wrong));
        // A missing Product component.
        let short = layouts.define(Layout::Group(vec![part(real, 0, 0)]));
        let short = layouts.define(Layout::Array(short));
        layouts.measure(8).unwrap();
        assert!(!layouts.fits(wrong, &kinds, field));
        assert!(!layouts.fits(short, &kinds, field));
        // An element layout without the required enclosing Array.
        assert!(!layouts.fits(real, &kinds, field));
    }

    #[test]
    fn parts_and_copies_may_not_share_bytes() {
        let table = |definitions: Vec<Layout>| Layouts { definitions }.measure(8).err();
        let real = Layout::Scalar(Scalar::F64);
        let at = LayoutRef(1);

        // The second scalar overlaps the first at a four-byte offset.
        let clash = Layout::Group(vec![part(LayoutRef(0), 0, 0), part(LayoutRef(0), 0, 4)]);
        let overlap = LayoutDefect::PartsOverlap {
            at,
            first: 0,
            second: 1,
        };
        assert_eq!(table(vec![real.clone(), clash]), Some(overlap));

        // Eight-byte scalars overlap at a four-byte stride.
        let crowded = Layout::Repeat {
            part: LayoutRef(0),
            count: 3,
            plane_step: 0,
            offset_step: 4,
        };
        assert!(matches!(
            table(vec![real.clone(), crowded]),
            Some(LayoutDefect::CopiesOverlap { .. })
        ));

        // The element of an Array may not itself hold an Array.
        let nested = vec![real, Layout::Array(LayoutRef(0)), Layout::Array(at)];
        let at = LayoutRef(2);
        assert_eq!(table(nested), Some(LayoutDefect::FactsInElement { at }));
    }

    #[test]
    fn a_wide_vector_is_laid_out_once_not_once_per_component() {
        let mut kinds = Kinds::default();
        let wide = kinds.fiber(Fiber::Vector {
            over: Field::Complex,
            count: 1000,
        });
        let field = kinds.define(Kind::Array {
            element: wide,
            axes: vec![AxisKind::Closed],
        });
        assert_eq!(kinds.check(), Ok(()));

        let mut layouts = Layouts::default();
        let scalar = layouts.define(Layout::Scalar(Scalar::F32));
        let pair = layouts.define(Layout::Repeat {
            part: scalar,
            count: 2,
            plane_step: 0,
            offset_step: 4,
        });
        let row = layouts.define(Layout::Repeat {
            part: pair,
            count: 1000,
            plane_step: 0,
            offset_step: 8,
        });
        let array = layouts.define(Layout::Array(row));

        // Four definitions represent two thousand scalars per element.
        assert_eq!(layouts.definitions.len(), 4);
        let measures = layouts.measure(1).unwrap();
        assert_eq!(measures.spans[array.0 as usize], [(0, 8000)]);
        assert!(layouts.fits(array, &kinds, field));
    }

    #[test]
    fn a_struct_keeps_each_array_member_in_its_own_planes_with_its_own_domain() {
        let (mut kinds, field) = particles();
        let real = kinds.fiber(Fiber::Real);
        let real = kinds.define(Kind::Fiber(real));
        let level = vec![
            ("cells".to_string(), field),
            ("ghosts".to_string(), field),
            ("time".to_string(), real),
        ];
        let level = kinds.define(Kind::Struct(level));
        let mesh = vec![("coarse".to_string(), level), ("fine".to_string(), level)];
        let mesh = kinds.define(Kind::Struct(mesh));

        let mut layouts = Layouts::default();
        let scalar = layouts.define(Layout::Scalar(Scalar::F64));
        let id = layouts.define(Layout::Scalar(Scalar::I32));
        let particle = layouts.define(Layout::Group(vec![part(scalar, 0, 0), part(id, 0, 8)]));
        let array = layouts.define(Layout::Array(particle));
        let level_layout = vec![part(array, 0, 0), part(array, 1, 0), part(scalar, 2, 0)];
        let level_layout = layouts.define(Layout::Group(level_layout));
        let mesh_layout = vec![part(level_layout, 0, 0), part(level_layout, 3, 0)];
        let mesh_layout = layouts.define(Layout::Group(mesh_layout));

        // Six definitions lay out both levels of both meshes.
        assert_eq!(layouts.definitions.len(), 6);
        let measures = layouts.measure(6).unwrap();
        assert!(layouts.fits(mesh_layout, &kinds, mesh));
        assert_eq!(measures.planes[mesh_layout.0 as usize], 6);
        // Four Arrays require four domain fields.
        assert_eq!(measures.facts[mesh_layout.0 as usize], 4);
    }

    #[test]
    fn a_sum_is_laid_out_as_a_tag_then_every_payload() {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let complex = kinds.fiber(Fiber::Complex);
        let shape = kinds.fiber(Fiber::Sum(vec![
            ("Point".to_string(), None),
            ("Segment".to_string(), Some(real)),
            ("Phase".to_string(), Some(complex)),
        ]));
        let shape = kinds.define(Kind::Fiber(shape));

        let mut layouts = Layouts::default();
        let tag = layouts.define(Layout::Scalar(Scalar::I32));
        let scalar = layouts.define(Layout::Scalar(Scalar::F32));
        let pair = layouts.define(Layout::Repeat {
            part: scalar,
            count: 2,
            plane_step: 0,
            offset_step: 4,
        });
        // The tag, then the Real of `Segment`, then the two Reals of `Phase`.
        let parts = vec![part(tag, 0, 0), part(scalar, 0, 4), part(pair, 0, 8)];
        let sum = layouts.define(Layout::Group(parts));
        // The same payload layout with its required tag omitted.
        let untagged = layouts.define(Layout::Group(vec![part(scalar, 0, 4), part(pair, 0, 8)]));

        let measures = layouts.measure(1).unwrap();
        assert!(layouts.fits(sum, &kinds, shape));
        assert!(!layouts.fits(untagged, &kinds, shape));
        assert_eq!(measures.spans[sum.0 as usize], [(0, 16)]);
    }

    #[test]
    fn one_layout_may_hold_a_bool_and_an_int_and_only_the_kind_tells_them_apart() {
        let mut kinds = Kinds::default();
        let flag = kinds.fiber(Fiber::Bool);
        let flag = kinds.define(Kind::Fiber(flag));
        let count = kinds.fiber(Fiber::Int);
        let count = kinds.define(Kind::Fiber(count));
        let pair = kinds.define(Kind::Tuple(vec![flag, count]));
        let real = kinds.fiber(Fiber::Real);
        let choice = kinds.fiber(Fiber::Sum(vec![
            ("None".to_string(), None),
            ("Some".to_string(), Some(real)),
        ]));

        let mut layouts = Layouts::default();
        let word = layouts.define(Layout::Scalar(Scalar::I32));
        let words = layouts.define(Layout::Repeat {
            part: word,
            count: 2,
            plane_step: 0,
            offset_step: 4,
        });
        assert!(layouts.fits(words, &kinds, pair));

        let RepresentationForm::Each(members) = Representation::Kind(pair).form(&kinds) else {
            panic!("a Tuple reads as its members in order");
        };
        let forms: Vec<_> = members.iter().map(|member| member.form(&kinds)).collect();
        assert_eq!(
            forms,
            [
                RepresentationForm::Scalar(Primitive::Bool),
                RepresentationForm::Scalar(Primitive::Int)
            ]
        );
        assert_eq!(
            Representation::Fiber(choice).form(&kinds),
            RepresentationForm::Each(vec![
                Representation::Scalar(Primitive::Int),
                Representation::Fiber(real),
            ])
        );
    }

    /// A braced Sum of an Array of Reals or a unit variant.
    fn trial() -> (Kinds, KindRef) {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let cells = kinds.define(Kind::Array {
            element: real,
            axes: vec![AxisKind::Closed],
        });
        let trial = kinds.define(Kind::Sum(vec![
            ("success".to_string(), Some(cells)),
            ("retry".to_string(), None),
        ]));
        (kinds, trial)
    }

    #[test]
    fn a_braced_sum_is_laid_out_as_a_tag_then_each_payload_in_its_own_planes() {
        let (kinds, trial) = trial();
        let mut layouts = Layouts::default();
        let tag = layouts.define(Layout::Scalar(Scalar::I32));
        let real = layouts.define(Layout::Scalar(Scalar::F64));
        let cells = layouts.define(Layout::Array(real));
        // The tag in plane 0, the Array in plane 1 with its own domain.
        let sum = layouts.define(Layout::Group(vec![part(tag, 0, 0), part(cells, 1, 0)]));
        let measures = layouts.measure(2).unwrap();
        assert!(layouts.fits(sum, &kinds, trial));
        assert_eq!(measures.planes[sum.0 as usize], 2);
        assert_eq!(measures.facts[sum.0 as usize], 1);
        assert_eq!(kinds.shape_fields(trial), [ShapeField::Domain { rank: 1 }]);

        // A tag that is not an Int, a missing tag and a missing payload are
        // all refused.
        let wide = layouts.define(Layout::Scalar(Scalar::F32));
        let real_tag = layouts.define(Layout::Group(vec![part(wide, 0, 0), part(cells, 1, 0)]));
        let untagged = layouts.define(Layout::Group(vec![part(cells, 1, 0)]));
        let bare = layouts.define(Layout::Group(vec![part(tag, 0, 0)]));
        let extra = layouts.define(Layout::Group(vec![
            part(tag, 0, 0),
            part(cells, 1, 0),
            part(cells, 2, 0),
        ]));
        layouts.measure(3).unwrap();
        for wrong in [real_tag, untagged, bare, extra] {
            assert!(!layouts.fits(wrong, &kinds, trial));
        }
        // The layout of a Sum fiber with the same roster does not fit: its
        // payload is a fiber, not an Array.
        let mut fiber = Kinds::default();
        let payload = fiber.fiber(Fiber::Real);
        let sum_fiber = fiber.fiber(Fiber::Sum(vec![
            ("success".to_string(), Some(payload)),
            ("retry".to_string(), None),
        ]));
        let sum_fiber = fiber.define(Kind::Fiber(sum_fiber));
        let flat = layouts.define(Layout::Group(vec![part(tag, 0, 0), part(real, 0, 8)]));
        layouts.measure(3).unwrap();
        assert!(layouts.fits(flat, &fiber, sum_fiber));
        assert!(!layouts.fits(flat, &kinds, trial));
        assert!(!layouts.fits(sum, &fiber, sum_fiber));
    }
}

mod unit {
    use crate::*;

    /// Extract a validation defect when present.
    trait Outcome {
        fn defect(self) -> Option<Defect>;
    }

    impl Outcome for Result<Checked, Refusal> {
        fn defect(self) -> Option<Defect> {
            match self {
                Err(Refusal::Defect(defect)) => Some(defect),
                _ => None,
            }
        }
    }

    const NODE: Node = Node::State(StateId(0));
    const STATE: Demand = Demand::Value(NODE);
    const RESULT: PortRef = PortRef::Output(0);

    fn need(element_bytes: u32, capacity: Vec<ShapeEntry>) -> Need {
        Need {
            memory: Memory::Device(0),
            element_bytes,
            align: 8,
            capacity: Capacity(capacity),
        }
    }

    fn cells(count: u64) -> ShapeEntry {
        ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis {
            origin: 0,
            extent: count,
        }]))
    }

    fn at(field: u32) -> ShapeEntry {
        ShapeEntry::Runtime(ShapeRef(field))
    }

    fn out(element_bytes: u32) -> Storage {
        Storage::Output(need(element_bytes, vec![cells(4)]))
    }

    /// Construct a stage with the specified writes, shape dependencies and
    /// shape outputs.
    fn stage(writes: &[u32], uses: &[u32], determines: &[u32]) -> Stage {
        let fields = |fields: &[u32]| fields.iter().map(|field| ShapeRef(*field)).collect();
        Stage {
            entry: String::new(),
            reads: Vec::new(),
            writes: writes.iter().map(|slot| Slot(*slot)).collect(),
            uses: fields(uses),
            determines: fields(determines),
            extent: None,
            fast: None,
        }
    }

    fn part(layout: LayoutRef, plane: u32, offset: u32) -> Part {
        Part {
            layout,
            plane: Plane(plane),
            offset,
        }
    }

    fn slots(count: usize) -> Vec<Slot> {
        (0..count as u32).map(Slot).collect()
    }

    type Parts = (KindRef, LayoutRef, Vec<ShapeEntry>, Vec<Slot>);

    impl From<Parts> for InputPort {
        fn from((kind, layout, shape, planes): Parts) -> Self {
            InputPort {
                node: NODE,
                kind,
                layout,
                shape,
                planes,
                assumes: Vec::new(),
            }
        }
    }

    impl From<Parts> for OutputPort {
        fn from((kind, layout, shape, planes): Parts) -> Self {
            OutputPort {
                demand: STATE,
                kind,
                layout,
                shape,
                planes,
            }
        }
    }

    /// Unit tables with construction helpers.
    #[derive(Default)]
    struct Tables {
        kinds: Kinds,
        layouts: Layouts,
    }

    impl Tables {
        /// A rank-1 Array of one scalar fiber, stored as the given scalar.
        fn array(&mut self, element: Fiber, stored: Scalar) -> (KindRef, LayoutRef) {
            let element = self.kinds.fiber(element);
            let kind = self.kinds.define(Kind::Array {
                element,
                axes: vec![AxisKind::Closed],
            });
            let scalar = self.layouts.define(Layout::Scalar(stored));
            (kind, self.layouts.define(Layout::Array(scalar)))
        }

        fn reals(&mut self) -> (KindRef, LayoutRef) {
            self.array(Fiber::Real, Scalar::F64)
        }

        /// Construct an input or output State port.
        fn port<P: From<Parts>>(
            &self,
            kind: KindRef,
            layout: LayoutRef,
            shape: Vec<ShapeEntry>,
            planes: &[u32],
        ) -> P {
            let planes = planes.iter().map(|slot| Slot(*slot)).collect();
            P::from((kind, layout, shape, planes))
        }

        fn unit(self) -> Unit {
            Unit {
                kinds: self.kinds,
                layouts: self.layouts,
                ..Unit::default()
            }
        }
    }

    /// A unit with one Array of Reals as its sole result, stored in slot 0.
    fn one_result(shape: ShapeEntry, capacity: ShapeEntry, stages: Vec<Stage>) -> Unit {
        let mut tables = Tables::default();
        let (kind, layout) = tables.reals();
        let port = tables.port(kind, layout, vec![shape], &[0]);
        Unit {
            outputs: vec![port],
            storage: vec![Storage::Output(need(8, vec![capacity]))],
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stages,
            ..tables.unit()
        }
    }

    #[test]
    fn a_stage_that_writes_its_input_is_refused() {
        let mut tables = Tables::default();
        let (kind, layout) = tables.reals();
        let port = tables.port(kind, layout, vec![cells(4)], &[0]);
        let unit = Unit {
            inputs: vec![port],
            storage: vec![Storage::Input(need(8, vec![cells(4)]))],
            stages: vec![stage(&[0], &[], &[])],
            ..tables.unit()
        };
        let defect = Defect::WritesShared {
            stage: 0,
            slot: Slot(0),
        };
        assert_eq!(unit.check().defect(), Some(defect));
    }

    #[test]
    fn a_stage_consumes_only_what_was_produced_before_it() {
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(0),
        };
        // The domain has no producer.
        let never = one_result(at(0), at(0), vec![stage(&[0], &[0], &[])]);
        assert_eq!(never.check().defect(), Some(late));
        // A stage cannot determine its own writable storage capacity.
        let same = one_result(at(0), at(0), vec![stage(&[0], &[0], &[0])]);
        assert_eq!(same.check().defect(), Some(late));
        // Domain production precedes filling in a later stage.
        let stages = vec![stage(&[], &[], &[0]), stage(&[0], &[0], &[])];
        assert!(one_result(at(0), at(0), stages).check().is_ok());

        // A result-writing stage must consume its domain and cannot also
        // determine it, regardless of the storage provided.
        let own = one_result(at(0), cells(100), vec![stage(&[0], &[0], &[0])]);
        assert_eq!(own.check().defect(), Some(late));
        // The stage must declare its domain dependency.
        let unused = Defect::GoverningShapeUnused {
            stage: 0,
            field: ShapeRef(0),
        };
        let blind = one_result(at(0), cells(100), vec![stage(&[0], &[], &[0])]);
        assert_eq!(blind.check().defect(), Some(unused));
    }

    #[test]
    fn an_input_may_assume_a_shape_that_a_stage_determines() {
        // An input Array brings its own domain, field 0. A measure stage
        // determines field 1, and the result is filled over field 1 reading
        // the input on the assumption that the two are equal.
        let unit = |assumed: Vec<Assumed>, stages: Vec<Stage>| {
            let mut tables = Tables::default();
            let (array, layout) = tables.reals();
            let mut input: InputPort = tables.port(array, layout, vec![at(0)], &[0]);
            input.assumes = assumed;
            let output = tables.port(array, layout, vec![at(1)], &[1]);
            Unit {
                inputs: vec![input],
                outputs: vec![output],
                storage: vec![
                    Storage::Input(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![at(1)])),
                ],
                shape_fields: vec![
                    ShapeField::Domain { rank: 1 },
                    ShapeField::Domain { rank: 1 },
                ],
                stages,
                ..tables.unit()
            }
        };
        let reading = |stage: Stage| Stage {
            reads: vec![Slot(0)],
            ..stage
        };
        let equal = vec![Assumed {
            field: 0,
            equals: ShapeRef(1),
        }];
        let measure = stage(&[], &[], &[1]);
        let fill = reading(stage(&[1], &[1], &[]));
        let checked = unit(equal.clone(), vec![measure.clone(), fill.clone()])
            .check()
            .expect("a well-formed unit");
        assert_eq!(checked.producer(ShapeRef(1)), Some(Producer::Stage(0)));
        assert!(checked.consumers(ShapeRef(1)).contains(&Consumer::Input(0)));

        // A stage that reads the input comes after the shape it assumes.
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(1),
        };
        let early = reading(stage(&[], &[], &[]));
        let stages = vec![early, measure.clone(), fill.clone()];
        assert_eq!(unit(equal, stages).check().defect(), Some(late));

        // What is assumed is one of the port's fields and a determined value.
        let unknown = |equals: u32| {
            Some(Defect::AssumedShapeUnknown {
                input: 0,
                equals: ShapeRef(equals),
            })
        };
        let own = vec![Assumed {
            field: 0,
            equals: ShapeRef(0),
        }];
        let stages = vec![measure.clone(), fill.clone()];
        assert_eq!(unit(own, stages.clone()).check().defect(), unknown(0));
        let beyond = vec![Assumed {
            field: 3,
            equals: ShapeRef(1),
        }];
        assert_eq!(unit(beyond, stages).check().defect(), unknown(1));
    }

    #[test]
    fn an_alias_read_requires_the_inputs_assumed_shape() {
        let mut tables = Tables::default();
        let (array, layout) = tables.reals();
        let mut input: InputPort = tables.port(array, layout, vec![at(0)], &[0]);
        input.assumes.push(Assumed {
            field: 0,
            equals: ShapeRef(1),
        });
        let output = tables.port(array, layout, vec![at(0)], &[1]);
        let read = Stage {
            reads: vec![Slot(1)],
            ..stage(&[], &[], &[])
        };
        let mut unit = Unit {
            inputs: vec![input],
            outputs: vec![output],
            storage: vec![
                Storage::Input(need(8, vec![at(0)])),
                Storage::Alias(Slot(0)),
            ],
            shape_fields: vec![ShapeField::Domain { rank: 1 }; 2],
            stages: vec![stage(&[], &[], &[1]), read],
            ..tables.unit()
        };
        unit.clone().check().expect("producer before alias read");
        unit.stages.swap(0, 1);
        assert_eq!(
            unit.check().expect_err("alias read before producer"),
            Refusal::Defect(Defect::ShapeNotYetKnown {
                stage: 0,
                field: ShapeRef(1),
            })
        );
    }

    #[test]
    fn a_stage_is_launched_over_a_domain_the_runtime_already_holds() {
        let over = |stage: Stage, extent: ShapeEntry| Stage {
            extent: Some(extent),
            ..stage
        };
        // A stage determines the domain; a later stage is launched over it.
        let measure = stage(&[], &[], &[0]);
        let fill = over(stage(&[0], &[0], &[]), at(0));
        // The stage's code finds its extent in the frame only if it uses it.
        let blind = over(stage(&[], &[], &[]), at(0));
        let unit = one_result(at(0), at(0), vec![stage(&[], &[], &[0]), blind]);
        assert_eq!(unit.check().defect(), Some(Defect::ExtentUnused(1)));
        let checked = one_result(at(0), at(0), vec![measure.clone(), fill.clone()])
            .check()
            .expect("a well-formed unit");
        assert!(checked
            .consumers(ShapeRef(0))
            .contains(&Consumer::Extent(1)));
        // A stage cannot be launched over a domain it determines itself.
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(0),
        };
        let own = over(stage(&[], &[], &[0]), at(0));
        let unit = one_result(at(0), at(0), vec![own, stage(&[0], &[0], &[])]);
        assert_eq!(unit.check().defect(), Some(late));
        // Sites are independent: a stage launched over an extent reads no
        // slot it writes.
        let own = Stage {
            reads: vec![Slot(0)],
            ..fill.clone()
        };
        let unit = one_result(at(0), at(0), vec![measure.clone(), own]);
        let both = Defect::ReadsWhatItWrites {
            stage: 1,
            slot: Slot(0),
        };
        assert_eq!(unit.check().defect(), Some(both));
        // A fixed extent needs no producer, and a presence is not an extent.
        let fixed = over(stage(&[0], &[0], &[]), cells(4));
        let unit = one_result(at(0), at(0), vec![measure.clone(), fixed]);
        assert!(unit.check().is_ok());
        let absent = ShapeEntry::Fixed(ShapeValue::Presence(true));
        let wrong = over(stage(&[0], &[0], &[]), absent);
        let unit = one_result(at(0), at(0), vec![measure, wrong]);
        assert_eq!(unit.check().defect(), Some(Defect::ExtentNotACount(1)));
    }

    #[test]
    fn several_ports_may_share_a_shape_value_but_it_has_one_producer() {
        // An input Array and two result Arrays share shape field 0. The input
        // is the domain's sole producer.
        let shared = |stages: Vec<Stage>| {
            let mut tables = Tables::default();
            let (array, array_layout) = tables.reals();
            let members = vec![("left".to_string(), array), ("right".to_string(), array)];
            let pair = tables.kinds.define(Kind::Struct(members));
            let parts = vec![part(array_layout, 0, 0), part(array_layout, 1, 0)];
            let pair_layout = tables.layouts.define(Layout::Group(parts));
            let input = tables.port(array, array_layout, vec![at(0)], &[0]);
            let output = tables.port(pair, pair_layout, vec![at(0), at(0)], &[1, 2]);
            Unit {
                inputs: vec![input],
                outputs: vec![output],
                storage: vec![
                    Storage::Input(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![at(0)])),
                ],
                shape_fields: vec![ShapeField::Domain { rank: 1 }; 2],
                stages,
                ..tables.unit()
            }
        };
        assert!(shared(vec![stage(&[1, 2], &[0], &[])]).check().is_ok());

        // A stage cannot redefine an input's shape value.
        let twice = Some(Defect::ShapeProducedTwice(ShapeRef(0)));
        let again = vec![stage(&[], &[], &[0]), stage(&[1, 2], &[0], &[])];
        assert_eq!(shared(again).check().defect(), twice);
        // Two stages cannot produce the same shape value.
        let twice = Some(Defect::ShapeProducedTwice(ShapeRef(1)));
        let both = vec![stage(&[], &[], &[1]), stage(&[], &[], &[1])];
        assert_eq!(shared(both).check().defect(), twice);
    }

    /// A unit returning an Array of Real–Int Products with the specified
    /// layout parts and storage.
    fn particles(parts: Vec<(Scalar, u32, u32)>, storage: Vec<Storage>) -> Unit {
        let mut tables = Tables::default();
        let real = tables.kinds.fiber(Fiber::Real);
        let int = tables.kinds.fiber(Fiber::Int);
        let members = vec![("mass".to_string(), real), ("id".to_string(), int)];
        let particle = tables.kinds.fiber(Fiber::Product(members));
        let kind = tables.kinds.define(Kind::Array {
            element: particle,
            axes: vec![AxisKind::Closed],
        });
        let parts = parts
            .into_iter()
            .map(|(scalar, plane, offset)| {
                part(tables.layouts.define(Layout::Scalar(scalar)), plane, offset)
            })
            .collect();
        let group = tables.layouts.define(Layout::Group(parts));
        let layout = tables.layouts.define(Layout::Array(group));
        let planes: Vec<u32> = (0..storage.len() as u32).collect();
        let port = tables.port(kind, layout, vec![cells(4)], &planes);
        Unit {
            outputs: vec![port],
            stages: vec![stage(&planes, &[], &[])],
            storage,
            ..tables.unit()
        }
    }

    #[test]
    fn a_fiber_array_may_be_one_plane_of_whole_fibers_or_one_plane_per_component() {
        // Both scalars in one 16-byte element.
        let together = vec![(Scalar::F64, 0, 0), (Scalar::I32, 0, 8)];
        assert!(particles(together.clone(), vec![out(16)]).check().is_ok());
        // One plane per component.
        let apart = vec![(Scalar::F64, 0, 0), (Scalar::I32, 1, 0)];
        assert!(particles(apart.clone(), vec![out(8), out(4)])
            .check()
            .is_ok());

        // The Int overlaps the Real.
        let clash = vec![(Scalar::F64, 0, 0), (Scalar::I32, 0, 4)];
        assert!(matches!(
            particles(clash, vec![out(16)]).check().defect(),
            Some(Defect::Layout(LayoutDefect::PartsOverlap { .. }))
        ));
        // Twelve bytes of fiber in an eight-byte element.
        let outside = Defect::OutsideElement {
            port: RESULT,
            plane: Plane(0),
        };
        assert_eq!(
            particles(together, vec![out(8)]).check().defect(),
            Some(outside)
        );
        // Invalid integer representation of a Real.
        let mismatch = Some(Defect::KindMismatch(RESULT));
        let wrong = vec![(Scalar::I64, 0, 0), (Scalar::I32, 0, 8)];
        assert_eq!(particles(wrong, vec![out(16)]).check().defect(), mismatch);
        // Two layout planes have only one storage slot.
        let mut short = particles(apart, vec![out(8), out(4)]);
        short.outputs[0].planes.pop();
        assert_eq!(short.check().defect(), mismatch);
    }

    #[test]
    fn two_planes_of_one_value_cannot_share_storage() {
        let apart = vec![(Scalar::F64, 0, 0), (Scalar::I32, 1, 0)];
        let mut unit = particles(apart, vec![out(8), out(8)]);
        unit.outputs[0].planes = vec![Slot(0), Slot(0)];
        let repeated = Defect::PlaneRepeated {
            port: RESULT,
            plane: Plane(1),
        };
        assert_eq!(unit.check().defect(), Some(repeated));
    }

    #[test]
    fn a_bool_is_stored_as_a_32_bit_integer() {
        let stored = |scalar| {
            let mut tables = Tables::default();
            let (kind, layout) = tables.array(Fiber::Bool, scalar);
            let port = tables.port(kind, layout, vec![cells(4)], &[0]);
            Unit {
                outputs: vec![port],
                storage: vec![out(8)],
                stages: vec![stage(&[0], &[], &[])],
                ..tables.unit()
            }
        };
        assert!(stored(Scalar::I32).check().is_ok());
        let mismatch = Some(Defect::KindMismatch(RESULT));
        assert_eq!(stored(Scalar::I64).check().defect(), mismatch);
        assert_eq!(stored(Scalar::F32).check().defect(), mismatch);
    }

    #[test]
    fn a_kind_is_written_as_a_document_writes_it() {
        let mut kinds = Kinds::default();
        let real = kinds.fiber(Fiber::Real);
        let members = vec![("rho".to_string(), real), ("mom".to_string(), real)];
        let element = kinds.fiber(Fiber::Product(members));
        let array = kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Closed, AxisKind::Closed],
        });
        let optional = kinds.define(Kind::Optional(array));
        let written = "Array<(rho: Real, mom: Real), 2>|None";
        assert_eq!(kinds.notation(optional), written);
        let int = kinds.fiber(Fiber::Int);
        let int = kinds.define(Kind::Fiber(int));
        let tuple = kinds.define(Kind::Tuple(vec![int, optional]));
        let nested = kinds.define(Kind::Tuple(vec![tuple, int]));
        assert_eq!(
            kinds.notation(nested),
            "[[Int, Array<(rho: Real, mom: Real), 2>|None], Int]"
        );
    }

    #[test]
    fn a_table_may_hold_layouts_the_unit_does_not_use() {
        // One slot, and a table that also holds a three-plane layout for
        // some other unit of the same program.
        let mut unit = one_result(cells(4), cells(4), vec![stage(&[0], &[], &[])]);
        let real = unit.layouts.define(Layout::Scalar(Scalar::F64));
        let parts = (0..3).map(|plane| part(real, plane, 0)).collect();
        let wide = unit.layouts.define(Layout::Group(parts));
        unit.layouts.define(Layout::Array(wide));
        assert!(unit.check().is_ok());
    }

    #[test]
    fn layouts_are_compared_across_tables_by_structure() {
        let table = |filler: bool, offset: u32| {
            let mut layouts = Layouts::default();
            if filler {
                layouts.define(Layout::Scalar(Scalar::I32));
            }
            let real = layouts.define(Layout::Scalar(Scalar::F32));
            let parts = vec![part(real, 0, 0), part(real, 0, offset)];
            let group = layouts.define(Layout::Group(parts));
            let array = layouts.define(Layout::Array(group));
            (layouts, array)
        };
        let (mine, a) = table(false, 4);
        let (theirs, b) = table(true, 4);
        let (packed, c) = table(false, 8);
        assert_ne!(a, b);
        assert!(mine.same(a, &theirs, b));
        assert!(!mine.same(a, &packed, c));
    }

    /// A unit whose only result is an Optional Array of Reals: presence in
    /// shape field 0 and the domain in field 1, storage in slot 0.
    fn optional(
        nest: bool,
        shape: Vec<ShapeEntry>,
        capacity: ShapeEntry,
        stages: Vec<Stage>,
    ) -> Unit {
        let mut tables = Tables::default();
        let (array, array_layout) = tables.reals();
        let mut kind = tables.kinds.define(Kind::Optional(array));
        if nest {
            kind = tables.kinds.define(Kind::Optional(kind));
        }
        let layout = tables.layouts.define(Layout::Optional(array_layout));
        let port = tables.port(kind, layout, shape, &[0]);
        Unit {
            outputs: vec![port],
            storage: vec![Storage::Output(need(8, vec![capacity]))],
            shape_fields: vec![ShapeField::Presence, ShapeField::Domain { rank: 1 }],
            stages,
            ..tables.unit()
        }
    }

    #[test]
    fn an_optional_result_states_presence_apart_from_its_storage() {
        let measure_then_fill = || vec![stage(&[], &[], &[0, 1]), stage(&[0], &[0, 1], &[])];
        let unit = optional(false, vec![at(0), at(1)], at(1), measure_then_fill());
        assert!(unit.check().is_ok());

        // Presence is not an element count and cannot determine capacity.
        let presence = ShapeEntry::Fixed(ShapeValue::Presence(true));
        let unit = optional(false, vec![at(0), at(1)], presence, measure_then_fill());
        assert_eq!(
            unit.check().defect(),
            Some(Defect::CapacityNotACount(Slot(0)))
        );

        // An Optional never directly holds an Optional.
        let unit = optional(true, vec![at(0), at(1)], cells(100), measure_then_fill());
        let defect = KindDefect::NestedOptional { at: KindRef(2) };
        assert_eq!(unit.check().defect(), Some(Defect::Kind(defect)));
    }

    #[test]
    fn a_result_fixed_as_absent_owes_no_shape() {
        // The absent result needs neither a domain producer nor a storage
        // write.
        let absent = ShapeEntry::Fixed(ShapeValue::Presence(false));
        let unit = optional(false, vec![absent, at(1)], cells(0), Vec::new());
        assert!(unit.check().is_ok());

        // A potentially present result requires a domain producer.
        let unit = optional(
            false,
            vec![at(0), at(1)],
            cells(0),
            vec![stage(&[], &[], &[0])],
        );
        assert_eq!(
            unit.check().defect(),
            Some(Defect::ResultShapeUnknown(ShapeRef(1)))
        );
    }

    /// A unit returning a Struct of two Real Arrays. The first has a fixed
    /// domain in plane 0. The second uses shape field 0 and the plane and
    /// offset specified by `second`.
    fn pair(stages: Vec<Stage>, second: (u32, u32)) -> Unit {
        let mut tables = Tables::default();
        let (array, array_layout) = tables.reals();
        let members = vec![("first".to_string(), array), ("second".to_string(), array)];
        let kind = tables.kinds.define(Kind::Struct(members));
        let parts = vec![
            part(array_layout, 0, 0),
            part(array_layout, second.0, second.1),
        ];
        let layout = tables.layouts.define(Layout::Group(parts));
        let count = second.0 as usize + 1;
        let port = OutputPort {
            planes: slots(count),
            ..tables.port(kind, layout, vec![cells(4), at(0)], &[])
        };
        Unit {
            outputs: vec![port],
            storage: vec![out(16), Storage::Output(need(8, vec![at(0)]))][..count].to_vec(),
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stages,
            ..tables.unit()
        }
    }

    #[test]
    fn a_struct_may_fill_one_array_then_shape_and_fill_the_other() {
        // Fill the first Array, derive the second's domain, then fill the
        // second.
        let staged = vec![
            stage(&[0], &[], &[]),
            stage(&[], &[], &[0]),
            stage(&[1], &[0], &[]),
        ];
        let staged = pair(staged, (1, 0)).check().unwrap();
        // The second Array's domain governs its plane. The first is fixed.
        assert_eq!(staged.governing(Slot(1)), [ShapeRef(0)]);
        assert_eq!(staged.governing(Slot(0)), []);

        // Filling the second before its domain is produced is refused.
        let early = vec![stage(&[0, 1], &[0], &[]), stage(&[], &[], &[0])];
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(0),
        };
        assert_eq!(pair(early, (1, 0)).check().defect(), Some(late));

        // Arrays with different domains cannot share elements of one plane.
        let shared = Defect::PlaneSharedAcrossParts {
            port: RESULT,
            plane: Plane(0),
        };
        assert_eq!(pair(Vec::new(), (0, 8)).check().defect(), Some(shared));
    }

    #[test]
    fn every_result_sharing_storage_has_its_shape_before_it_is_written() {
        // Two results share a slot. One has a fixed domain; the other's
        // domain is determined by the stage writing that slot.
        let mut tables = Tables::default();
        let (kind, layout) = tables.reals();
        let fixed = tables.port(kind, layout, vec![cells(4)], &[0]);
        let late = tables.port(kind, layout, vec![at(0)], &[0]);
        let unit = Unit {
            outputs: vec![fixed, late],
            storage: vec![out(8)],
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stages: vec![stage(&[0], &[0], &[0])],
            ..tables.unit()
        };
        let defect = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(0),
        };
        assert_eq!(unit.check().defect(), Some(defect));
    }

    #[test]
    fn a_fiber_whose_storage_is_not_described_is_refused_as_unsupported() {
        let mut tables = Tables::default();
        let matrix = Fiber::Mat {
            rows: 3,
            columns: 3,
        };
        let (kind, layout) = tables.array(matrix, Scalar::F64);
        let port = tables.port(kind, layout, vec![cells(4)], &[0]);
        let unit = Unit {
            outputs: vec![port],
            storage: vec![out(72)],
            stages: vec![stage(&[0], &[], &[])],
            ..tables.unit()
        };
        let unsupported = Refusal::Unsupported(Unsupported { port: RESULT });
        assert_eq!(unit.check().err(), Some(unsupported));
    }

    #[test]
    fn a_deeply_shared_kind_is_checked_without_walking_every_scalar() {
        let mut tables = Tables::default();
        let real = tables.kinds.fiber(Fiber::Real);
        let mut kind = tables.kinds.define(Kind::Fiber(real));
        for _ in 0..40 {
            kind = tables.kinds.define(Kind::Tuple(vec![kind, kind]));
        }
        let layout = tables.layouts.define(Layout::Scalar(Scalar::F64));
        let port = tables.port(kind, layout, Vec::new(), &[0]);
        let unit = Unit {
            outputs: vec![port],
            storage: vec![out(8)],
            ..tables.unit()
        };
        // Reject 2^40 scalars against a one-scalar layout without expansion.
        assert_eq!(unit.check().defect(), Some(Defect::KindMismatch(RESULT)));
    }

    #[test]
    fn an_empty_domain_counts_zero_whatever_the_axis_order() {
        let domain = |extents: &[u64]| {
            let axis = |extent: &u64| Axis {
                origin: 0,
                extent: *extent,
            };
            ShapeValue::Domain(extents.iter().map(axis).collect())
        };
        assert_eq!(domain(&[0, u64::MAX, 2]).count(), Some(0));
        assert_eq!(domain(&[u64::MAX, 2, 0]).count(), Some(0));

        // Emptiness and absence are distinct.
        let (empty, absent) = (domain(&[4, 0]), ShapeValue::Presence(false));
        assert!(empty.is_empty() && !empty.is_absent());
        assert!(absent.is_absent() && !absent.is_empty());
    }

    /// A selection-only unit for `current = state ?? initial`. State is an
    /// Optional Array; the fallback is an Array with the specified scalar
    /// representation.
    fn current(initial: Scalar, selection: impl Fn(KindRef, KindRef) -> Selection) -> Unit {
        let mut tables = Tables::default();
        let (array, array_layout) = tables.reals();
        let optional = tables.kinds.define(Kind::Optional(array));
        let optional_layout = tables.layouts.define(Layout::Optional(array_layout));
        let (_, initial_layout) = tables.array(Fiber::Real, initial);
        let present = ShapeEntry::Runtime(ShapeRef(0));
        let state = tables.port(optional, optional_layout, vec![present, at(1)], &[0]);
        let fallback = tables.port(array, initial_layout, vec![at(2)], &[1]);
        Unit {
            inputs: vec![state, fallback],
            selected: vec![selection(array, optional)],
            storage: vec![
                Storage::Input(need(8, vec![at(1)])),
                Storage::Input(need(8, vec![at(2)])),
            ],
            shape_fields: vec![
                ShapeField::Presence,
                ShapeField::Domain { rank: 1 },
                ShapeField::Domain { rank: 1 },
            ],
            ..tables.unit()
        }
    }

    #[test]
    fn a_result_may_be_an_optional_input_or_a_fallback_without_a_copy() {
        let choose = |kind, first, otherwise| Selection {
            condition: None,
            demand: STATE,
            kind,
            first,
            otherwise,
        };
        let selected = PortRef::Selected(0);
        let mismatch = Some(Defect::KindMismatch(selected));

        // Select the present State or its fallback without stages or
        // additional storage.
        let unit = current(Scalar::F64, |array, _| choose(array, 0, Some(1)));
        assert!(unit.check().is_ok());

        // Return the current State, including possible absence.
        let unit = current(Scalar::F64, |_, optional| choose(optional, 0, None));
        assert!(unit.check().is_ok());

        // Both alternatives must share the result layout.
        let unit = current(Scalar::F32, |array, _| choose(array, 0, Some(1)));
        assert_eq!(unit.check().defect(), mismatch);

        // The first alternative must be Optional; this fallback is not.
        let unit = current(Scalar::F64, |array, _| choose(array, 1, Some(0)));
        assert_eq!(unit.check().defect(), mismatch);

        // The result has the fallback's kind rather than the first input's
        // Optional kind.
        let unit = current(Scalar::F64, |_, optional| choose(optional, 0, Some(1)));
        assert_eq!(unit.check().defect(), mismatch);

        // Selections must reference existing inputs.
        let unit = current(Scalar::F64, |array, _| choose(array, 0, Some(7)));
        assert_eq!(unit.check().defect(), Some(Defect::UnknownInput(selected)));
    }

    #[test]
    fn a_scalar_bool_routes_one_of_two_compatible_inputs() {
        let mut tables = Tables::default();
        let flag = tables.kinds.fiber(Fiber::Bool);
        let flag = tables.kinds.define(Kind::Fiber(flag));
        let int = tables.kinds.fiber(Fiber::Int);
        let int = tables.kinds.define(Kind::Fiber(int));
        let i32 = tables.layouts.define(Layout::Scalar(Scalar::I32));
        let unit = Unit {
            inputs: vec![
                tables.port(flag, i32, vec![], &[0]),
                tables.port(int, i32, vec![], &[1]),
                tables.port(int, i32, vec![], &[2]),
            ],
            storage: vec![Storage::Input(need(4, vec![])); 3],
            selected: vec![Selection {
                demand: STATE,
                kind: int,
                condition: Some(0),
                first: 1,
                otherwise: Some(2),
            }],
            ..tables.unit()
        };
        assert!(unit.clone().check().is_ok());
        let mismatch = Some(Defect::KindMismatch(PortRef::Selected(0)));
        let mut non_bool = unit.clone();
        non_bool.inputs[0].kind = int;
        assert_eq!(non_bool.check().defect(), mismatch);
        let mut missing_else = unit.clone();
        missing_else.selected[0].otherwise = None;
        assert_eq!(missing_else.check().defect(), mismatch);
        let mut mismatched_arms = unit;
        mismatched_arms.inputs[2].kind = flag;
        assert_eq!(mismatched_arms.check().defect(), mismatch);
    }

    #[test]
    fn capacity_may_be_the_shape_determined_or_a_bound() {
        // Read an Array from slot 0 with domain field 0. One stage determines
        // result domain field 1; another fills slot 1 using that domain. This
        // models a filter whose result is no larger than its input.
        let filter = |capacity: ShapeEntry| {
            let mut tables = Tables::default();
            let (kind, layout) = tables.reals();
            let input = tables.port(kind, layout, vec![at(0)], &[0]);
            let output = tables.port(kind, layout, vec![at(1)], &[1]);
            let reading = |stage: Stage| Stage {
                reads: vec![Slot(0)],
                ..stage
            };
            let count = reading(stage(&[], &[0], &[1]));
            let fill = reading(stage(&[1], &[0, 1], &[]));
            Unit {
                inputs: vec![input],
                outputs: vec![output],
                storage: vec![
                    Storage::Input(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![capacity])),
                ],
                shape_fields: vec![ShapeField::Domain { rank: 1 }; 2],
                stages: vec![count, fill],
                ..tables.unit()
            }
        };
        // Exact-capacity allocation consumes the computed count.
        let (input, count) = (ShapeRef(0), ShapeRef(1));
        let exact = filter(at(1)).check().unwrap();
        assert_eq!(exact.producer(input), Some(Producer::Input(0)));
        assert_eq!(exact.producer(count), Some(Producer::Stage(0)));
        let stored = Consumer::Capacity(Slot(1));
        let consumers = [Consumer::Stage(1), stored, Consumer::Result(0)];
        assert_eq!(exact.consumers(count), consumers);

        // Input-sized allocation requires no computed shape value. The code
        // must ensure the result fits; validation cannot prove this.
        let bounded = filter(at(0)).check().unwrap();
        assert_eq!(
            bounded.consumers(count),
            [Consumer::Stage(1), Consumer::Result(0)]
        );
    }

    #[test]
    fn a_fast_entry_holds_where_its_frame_passes_every_test() {
        let word = FrameValue::Word;
        let fast = FastEntry {
            entry: "fill_fast".into(),
            tests: vec![
                FrameTest::Equal(word(0), word(2)),
                FrameTest::IntSpan {
                    origin: word(0),
                    extent: word(1),
                    least: -1,
                    greatest: 1,
                },
                FrameTest::Product {
                    extents: vec![word(1), word(3)],
                    most: 1 << 31,
                },
            ],
        };
        let at = |origin: i64, extent: u64| [origin as u64, extent, origin as u64, 7];
        let (least, greatest) = (i64::from(i32::MIN), i64::from(i32::MAX));
        assert!(fast.holds(&at(-3, 5)));
        assert!(!fast.holds(&[(-3i64) as u64, 5, (-2i64) as u64, 7]));
        // The neighbours of the first and last sites must be Ints too.
        assert!(!fast.holds(&at(greatest - 4, 5)));
        assert!(fast.holds(&at(greatest - 5, 5)));
        assert!(!fast.holds(&at(least, 5)));
        assert!(fast.holds(&at(least + 1, 5)));
        // An empty axis has no coordinates to move.
        assert!(fast.holds(&at(least, 0)));
        // Too many sites, and a frame without a tested word.
        assert!(!fast.holds(&[0, 1 << 16, 0, 1 << 16]));
        assert!(!fast.holds(&[0, 5, 0]));
        assert_eq!(fast.words().collect::<Vec<_>>(), [0, 2, 0, 1, 1, 3]);
    }

    #[test]
    fn cuda_arena_parameters_preserve_local_writes_and_read_only_peers() {
        let slot = |memory| Need {
            memory,
            ..need(8, vec![])
        };
        let checked = |storage| {
            Unit {
                storage,
                ..Unit::default()
            }
            .check()
            .unwrap()
        };
        assert_eq!(checked(vec![]).cuda_memories(), Ok(1));
        let peer = slot(Memory::Device(2));
        let local = slot(Memory::Device(0));
        assert_eq!(
            checked(vec![
                Storage::Input(peer.clone()),
                Storage::Alias(Slot(0)),
                Storage::Scratch(local),
            ])
            .cuda_memories(),
            Ok(3)
        );
        for storage in [Storage::Output(peer.clone()), Storage::Scratch(peer)] {
            assert_eq!(
                checked(vec![storage]).cuda_memories(),
                Err(backend::CodeRefusal::Memory {
                    memory: Memory::Device(2)
                })
            );
        }
        for memory in [Memory::Host, Memory::Linear] {
            assert_eq!(
                checked(vec![Storage::Input(slot(memory))]).cuda_memories(),
                Err(backend::CodeRefusal::Memory { memory })
            );
        }
    }

    #[test]
    fn cuda_kernels_take_frames_by_value_where_their_stage_cannot_write_them() {
        let frame = |words| Frame {
            slots: Vec::new(),
            shapes: Vec::new(),
            words,
        };
        let launched = Stage {
            extent: Some(cells(4)),
            ..Stage::default()
        };
        assert!(launched.cuda_frame_by_value(&frame(0)));
        assert!(launched.cuda_frame_by_value(&frame(CUDA_VALUE_FRAME_WORDS)));
        assert!(!launched.cuda_frame_by_value(&frame(CUDA_VALUE_FRAME_WORDS + 1)));
        // A stage without an extent may write the shape words it determines.
        assert!(!Stage::default().cuda_frame_by_value(&frame(2)));
    }

    #[test]
    fn a_product_test_is_exact_past_every_integer_width() {
        let product = |extents: &[FrameValue], most| FrameTest::Product {
            extents: extents.to_vec(),
            most,
        };
        let (word, constant) = (FrameValue::Word, FrameValue::Constant);
        let wide = constant(1 << 32);
        // 2^128 wraps 128-bit arithmetic to zero; it is past every bound.
        assert!(!product(&[wide; 4], u64::MAX).holds(&[]));
        assert!(!product(&[word(0); 4], u64::MAX).holds(&[1 << 32]));
        assert!(!product(&[wide, wide], u64::MAX).holds(&[]));
        // A zero factor before or after factors whose product overflows.
        for at in [0, 4] {
            let mut extents = vec![wide; 4];
            extents.insert(at, constant(0));
            assert!(product(&extents, 0).holds(&[]), "zero at {at}");
        }
        // A missing word fails, even after a zero.
        assert!(!product(&[constant(0), word(1)], 0).holds(&[0]));
        // The bound itself, as a planner and a runtime both decide it.
        let most = i32::MAX as u64 - 1;
        assert!(product(&[constant(46_341), constant(46_340)], most).holds(&[]));
        assert!(!product(&[constant(46_341), constant(46_341)], most).holds(&[]));
        assert!(product(&[word(0), word(1)], most).holds(&[46_341, 46_340]));
    }

    #[test]
    fn a_fast_entry_is_named_apart_and_tests_only_its_frame() {
        let unit = |entry: &str, word| Unit {
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stages: vec![Stage {
                entry: "fill".into(),
                fast: Some(FastEntry {
                    entry: entry.into(),
                    tests: vec![FrameTest::Equal(
                        FrameValue::Word(word),
                        FrameValue::Constant(0),
                    )],
                }),
                ..stage(&[], &[], &[0])
            }],
            ..Unit::default()
        };
        // The frame is the two words of the rank-one domain.
        unit("fill_fast", 1)
            .check()
            .expect("a test inside the frame");
        for (entry, word) in [("fill_fast", 2), ("", 0), ("fill", 0)] {
            assert_eq!(
                unit(entry, word).check().defect(),
                Some(Defect::FastEntry(0)),
                "{entry} {word}"
            );
        }
        // A second stage: another stage's entry is not a fast entry's name,
        // and one fast entry serves only stages that share their entry.
        let second = |entry: &str, fast: &str| {
            let mut unit = unit("fill_fast", 1);
            let first = unit.stages[0].clone();
            unit.stages.push(Stage {
                entry: entry.into(),
                fast: Some(FastEntry {
                    entry: fast.into(),
                    ..first.fast.clone().unwrap()
                }),
                // It uses the shape the first stage determines.
                ..stage(&[], &[0], &[])
            });
            unit
        };
        second("fill", "fill_fast")
            .check()
            .expect("two stages of one entry share its fast entry");
        second("other", "other_fast")
            .check()
            .expect("each entry with its own fast entry");
        for (entry, fast, defect) in [
            ("other", "fill_fast", 1),
            ("other", "fill", 1),
            ("fill_fast", "x", 0),
        ] {
            assert_eq!(
                second(entry, fast).check().defect(),
                Some(Defect::FastEntry(defect)),
                "{entry} {fast}"
            );
        }
    }

    #[test]
    fn unrepresentable_shape_words_are_refused() {
        let size = |rank| Unit {
            shape_fields: vec![ShapeField::Domain { rank }],
            stages: vec![stage(&[], &[], &[0])],
            ..Unit::default()
        };
        assert_eq!(
            size(usize::MAX).check().defect(),
            Some(Defect::FrameTooLarge(0))
        );
        let mut unit = size((u32::MAX / 2) as usize);
        unit.stages.push(Stage {
            extent: Some(cells(1)),
            ..stage(&[], &[0], &[])
        });
        unit.check().expect("a frame below the word limit fits");
    }

    #[test]
    fn a_frame_lists_regions_then_the_shape_values_used_and_determined() {
        // The stage reads slot 3, writes slot 1, consumes presence and a
        // rank-2 domain, and produces a length.
        let fields = [
            ShapeField::Presence,
            ShapeField::Domain { rank: 2 },
            ShapeField::Length,
        ];
        let stage = Stage {
            reads: vec![Slot(3)],
            ..stage(&[1], &[0, 1], &[2])
        };
        let frame = stage.frame(&fields);
        assert_eq!(frame.slots, [Slot(3), Slot(1)]);
        // Two region words, one for presence, four for the domain, one for
        // the length.
        let shapes = [(ShapeRef(0), 2), (ShapeRef(1), 3), (ShapeRef(2), 7)];
        assert_eq!(frame.shapes, shapes);
        assert_eq!(frame.words, 8);
    }

    /// A unit whose sole result is a braced Sum of an Array of Reals or a
    /// unit variant: the tag in slot 0, the Array in slot 1 with domain
    /// `shape`, and the given stages.
    fn outcome(shape: ShapeEntry, stages: Vec<Stage>) -> Unit {
        let mut tables = Tables::default();
        let (cells, cells_layout) = tables.reals();
        let kind = tables.kinds.define(Kind::Sum(vec![
            ("success".to_string(), Some(cells)),
            ("retry".to_string(), None),
        ]));
        let tag = tables.layouts.define(Layout::Scalar(Scalar::I32));
        let parts = vec![part(tag, 0, 0), part(cells_layout, 1, 0)];
        let layout = tables.layouts.define(Layout::Group(parts));
        let capacity = match &shape {
            ShapeEntry::Runtime(_) => at(0),
            fixed => fixed.clone(),
        };
        let port = tables.port(kind, layout, vec![shape], &[0, 1]);
        Unit {
            outputs: vec![port],
            storage: vec![
                Storage::Output(need(4, vec![])),
                Storage::Output(need(8, vec![capacity])),
            ],
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stages,
            ..tables.unit()
        }
    }

    #[test]
    fn a_braced_sum_result_shapes_its_payload_with_its_tag() {
        // One stage writes the tag and determines the payload's domain, which
        // is empty when the payload is not active; another fills the Array.
        let staged = vec![stage(&[0], &[], &[0]), stage(&[1], &[0], &[])];
        let checked = outcome(at(0), staged).check().unwrap();
        assert_eq!(checked.governing(Slot(1)), [ShapeRef(0)]);
        assert_eq!(checked.governing(Slot(0)), []);

        // Filling the payload before its domain is produced is refused.
        let early = vec![stage(&[1], &[0], &[]), stage(&[0], &[], &[0])];
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(0),
        };
        assert_eq!(outcome(at(0), early).check().defect(), Some(late));

        // A payload that can only be inactive states its empty value, which
        // owns no storage and needs no producer.
        let empty = outcome(cells(0), vec![stage(&[0], &[], &[])]);
        assert!(empty.check().is_ok());
    }

    /// Site descriptions checked against the units they restate.
    mod sites {
        use super::*;

        fn read(field: u32, leaf: u32, offset: &[i64], miss: Option<u64>) -> Operand {
            Operand::Read {
                field,
                leaf: Leaf(leaf),
                offset: offset.to_vec(),
                miss,
            }
        }

        fn yields(field: u32, leaves: std::ops::Range<u32>) -> Vec<SiteResult> {
            let result = |leaf| SiteResult {
                field,
                leaf: Leaf(leaf),
            };
            leaves.map(result).collect()
        }

        fn map(
            entry: &str,
            over: u32,
            operands: Vec<Operand>,
            results: Vec<SiteResult>,
        ) -> SiteMap {
            SiteMap {
                entry: entry.into(),
                over,
                operands,
                results,
            }
        }

        fn sites(fields: Vec<SiteField>, maps: Vec<SiteMap>) -> Sites {
            Sites {
                fields,
                maps,
                uses: Vec::new(),
                tests: Vec::new(),
            }
        }

        fn emitted(unit: Unit, code: Code) -> Emitted {
            let unit = unit.check().expect("a well-formed unit");
            Emitted { unit, code }
        }

        fn check(unit: Unit, sites: Sites) -> Result<(), SiteDefect> {
            let emitted = emitted(unit, Code::Wasm(Vec::new()));
            EmittedSites::new(emitted, sites, SiteCode::Wasm(Vec::new())).map(|_| ())
        }

        /// A stage named `step` that reads the slots given and writes the
        /// others, over `extent`.
        fn step(reads: &[u32], writes: &[u32], extent: ShapeEntry) -> Stage {
            Stage {
                entry: "step".into(),
                reads: reads.iter().map(|slot| Slot(*slot)).collect(),
                extent: Some(extent),
                ..stage(writes, &[0], &[])
            }
        }

        /// One Array of Reals computed from another on a two-dimensional
        /// periodic domain that the input supplies, as shape value 0. The
        /// output has the domain given.
        fn stencil(domain: ShapeEntry) -> Unit {
            let mut tables = Tables::default();
            let real = tables.kinds.fiber(Fiber::Real);
            let field = tables.kinds.define(Kind::Array {
                element: real,
                axes: vec![AxisKind::Periodic; 2],
            });
            let scalar = tables.layouts.define(Layout::Scalar(Scalar::F64));
            let layout = tables.layouts.define(Layout::Array(scalar));
            let input = tables.port(field, layout, vec![at(0)], &[0]);
            let output = tables.port(field, layout, vec![domain.clone()], &[1]);
            Unit {
                inputs: vec![input],
                outputs: vec![output],
                storage: vec![
                    Storage::Input(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![domain.clone()])),
                ],
                shape_fields: vec![ShapeField::Domain { rank: 2 }],
                stages: vec![step(&[0], &[1], domain)],
                ..tables.unit()
            }
        }

        /// The stencil's five-point Laplacian: one map reading the input at
        /// the site and its four neighbours, assuming its site count fits a
        /// signed 32-bit integer.
        fn laplacian() -> Sites {
            let neighbours: [&[i64]; 5] = [&[0, 0], &[1, 0], &[-1, 0], &[0, 1], &[0, -1]];
            let operands = neighbours.map(|offset| read(0, 0, offset, None));
            let fields = vec![SiteField::Input(0), SiteField::Output(0)];
            let maps = vec![map("laplacian", 1, operands.to_vec(), yields(1, 0..1))];
            Sites {
                uses: vec![at(0)],
                tests: vec![FrameTest::Product {
                    extents: vec![FrameValue::Word(1), FrameValue::Word(3)],
                    most: i32::MAX as u64,
                }],
                ..sites(fields, maps)
            }
        }

        /// One Array of a Product of five Reals computed from another on a
        /// closed one-dimensional domain, each component in its own plane,
        /// with the Product and its layout.
        fn sweep() -> (Unit, FiberRef, LayoutRef) {
            let mut tables = Tables::default();
            let real = tables.kinds.fiber(Fiber::Real);
            let members = ["d", "px", "py", "pz", "e"].map(|name| (name.to_string(), real));
            let state = tables.kinds.fiber(Fiber::Product(members.to_vec()));
            let field = tables.kinds.define(Kind::Array {
                element: state,
                axes: vec![AxisKind::Closed],
            });
            let scalar = tables.layouts.define(Layout::Scalar(Scalar::F64));
            let planar = tables.layouts.define(Layout::Repeat {
                part: scalar,
                count: 5,
                plane_step: 1,
                offset_step: 0,
            });
            let layout = tables.layouts.define(Layout::Array(planar));
            let input = tables.port(field, layout, vec![at(0)], &[0, 1, 2, 3, 4]);
            let output = tables.port(field, layout, vec![at(0)], &[5, 6, 7, 8, 9]);
            let mut storage = vec![Storage::Input(need(8, vec![at(0)])); 5];
            storage.extend(vec![Storage::Output(need(8, vec![at(0)])); 5]);
            let unit = Unit {
                inputs: vec![input],
                outputs: vec![output],
                storage,
                shape_fields: vec![ShapeField::Domain { rank: 1 }],
                stages: vec![step(&[0, 1, 2, 3, 4], &[5, 6, 7, 8, 9], at(0))],
                ..tables.unit()
            };
            (unit, state, planar)
        }

        /// The sweep as two maps: one yields a flux of every component at
        /// each cell's left face into scratch, and one updates each cell
        /// from the fluxes at its two faces. Reads past either end of the
        /// closed axis miss as zero.
        fn fluxes(state: FiberRef, planar: LayoutRef) -> Sites {
            let scratch = SiteField::Scratch {
                element: state,
                layout: planar,
                domain: 0,
            };
            let faces =
                (0..5).flat_map(|leaf| [read(0, leaf, &[-1], Some(0)), read(0, leaf, &[0], None)]);
            let cells = (0..5).flat_map(|leaf| {
                [
                    read(2, leaf, &[0], None),
                    read(2, leaf, &[1], Some(0)),
                    read(0, leaf, &[0], None),
                ]
            });
            let fields = vec![SiteField::Input(0), SiteField::Output(0), scratch];
            let maps = vec![
                map("faces", 2, faces.collect(), yields(2, 0..5)),
                map("cells", 1, cells.collect(), yields(1, 0..5)),
            ];
            sites(fields, maps)
        }

        /// An Array of binary32 Reals computed from Arrays of Bools, Ints,
        /// binary32 Reals and a Sum, all on one closed domain, and one map
        /// that reads each leaf with a miss value.
        fn mixed() -> (Unit, Sites) {
            let mut tables = Tables::default();
            let (flags, flag) = tables.array(Fiber::Bool, Scalar::I32);
            let (counts, count) = tables.array(Fiber::Int, Scalar::I32);
            let (reals, real) = tables.array(Fiber::Real, Scalar::F32);
            let element = tables.kinds.fiber(Fiber::Real);
            let variants = vec![("none".into(), None), ("some".into(), Some(element))];
            let element = tables.kinds.fiber(Fiber::Sum(variants));
            let options = tables.kinds.define(Kind::Array {
                element,
                axes: vec![AxisKind::Closed],
            });
            let tag = tables.layouts.define(Layout::Scalar(Scalar::I32));
            let value = tables.layouts.define(Layout::Scalar(Scalar::F32));
            let sum = tables
                .layouts
                .define(Layout::Group(vec![part(tag, 0, 0), part(value, 0, 4)]));
            let option = tables.layouts.define(Layout::Array(sum));
            let ports = [
                (flags, flag),
                (counts, count),
                (reals, real),
                (options, option),
            ];
            let inputs = ports.iter().zip(0..);
            let inputs = inputs
                .map(|((kind, layout), slot)| tables.port(*kind, *layout, vec![at(0)], &[slot]));
            let mut storage = vec![Storage::Input(need(4, vec![at(0)])); 3];
            storage.push(Storage::Input(need(8, vec![at(0)])));
            storage.push(Storage::Output(need(4, vec![at(0)])));
            let unit = Unit {
                inputs: inputs.collect(),
                outputs: vec![tables.port(reals, real, vec![at(0)], &[4])],
                storage,
                shape_fields: vec![ShapeField::Domain { rank: 1 }],
                stages: vec![step(&[0, 1, 2, 3], &[4], at(0))],
                ..tables.unit()
            };
            let operands = vec![
                read(0, 0, &[1], Some(1)),
                read(1, 0, &[1], Some(2)),
                read(2, 0, &[1], Some(0x7fc0_0000)),
                read(3, 0, &[1], Some(1)),
                read(3, 1, &[1], Some(0)),
            ];
            let fields = (0..4).map(SiteField::Input).chain([SiteField::Output(0)]);
            let maps = vec![map("mixed", 4, operands, yields(4, 0..1))];
            (unit, sites(fields.collect(), maps))
        }

        /// One Array of Reals filled over a domain that a first stage
        /// determines. With `assumes`, the input assumes its domain equals
        /// that one.
        fn measured(assumes: bool) -> Unit {
            let mut tables = Tables::default();
            let (array, layout) = tables.reals();
            let mut input: InputPort = tables.port(array, layout, vec![at(0)], &[0]);
            if assumes {
                input.assumes.push(Assumed {
                    field: 0,
                    equals: ShapeRef(1),
                });
            }
            let fill = Stage {
                entry: "fill".into(),
                reads: vec![Slot(0)],
                ..stage(&[1], &[1], &[])
            };
            Unit {
                inputs: vec![input],
                outputs: vec![tables.port(array, layout, vec![at(1)], &[1])],
                storage: vec![
                    Storage::Input(need(8, vec![at(0)])),
                    Storage::Output(need(8, vec![at(1)])),
                ],
                shape_fields: vec![ShapeField::Domain { rank: 1 }; 2],
                stages: vec![stage(&[], &[], &[1]), fill],
                ..tables.unit()
            }
        }

        fn copy() -> Sites {
            let fields = vec![SiteField::Input(0), SiteField::Output(0)];
            let copy = map("copy", 1, vec![read(0, 0, &[0], None)], yields(1, 0..1));
            sites(fields, vec![copy])
        }

        #[test]
        fn one_map_restates_a_stencil_and_is_kept_with_its_unit() {
            let unit = emitted(stencil(at(0)), Code::Wasm(vec![0, 97]));
            let code = SiteCode::Wasm(vec![0, 97, 115]);
            let kept = EmittedSites::new(unit, laplacian(), code.clone()).expect("consistent");
            assert_eq!(kept.sites(), &laplacian());
            assert_eq!(kept.code(), &code);
            assert!(matches!(&kept.emitted().code, Code::Wasm(bytes) if bytes == &[0, 97]));
            assert_eq!(kept.emitted().unit.unit().stages[0].entry, "step");
        }

        #[test]
        fn the_parts_come_out_as_they_went_in() {
            let unit = emitted(stencil(at(0)), Code::Wasm(vec![0, 97]));
            let checked = format!("{:?}", unit.unit);
            let code = SiteCode::Wasm(vec![0, 97, 115]);
            let kept = EmittedSites::new(unit, laplacian(), code.clone()).expect("consistent");
            let (unit, sites, site_code) = kept.into_parts();
            assert_eq!(format!("{:?}", unit.unit), checked);
            assert!(matches!(unit.code, Code::Wasm(bytes) if bytes == [0, 97]));
            assert_eq!(sites, laplacian());
            assert_eq!(site_code, code);
        }

        #[test]
        fn a_refused_description_hands_its_unit_back() {
            let refused = |sites: Sites, code: SiteCode| {
                let unit = emitted(stencil(at(0)), Code::Wasm(vec![0, 97]));
                let checked = format!("{:?}", unit.unit);
                let Err(refusal) = EmittedSites::try_new(unit, sites, code) else {
                    panic!("a refusal")
                };
                assert_eq!(format!("{:?}", refusal.emitted.unit), checked);
                assert!(matches!(refusal.emitted.code, Code::Wasm(bytes) if bytes == [0, 97]));
                refusal.defect
            };
            let wasm = || SiteCode::Wasm(Vec::new());
            let target = refused(laplacian(), SiteCode::Metal(String::new()));
            assert_eq!(target, SiteDefect::Target);
            let mut unnamed = laplacian();
            unnamed.fields.pop();
            assert_eq!(refused(unnamed.clone(), wasm()), SiteDefect::Outputs);
            // `new` refuses alike and keeps only the defect.
            let unit = emitted(stencil(at(0)), Code::Wasm(Vec::new()));
            let dropped = EmittedSites::new(unit, unnamed, wasm()).err();
            assert_eq!(dropped, Some(SiteDefect::Outputs));
        }

        #[test]
        fn two_maps_pass_five_components_through_scratch() {
            let (unit, state, planar) = sweep();
            let unit = emitted(unit, Code::Metal(String::new()));
            let code = SiteCode::Metal(String::new());
            assert!(EmittedSites::new(unit, fluxes(state, planar), code).is_ok());
        }

        #[test]
        fn a_scalar_operand_reads_an_input_whose_kind_is_a_fiber() {
            let mut unit = stencil(at(0));
            let real = unit.kinds.fiber(Fiber::Real);
            let coefficient = unit.kinds.define(Kind::Fiber(real));
            let scalar = unit.layouts.define(Layout::Scalar(Scalar::F64));
            unit.inputs.push(InputPort {
                node: NODE,
                kind: coefficient,
                layout: scalar,
                shape: Vec::new(),
                planes: vec![Slot(2)],
                assumes: Vec::new(),
            });
            unit.storage.push(Storage::Input(need(8, Vec::new())));
            let with = |operand| {
                let mut sites = laplacian();
                sites.maps[0].operands.push(operand);
                sites
            };
            let scalar = |input, leaf| Operand::Scalar {
                input,
                leaf: Leaf(leaf),
            };
            assert_eq!(check(unit.clone(), with(scalar(1, 0))), Ok(()));
            // An Array input, and a leaf a Real does not have.
            let unknown = Err(SiteDefect::Unknown { map: 0 });
            assert_eq!(check(unit.clone(), with(scalar(0, 0))), unknown);
            assert_eq!(check(unit.clone(), with(scalar(1, 1))), unknown);
            // A fiber input is not a field.
            let mut sites = with(scalar(1, 0));
            sites.fields.push(SiteField::Input(1));
            assert_eq!(check(unit, sites), Err(SiteDefect::Field(2)));
        }

        #[test]
        fn extent_relation_checks_both_input_ports_axis_and_uniqueness() {
            let mut unit = stencil(at(0));
            let integer = unit.kinds.fiber(Fiber::Int);
            let kind = unit.kinds.define(Kind::Fiber(integer));
            let layout = unit.layouts.define(Layout::Scalar(Scalar::I32));
            unit.inputs.push(InputPort {
                node: Node::Derived(DerivedId(61)),
                kind,
                layout,
                shape: vec![],
                planes: vec![Slot(2)],
                assumes: vec![],
            });
            unit.storage.push(Storage::Input(need(4, vec![])));
            let relation = SiteAxisExtent {
                scalar_input: 1,
                domain_input: 0,
                axis: 1,
            };
            let validate = |extents| {
                EmittedSites::try_new_with_axis_extents(
                    emitted(unit.clone(), Code::Metal(String::new())),
                    laplacian(),
                    SiteCode::Metal(String::new()),
                    extents,
                )
                .map(|s| s.axis_extents().to_vec())
                .map_err(|r| r.defect)
            };
            assert_eq!(validate(vec![relation]), Ok(vec![relation]));
            for bad in [
                SiteAxisExtent {
                    scalar_input: 0,
                    ..relation
                },
                SiteAxisExtent {
                    domain_input: 1,
                    ..relation
                },
                SiteAxisExtent {
                    axis: 2,
                    ..relation
                },
            ] {
                assert_eq!(validate(vec![bad]), Err(SiteDefect::AxisExtent(0)));
            }
            assert_eq!(
                validate(vec![relation, relation]),
                Err(SiteDefect::AxisExtent(1))
            );
        }

        #[test]
        fn site_code_is_for_the_target_of_the_units_code() {
            let refused = |code: Code, sites: SiteCode| {
                let unit = emitted(stencil(at(0)), code);
                EmittedSites::new(unit, laplacian(), sites).err()
            };
            let target = Some(SiteDefect::Target);
            assert_eq!(
                refused(Code::Wasm(Vec::new()), SiteCode::Metal(String::new())),
                target
            );
            assert_eq!(
                refused(Code::Metal(String::new()), SiteCode::Cuda(String::new())),
                target
            );
            // Host code has no site description.
            let host = Code::Host(HostCode::default());
            assert_eq!(refused(host, SiteCode::Wasm(Vec::new())), target);
        }

        #[test]
        fn a_unit_that_selects_an_input_has_no_description_even_an_empty_one() {
            let mut tables = Tables::default();
            let (array, layout) = tables.reals();
            let unit = Unit {
                inputs: vec![tables.port(array, layout, vec![at(0)], &[0])],
                selected: vec![Selection {
                    demand: STATE,
                    kind: array,
                    condition: None,
                    first: 0,
                    otherwise: None,
                }],
                storage: vec![Storage::Input(need(8, vec![at(0)]))],
                shape_fields: vec![ShapeField::Domain { rank: 1 }],
                ..tables.unit()
            };
            let empty = sites(Vec::new(), Vec::new());
            assert_eq!(check(unit, empty), Err(SiteDefect::Selected));
        }

        #[test]
        fn an_input_may_not_assume_a_shape_a_stage_determines() {
            let refused = check(measured(true), copy());
            assert_eq!(refused, Err(SiteDefect::Assumes { input: 0 }));
        }

        #[test]
        fn a_field_is_a_port_holding_an_array_with_bounded_axes() {
            let mut sites = laplacian();
            sites.fields[0] = SiteField::Input(3);
            assert_eq!(check(stencil(at(0)), sites), Err(SiteDefect::Field(0)));
        }

        #[test]
        fn a_port_is_named_by_one_field() {
            let mut sites = laplacian();
            sites.fields.push(SiteField::Input(0));
            assert_eq!(check(stencil(at(0)), sites), Err(SiteDefect::Repeated(2)));
        }

        #[test]
        fn scratch_has_an_earlier_fields_domain_and_a_fiber_in_a_fitting_layout() {
            let (unit, state, planar) = sweep();
            let scratch = |element, layout, domain| {
                let mut sites = fluxes(state, planar);
                sites.fields[2] = SiteField::Scratch {
                    element,
                    layout,
                    domain,
                };
                sites
            };
            let refused = Err(SiteDefect::Scratch(2));
            assert_eq!(check(unit.clone(), scratch(state, planar, 2)), refused);
            assert_eq!(
                check(unit.clone(), scratch(FiberRef(9), planar, 0)),
                refused
            );
            // The Array's own layout, not its element's.
            let array = LayoutRef(planar.0 + 1);
            assert_eq!(check(unit.clone(), scratch(state, array, 0)), refused);

            // A fiber with more scalars than a leaf can number: two Products
            // of two Products of two Vectors of 2^29 - 1 Complex values.
            let mut unit = unit;
            let (kinds, layouts) = (&mut unit.kinds, &mut unit.layouts);
            let mut fiber = kinds.fiber(Fiber::Vector {
                over: Field::Complex,
                count: (1 << 29) - 1,
            });
            let real = layouts.define(Layout::Scalar(Scalar::F32));
            let complex = layouts.define(Layout::Repeat {
                part: real,
                count: 2,
                plane_step: 0,
                offset_step: 4,
            });
            let mut layout = layouts.define(Layout::Repeat {
                part: complex,
                count: (1 << 29) - 1,
                plane_step: 0,
                offset_step: 8,
            });
            for planes in [1, 2, 4] {
                fiber = kinds.fiber(Fiber::Product(vec![
                    ("a".into(), fiber),
                    ("b".into(), fiber),
                ]));
                let parts = vec![part(layout, 0, 0), part(layout, planes, 0)];
                layout = layouts.define(Layout::Group(parts));
            }
            let whole = kinds.define(Kind::Fiber(fiber));
            assert_eq!(
                kinds.scalar_counts()[whole.0 as usize],
                Some((1 << 33) - 16)
            );
            assert_eq!(check(unit, scratch(fiber, layout, 0)), refused);
        }

        #[test]
        fn an_output_whose_domain_a_stage_determines_has_no_description() {
            let refused = check(measured(false), copy());
            assert_eq!(refused, Err(SiteDefect::Unresolved(1)));
        }

        #[test]
        fn every_output_of_the_unit_is_a_field() {
            let mut sites = laplacian();
            sites.fields.pop();
            assert_eq!(check(stencil(at(0)), sites), Err(SiteDefect::Outputs));
        }

        #[test]
        fn the_tests_use_shape_values_an_input_supplies() {
            let mut unit = stencil(at(0));
            unit.shape_fields.push(ShapeField::Length);
            unit.stages.push(stage(&[], &[], &[1]));
            let using = |uses| Sites {
                uses,
                ..laplacian()
            };
            assert_eq!(check(unit.clone(), using(vec![at(0)])), Ok(()));
            // A value a stage determines, and one the unit does not have.
            let refused = Err(SiteDefect::Use(1));
            assert_eq!(check(unit.clone(), using(vec![at(0), at(1)])), refused);
            assert_eq!(check(unit, using(vec![at(0), at(2)])), refused);
        }

        #[test]
        fn a_test_reads_only_the_words_its_uses_make() {
            // The input's domain makes four words, a fixed domain of one
            // axis two more.
            let fixed = ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis {
                origin: 0,
                extent: 8,
            }]));
            let reading = |word| {
                let mut sites = laplacian();
                sites.uses.push(fixed.clone());
                let test = FrameTest::Equal(FrameValue::Word(word), FrameValue::Constant(8));
                sites.tests.push(test);
                sites
            };
            assert_eq!(check(stencil(at(0)), reading(5)), Ok(()));
            assert_eq!(check(stencil(at(0)), reading(6)), Err(SiteDefect::Test(1)));
        }

        #[test]
        fn a_map_entry_names_one_function_in_one_role() {
            let mut unit = stencil(at(0));
            unit.stages[0].fast = Some(FastEntry {
                entry: "step_fast".into(),
                tests: Vec::new(),
            });
            let named = |entry: &str| {
                let mut sites = laplacian();
                sites.maps[0].entry = entry.into();
                check(unit.clone(), sites)
            };
            let refused = Err(SiteDefect::Entry { map: 0 });
            assert_eq!(named("step"), refused);
            assert_eq!(named("step_fast"), refused);
            // An empty name would admit every other name in the code.
            assert_eq!(named(""), refused);
            let (unit, state, planar) = sweep();
            let mut sites = fluxes(state, planar);
            sites.maps[1].entry = "faces".into();
            assert_eq!(check(unit, sites), Err(SiteDefect::Entry { map: 1 }));
        }

        #[test]
        fn a_map_names_only_fields_and_leaves_that_exist() {
            let changed = |change: fn(&mut SiteMap)| {
                let mut sites = laplacian();
                change(&mut sites.maps[0]);
                check(stencil(at(0)), sites)
            };
            let refused = Err(SiteDefect::Unknown { map: 0 });
            assert_eq!(changed(|map| map.over = 2), refused);
            assert_eq!(
                changed(|map| map.operands[4] = read(0, 1, &[0, 0], None)),
                refused
            );
            assert_eq!(changed(|map| map.results[0].field = 2), refused);
        }

        #[test]
        fn a_read_has_one_offset_for_each_axis() {
            let mut sites = laplacian();
            sites.maps[0].operands[2] = read(0, 0, &[-1], None);
            let refused = Err(SiteDefect::Rank { map: 0, operand: 2 });
            assert_eq!(check(stencil(at(0)), sites), refused);
        }

        #[test]
        fn a_miss_is_a_value_of_its_leaf() {
            let (unit, accepted) = mixed();
            let missing = |operand: usize, bits| {
                let mut sites = accepted.clone();
                let Operand::Read { miss, .. } = &mut sites.maps[0].operands[operand] else {
                    unreachable!("every operand reads");
                };
                *miss = Some(bits);
                check(unit.clone(), sites)
            };
            assert_eq!(check(unit.clone(), accepted.clone()), Ok(()));
            let refused = |operand| Err(SiteDefect::Miss { map: 0, operand });
            // 2 is an Int but not a Bool, though both are stored as I32.
            assert_eq!(missing(0, 2), refused(0));
            assert_eq!(missing(1, u64::from(u32::MAX)), Ok(()));
            // Bit 40 is beyond a binary32 Real.
            assert_eq!(missing(2, 1 << 40), refused(2));
            // A tag holds the position of one of the Sum's two variants.
            assert_eq!(missing(3, 2), refused(3));
        }

        #[test]
        fn a_map_reads_only_what_an_earlier_map_yields() {
            let (unit, state, planar) = sweep();
            // The faces read a flux they yield themselves.
            let mut own = fluxes(state, planar);
            own.maps[0].operands.push(read(2, 0, &[0], None));
            let refused = Err(SiteDefect::ReadsUnwritten {
                map: 0,
                operand: 10,
            });
            assert_eq!(check(unit.clone(), own), refused);
            // The cells read fluxes a later map yields.
            let mut later = fluxes(state, planar);
            later.maps.swap(0, 1);
            let refused = Err(SiteDefect::ReadsUnwritten { map: 0, operand: 0 });
            assert_eq!(check(unit, later), refused);
        }

        #[test]
        fn a_result_is_written_on_the_domain_its_map_covers() {
            // An output on a fixed domain of its own, which the map covers.
            let fixed = ShapeEntry::Fixed(ShapeValue::Domain(vec![
                Axis {
                    origin: 0,
                    extent: 4
                };
                2
            ]));
            assert_eq!(check(stencil(fixed.clone()), laplacian()), Ok(()));
            let refused = Err(SiteDefect::Result { map: 0, result: 0 });
            // Covering the input's domain instead.
            let mut sites = laplacian();
            sites.maps[0].over = 0;
            assert_eq!(check(stencil(fixed), sites), refused);
            // Writing the input.
            let mut sites = laplacian();
            sites.maps[0].results[0].field = 0;
            assert_eq!(check(stencil(at(0)), sites), refused);
        }

        #[test]
        fn each_written_leaf_has_exactly_one_result() {
            let (unit, state, planar) = sweep();
            let mut twice = fluxes(state, planar);
            twice.maps[1].results[4].leaf = Leaf(0);
            let refused = |leaf| {
                Err(SiteDefect::Written {
                    field: 1,
                    leaf: Leaf(leaf),
                })
            };
            assert_eq!(check(unit.clone(), twice), refused(0));
            let mut never = fluxes(state, planar);
            never.maps[1].results.pop();
            assert_eq!(check(unit, never), refused(4));
        }

        #[test]
        fn the_first_defect_in_the_stated_order_is_reported() {
            // A missing output comes before a map named as a stage.
            let mut sites = laplacian();
            sites.fields.pop();
            sites.maps[0].entry = "step".into();
            assert_eq!(check(stencil(at(0)), sites), Err(SiteDefect::Outputs));
            // Within a map, every read's rank before any read's miss.
            let (unit, mut sites) = mixed();
            let operands = &mut sites.maps[0].operands;
            operands[0] = read(0, 0, &[1], Some(2));
            operands[2] = read(2, 0, &[1, 1], None);
            let refused = Err(SiteDefect::Rank { map: 0, operand: 2 });
            assert_eq!(check(unit, sites), refused);
        }
    }
}

mod host {
    use crate::*;

    fn template() -> (Unit, HostCode) {
        let mut kinds = Kinds::default();
        let kind = kinds.define(Kind::String);
        let mut layouts = Layouts::default();
        let layout = layouts.define(Layout::Utf8);
        let length = ShapeEntry::Runtime(ShapeRef(0));
        let unit = Unit {
            kinds,
            layouts,
            outputs: vec![OutputPort {
                demand: Demand::Value(Node::Derived(DerivedId(0))),
                kind,
                layout,
                shape: vec![length.clone()],
                planes: vec![Slot(0)],
            }],
            storage: vec![Storage::Output(Need {
                memory: Memory::Host,
                element_bytes: 1,
                align: 1,
                capacity: Capacity(vec![length.clone()]),
            })],
            shape_fields: vec![ShapeField::EncodedLength],
            stages: vec![
                Stage {
                    entry: "measure".into(),
                    determines: vec![ShapeRef(0)],
                    ..Stage::default()
                },
                Stage {
                    entry: "fill".into(),
                    writes: vec![Slot(0)],
                    uses: vec![ShapeRef(0)],
                    ..Stage::default()
                },
            ],
            ..Unit::default()
        };
        let code = HostCode {
            text: vec![
                TextOp::Literal("v=".into()),
                TextOp::Format {
                    value: TextScalar::Real32(0.1f32.to_bits()),
                    format: TextFormat::default(),
                },
                TextOp::Concat(vec![TextRef(0), TextRef(1), TextRef(0)]),
            ],
            stages: vec![
                HostStage::Measure {
                    text: TextRef(2),
                    output: ShapeRef(0),
                },
                HostStage::Fill {
                    text: TextRef(2),
                    output: Slot(0),
                    length,
                },
            ],
        };
        (unit, code)
    }

    #[test]
    fn comparison_checks_utf8_inputs_and_the_numerical_bool_output() {
        let mut unit = Unit::default();
        let string = unit.kinds.define(Kind::String);
        let boolean = unit.kinds.fiber(Fiber::Bool);
        let boolean = unit.kinds.define(Kind::Fiber(boolean));
        let utf8 = unit.layouts.define(Layout::Utf8);
        let i32 = unit.layouts.define(Layout::Scalar(Scalar::I32));
        let lengths = [ShapeRef(0), ShapeRef(1)];
        let inputs = [Slot(0), Slot(1)];
        for (slot, length) in inputs.into_iter().zip(lengths) {
            let shape = vec![ShapeEntry::Runtime(length)];
            unit.shape_fields.push(ShapeField::EncodedLength);
            unit.inputs.push(InputPort {
                node: Node::Derived(DerivedId(slot.0)),
                kind: string,
                layout: utf8,
                shape: shape.clone(),
                planes: vec![slot],
                assumes: vec![],
            });
            unit.storage.push(Storage::Input(Need {
                memory: Memory::Host,
                element_bytes: 1,
                align: 1,
                capacity: Capacity(shape),
            }));
        }
        let output = Slot(2);
        unit.outputs.push(OutputPort {
            demand: Demand::Value(Node::Derived(DerivedId(2))),
            kind: boolean,
            layout: i32,
            shape: vec![],
            planes: vec![output],
        });
        unit.storage.push(Storage::Output(Need {
            memory: Memory::Linear,
            element_bytes: 4,
            align: 4,
            capacity: Capacity::default(),
        }));
        unit.stages.push(Stage {
            entry: "compare".into(),
            reads: inputs.to_vec(),
            uses: lengths.to_vec(),
            writes: vec![output],
            ..Default::default()
        });
        let code = HostCode {
            text: vec![],
            stages: vec![HostStage::CompareUtf8 {
                inputs,
                lengths,
                output,
                unequal: false,
            }],
        };
        let checked = unit.clone().check().unwrap();
        assert_eq!(code.check(&checked), Ok(()));
        let mut wrong_length = code.clone();
        let HostStage::CompareUtf8 { lengths, .. } = &mut wrong_length.stages[0] else {
            unreachable!()
        };
        lengths.swap(0, 1);
        assert_eq!(
            wrong_length.check(&checked),
            Err(HostDefect::Stage { index: 0 })
        );

        let Storage::Output(need) = &mut unit.storage[output.0 as usize] else {
            unreachable!()
        };
        need.memory = Memory::Host;
        assert_eq!(
            code.check(&unit.check().unwrap()),
            Err(HostDefect::Storage { slot: output })
        );
    }

    #[test]
    fn lookup_requires_a_unique_ordered_table_and_an_int_output() {
        let mut unit = Unit::default();
        let string = unit.kinds.define(Kind::String);
        let int = unit.kinds.fiber(Fiber::Int);
        let int = unit.kinds.define(Kind::Fiber(int));
        let utf8 = unit.layouts.define(Layout::Utf8);
        let i32 = unit.layouts.define(Layout::Scalar(Scalar::I32));
        let key = Slot(0);
        let length = ShapeRef(0);
        let output = Slot(1);
        let shape = vec![ShapeEntry::Runtime(length)];
        unit.shape_fields.push(ShapeField::EncodedLength);
        unit.inputs.push(InputPort {
            node: Node::Derived(DerivedId(0)),
            kind: string,
            layout: utf8,
            shape: shape.clone(),
            planes: vec![key],
            assumes: vec![],
        });
        unit.storage.push(Storage::Input(Need {
            memory: Memory::Host,
            element_bytes: 1,
            align: 1,
            capacity: Capacity(shape),
        }));
        unit.outputs.push(OutputPort {
            demand: Demand::Value(Node::Derived(DerivedId(1))),
            kind: int,
            layout: i32,
            shape: vec![],
            planes: vec![output],
        });
        unit.storage.push(Storage::Output(Need {
            memory: Memory::Linear,
            element_bytes: 4,
            align: 4,
            capacity: Capacity::default(),
        }));
        unit.stages.push(Stage {
            entry: "lookup".into(),
            reads: vec![key],
            uses: vec![length],
            writes: vec![output],
            ..Stage::default()
        });
        let code = |entries| HostCode {
            text: vec![],
            stages: vec![HostStage::LookupInt {
                key,
                length,
                output,
                entries,
            }],
        };
        let checked = unit.clone().check().unwrap();
        let good = code(vec![("a".into(), 1), ("é".into(), 2)]);
        assert_eq!(good.check(&checked), Ok(()));
        for malformed in [["a", "a"], ["é", "a"]] {
            assert_eq!(
                code(malformed.map(|key| (key.into(), 1)).to_vec()).check(&checked),
                Err(HostDefect::Stage { index: 0 })
            );
        }
        let boolean = unit.kinds.fiber(Fiber::Bool);
        unit.outputs[0].kind = unit.kinds.define(Kind::Fiber(boolean));
        assert_eq!(
            good.check(&unit.check().unwrap()),
            Err(HostDefect::Output { index: 0 })
        );
    }

    #[test]
    fn input_format_checks_the_scalar_port_and_both_stage_reads() {
        let (mut unit, mut code) = template();
        let fiber = unit.kinds.fiber(Fiber::Real);
        let kind = unit.kinds.define(Kind::Fiber(fiber));
        let layout = unit.layouts.define(Layout::Scalar(Scalar::F64));
        let slot = Slot(1);
        unit.inputs.push(InputPort {
            node: Node::Derived(DerivedId(1)),
            kind,
            layout,
            shape: vec![],
            planes: vec![slot],
            assumes: vec![],
        });
        unit.storage.push(Storage::Input(Need {
            memory: Memory::Linear,
            element_bytes: 8,
            align: 8,
            capacity: Capacity::default(),
        }));
        for stage in &mut unit.stages {
            stage.reads = vec![slot];
        }
        code.text[1] = TextOp::FormatInput {
            slot,
            format: TextFormat::default(),
        };
        assert_eq!(code.check(&unit.clone().check().unwrap()), Ok(()));
        unit.stages[1].reads.clear();
        assert_eq!(
            code.check(&unit.clone().check().unwrap()),
            Err(HostDefect::Stage { index: 1 })
        );
        unit.stages[1].reads.push(slot);
        let Storage::Input(need) = &mut unit.storage[1] else {
            unreachable!()
        };
        need.memory = Memory::Host;
        assert_eq!(
            code.check(&unit.check().unwrap()),
            Err(HostDefect::Storage { slot })
        );
    }

    #[test]
    fn native_text_agrees_with_storage_and_shape_before_execution() {
        let (unit, code) = template();
        assert_eq!(unit.kinds.notation(KindRef(0)), "String");
        assert_eq!(
            unit.kinds.shape_fields(KindRef(0)),
            [ShapeField::EncodedLength]
        );
        assert_eq!(unit.layouts.measure(1).unwrap().spans, [vec![(0, 1)]]);
        let checked = unit.check().unwrap();
        assert_eq!(code.check(&checked), Ok(()));
        let mut mismatched = code.clone();
        let HostStage::Fill { text, .. } = &mut mismatched.stages[1] else {
            unreachable!()
        };
        *text = TextRef(0);
        assert_eq!(
            mismatched.check(&checked),
            Err(HostDefect::Stage { index: 1 })
        );
        let mut forward = code.clone();
        forward.text[0] = TextOp::Concat(vec![TextRef(1)]);
        assert_eq!(
            forward.check(&checked),
            Err(HostDefect::TextReference {
                at: TextRef(0),
                names: TextRef(1)
            })
        );
        let mut precision = code.clone();
        precision.text[1] = TextOp::Format {
            value: TextScalar::Int(1),
            format: TextFormat {
                digits: Some(18),
                ..TextFormat::default()
            },
        };
        assert_eq!(
            precision.check(&checked),
            Err(HostDefect::Format { at: TextRef(1) })
        );
    }

    #[test]
    fn host_literals_and_every_shared_output_fit_the_same_capacity() {
        let (mut unit, mut code) = template();
        let fixed = ShapeEntry::Fixed(ShapeValue::EncodedLength(2));
        unit.shape_fields.clear();
        unit.stages.remove(0);
        unit.stages[0].uses.clear();
        unit.outputs[0].shape = vec![fixed.clone()];
        let Storage::Output(need) = &mut unit.storage[0] else {
            unreachable!()
        };
        need.capacity = Capacity(vec![fixed.clone()]);
        code.text = vec![TextOp::Literal("é".into())];
        code.stages = vec![HostStage::Fill {
            text: TextRef(0),
            output: Slot(0),
            length: fixed,
        }];
        assert_eq!(code.check(&unit.clone().check().unwrap()), Ok(()));
        let mut extra = unit.outputs[0].clone();
        extra.demand = Demand::Value(Node::Derived(DerivedId(1)));
        unit.outputs.push(extra.clone());
        assert_eq!(code.check(&unit.clone().check().unwrap()), Ok(()));
        unit.outputs.pop();
        extra.shape = vec![ShapeEntry::Fixed(ShapeValue::EncodedLength(100))];
        unit.outputs.push(extra);
        assert_eq!(
            code.check(&unit.clone().check().unwrap()),
            Err(HostDefect::Output { index: 1 })
        );
        unit.outputs.pop();
        code.text[0] = TextOp::Literal("longer".into());
        assert_eq!(
            code.check(&unit.clone().check().unwrap()),
            Err(HostDefect::Stage { index: 0 })
        );
        code.text[0] = TextOp::Literal("é".into());
        unit.outputs[0].demand = Demand::Initial(StateId(0));
        assert_eq!(
            code.check(&unit.check().unwrap()),
            Err(HostDefect::Output { index: 0 })
        );
    }

    #[test]
    fn a_native_unit_cannot_assign_two_values_to_one_demand() {
        let (mut unit, mut code) = template();
        let fixed = ShapeEntry::Fixed(ShapeValue::EncodedLength(1));
        unit.shape_fields.clear();
        unit.stages = vec![
            Stage {
                writes: vec![Slot(0)],
                ..Stage::default()
            },
            Stage {
                writes: vec![Slot(1)],
                ..Stage::default()
            },
        ];
        unit.outputs[0].shape = vec![fixed.clone()];
        let mut second = unit.outputs[0].clone();
        second.planes = vec![Slot(1)];
        unit.outputs.push(second);
        let Storage::Output(need) = &mut unit.storage[0] else {
            unreachable!()
        };
        need.capacity = Capacity(vec![fixed.clone()]);
        unit.storage.push(unit.storage[0].clone());
        code.text = vec![TextOp::Literal("A".into()), TextOp::Literal("B".into())];
        code.stages = vec![
            HostStage::Fill {
                text: TextRef(0),
                output: Slot(0),
                length: fixed.clone(),
            },
            HostStage::Fill {
                text: TextRef(1),
                output: Slot(1),
                length: fixed,
            },
        ];
        assert_eq!(
            code.check(&unit.clone().check().unwrap()),
            Err(HostDefect::Output { index: 1 })
        );
        unit.outputs[1].demand = Demand::Value(Node::Derived(DerivedId(1)));
        assert_eq!(code.check(&unit.check().unwrap()), Ok(()));
    }

    #[test]
    fn encoded_text_extent_is_distinct_from_list_length_and_dispatch() {
        assert_eq!(ShapeValue::EncodedLength(0).count(), Some(0));
        assert!(!ShapeValue::EncodedLength(3).is(ShapeField::Length));
        let (mut unit, _) = template();
        unit.stages[1].extent = Some(ShapeEntry::Runtime(ShapeRef(0)));
        assert!(matches!(
            unit.check(),
            Err(Refusal::Defect(Defect::ExtentNotACount(1)))
        ));
        let (mut unit, _) = template();
        unit.outputs[0].shape = vec![ShapeEntry::Fixed(ShapeValue::Length(3))];
        assert!(unit.check().is_err());
    }
}

#[test]
fn native_launch_dimensions_preserve_the_inner_axes_and_count_every_site() {
    use crate::{Axis, ShapeValue};
    let grid = |extents: &[u64]| {
        ShapeValue::Domain(
            extents
                .iter()
                .map(|&extent| Axis { origin: -2, extent })
                .collect(),
        )
        .launch_dimensions()
    };
    assert_eq!(grid(&[2, 3, 5]), Some([5, 3, 2]));
    assert_eq!(grid(&[2, 3, 5, 7, 11]), Some([11, 7, 30]));
    assert_eq!(grid(&[u64::MAX, 2, 1, 0]), Some([0, 1, 1]));
    assert_eq!(grid(&[u64::MAX, 2, 1, 1]), None);
    assert_eq!(grid(&[1, 2, u64::MAX]), None);
    assert_eq!(grid(&[]), Some([1, 1, 1]));
    assert_eq!(ShapeValue::EncodedLength(3).launch_dimensions(), None);
}

mod backend {
    use crate::backend::*;
    use crate::{Checked, Code, Memory, Region, ShapeValue, Target};
    use std::time::Duration;

    #[test]
    fn physical_dimensions_respect_axis_and_kernel_limits() {
        let limits = ([65535; 3], [1024, 1024, 64], 512);
        let fits =
            |grid, block| LaunchDimensions { grid, block }.fits(limits.0, limits.1, limits.2);
        assert!(fits([65535, 2, 1], [32, 16, 1]));
        assert!(!fits([0, 2, 1], [32, 16, 1]));
        assert!(!fits([65536, 2, 1], [32, 16, 1]));
        assert!(!fits([1; 3], [1, 1, 65]));
        assert!(!fits([1; 3], [32, 17, 1]));
        assert!(!LaunchDimensions {
            grid: [1; 3],
            block: [u32::MAX; 3]
        }
        .fits([u32::MAX; 3], [u32::MAX; 3], u32::MAX));
    }

    /// Fast entries follow every stage's own; a stage launches its fast
    /// entry for exactly the frames that pass its tests, frame by frame.
    #[test]
    fn entries_number_fast_entries_after_stages_and_choose_by_frame() {
        use crate::{FastEntry, FrameTest, FrameValue, Stage, Unit};
        let stage = |entry: &str, fast: Option<&str>| Stage {
            entry: entry.into(),
            fast: fast.map(|fast| FastEntry {
                entry: fast.into(),
                tests: vec![FrameTest::Equal(
                    FrameValue::Word(0),
                    FrameValue::Constant(0),
                )],
            }),
            ..Stage::default()
        };
        let unit = Unit {
            stages: vec![
                stage("a", Some("a_fast")),
                stage("b", None),
                stage("a", Some("a_fast")),
            ],
            ..Unit::default()
        };
        let entries = Entries::of(&unit);
        assert_eq!(entries.names(), ["a", "b", "a", "a_fast", "a_fast"]);
        let stages: Vec<_> = (0..5).map(|at| entries.stage(at)).collect();
        assert_eq!(stages, [0, 1, 2, 0, 2]);
        for (stage, passing, failing) in [(0, 3, 0), (1, 1, 1), (2, 4, 2)] {
            for _ in 0..2 {
                assert_eq!(entries.launched(stage, &[0]), passing);
                assert_eq!(entries.launched(stage, &[1]), failing);
            }
        }
        // A word the frame lacks fails the test.
        assert_eq!(entries.launched(0, &[]), 0);
    }

    /// A device implementing every member as the trait states it, with
    /// answers no default gives. Each launch it accepts issues at once. The
    /// launches from the second on fail as one batch of the even tickets,
    /// which a wait reaching them reports, built inside the call; a wait
    /// short of them succeeds. Finish reports a fault of the whole device.
    struct Probe {
        accepted: u64,
        peak: u64,
    }

    impl Probe {
        fn new() -> Self {
            Self {
                accepted: 0,
                peak: 208,
            }
        }
    }

    fn fault(operation: Operation) -> Fault {
        Fault {
            operation,
            detail: String::new(),
            cause: Cause::Device,
        }
    }

    impl Backend for Probe {
        fn target(&self) -> Target {
            Target::Wasm
        }

        fn supports_request_settlement(&self) -> bool {
            true
        }

        fn now(&self) -> Duration {
            Duration::ZERO
        }

        fn memories(&self) -> Vec<Memory> {
            vec![Memory::Linear]
        }

        fn reserved(&self, _: Memory) -> u64 {
            0
        }

        fn alignment(&self, _: Memory) -> u64 {
            256
        }

        fn memory_bytes(&self, _: Memory) -> u64 {
            64
        }

        fn arena_generation(&self, memory: Memory) -> Option<u64> {
            (memory == Memory::Linear).then_some(3)
        }

        fn grow(&mut self, _: Memory, _: u64) -> Result<bool, Fault> {
            Ok(false)
        }

        fn prepare(&mut self, _: &Checked, _: Code) -> Result<Prepared, CodeRefusal> {
            Err(CodeRefusal::MemoryGrowth)
        }

        fn prepare_on(
            &mut self,
            memories: &[Memory],
            _: &Checked,
            code: Code,
        ) -> Result<Prepared, CodeRefusal> {
            assert_eq!(
                memories,
                [Memory::Device(1), Memory::Device(0), Memory::Device(1)]
            );
            assert!(matches!(code, Code::Cuda(source) if source == "site"));
            Ok(Prepared(7))
        }

        fn release(&mut self, _: Prepared) {}

        fn code_held(&self) -> usize {
            0
        }

        fn compact(&mut self, _: Memory) -> Result<bool, Fault> {
            Ok(true)
        }

        fn submit(
            &mut self,
            _: Prepared,
            _: usize,
            _: &[u64],
            _: Option<&ShapeValue>,
            _: bool,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<Submitted, Fault> {
            self.accepted += 1;
            events(DeviceEvent::Issued(Submitted(self.accepted)));
            Ok(Submitted(self.accepted))
        }

        fn submit_after(
            &mut self,
            command: Command<'_>,
            after: &[Submitted],
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<Submitted, Fault> {
            if after.iter().any(|t| t.0 == 0 || t.0 > self.accepted) {
                return Err(fault(Operation::Submit));
            }
            match command {
                Command::Launch {
                    prepared,
                    entry,
                    frame,
                    extent,
                    keep,
                    dimensions,
                } => {
                    assert_eq!(
                        (prepared, entry, frame, keep),
                        (Prepared(7), 2, &[8, 16][..], true)
                    );
                    assert_eq!(extent, Some(&ShapeValue::Length(3)));
                    assert_eq!(
                        dimensions,
                        Some(LaunchDimensions {
                            grid: [2, 3, 1],
                            block: [32, 4, 1]
                        })
                    );
                    assert!(after.is_empty());
                }
                Command::Copy {
                    source,
                    destination,
                    bytes,
                } => {
                    assert_eq!((source.base, source.offset), (Memory::Device(0), 8));
                    assert_eq!(
                        (destination.base, destination.offset),
                        (Memory::Device(1), 16)
                    );
                    assert_eq!(bytes, 4);
                    assert_eq!(after, &[Submitted(1)]);
                }
            }
            self.accepted += 1;
            events(DeviceEvent::Issued(Submitted(self.accepted)));
            Ok(Submitted(self.accepted))
        }

        fn wait(
            &mut self,
            ticket: Submitted,
            kept: Option<&mut [u64]>,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<(), SettlementFailure> {
            if ticket < Submitted(2) {
                if let Some(kept) = kept {
                    kept.fill(ticket.0);
                }
                return Ok(());
            }
            let batch: Vec<_> = (2..=ticket.0).step_by(2).map(Submitted).collect();
            events(DeviceEvent::Fault {
                scope: FaultScope::Batch(&batch),
                fault: fault(Operation::Stages(Vec::new())),
            });
            Err(SettlementFailure::Failed)
        }

        fn finish(
            &mut self,
            events: &mut dyn FnMut(DeviceEvent<'_>),
        ) -> Result<(), SettlementFailure> {
            events(DeviceEvent::Fault {
                scope: FaultScope::Owner,
                fault: fault(Operation::Stages(Vec::new())),
            });
            Err(SettlementFailure::Quarantined)
        }

        fn waits(&self) -> u64 {
            0
        }

        fn read(&self, _: Memory, _: u64, _: &mut [u8]) -> Result<(), Fault> {
            Ok(())
        }

        fn retain_read(
            &mut self,
            region: Region<Memory>,
            bytes: u64,
            keep: std::sync::Arc<dyn Send + Sync>,
        ) -> Result<Option<NativeRead>, Fault> {
            Ok(Some(Box::new((region, bytes, keep))))
        }

        fn write(&mut self, _: Memory, _: u64, _: &[u8]) -> Result<(), Fault> {
            Ok(())
        }

        fn retained_run_bytes(&self, memory: Memory) -> Option<u64> {
            match memory {
                Memory::Linear => Some(16),
                Memory::Host => Some(8),
                Memory::Device(_) => None,
            }
        }

        fn peak_additional_run_bytes(
            &self,
            operation: RunOperation<'_>,
            memory: Memory,
        ) -> Result<Option<u64>, Fault> {
            match (operation, memory) {
                (RunOperation::Grow { bytes, .. }, Memory::Linear) => Ok(Some(bytes)),
                (RunOperation::Submit { frame, keep, .. }, Memory::Host) => {
                    Ok(Some(8 * frame.len() as u64 * u64::from(keep)))
                }
                (RunOperation::SubmitAfter { after, .. }, Memory::Host) => {
                    Ok(Some(16 + after.len() as u64 * 8))
                }
                (RunOperation::Compact { .. }, _) => Err(fault(Operation::Compact(memory))),
                _ => Ok(Some(0)),
            }
        }

        fn take_run_high_water(&mut self) -> Option<u64> {
            Some(std::mem::replace(&mut self.peak, 80))
        }
    }

    /// A boxed device gives each query the device's own answer, including an
    /// alignment the trait has a default for and a mark that restarts when
    /// taken.
    #[test]
    fn a_boxed_device_answers_each_query_as_the_device_does() {
        fn answers(device: &mut impl Backend) {
            assert!(device.supports_request_settlement());
            let region = Region {
                base: Memory::Linear,
                offset: 24,
            };
            let keep = std::sync::Arc::new(());
            let native = device
                .retain_read(region, 64, keep.clone())
                .unwrap()
                .unwrap();
            assert_eq!(std::sync::Arc::strong_count(&keep), 2);
            let native = native
                .downcast::<(Region<Memory>, u64, std::sync::Arc<dyn Send + Sync>)>()
                .unwrap();
            assert_eq!((native.0, native.1), (region, 64));
            drop(native);
            assert_eq!(std::sync::Arc::strong_count(&keep), 1);
            let frame = [0; 4];
            let submit = |keep| RunOperation::Submit {
                prepared: Prepared(1),
                entry: 0,
                frame: &frame,
                extent: None,
                keep,
            };
            let grow = RunOperation::Grow {
                memory: Memory::Linear,
                bytes: 128,
            };
            let compact = RunOperation::Compact {
                memory: Memory::Linear,
            };
            assert_eq!(device.alignment(Memory::Linear), 256);
            assert_eq!(device.arena_generation(Memory::Linear), Some(3));
            assert_eq!(device.arena_generation(Memory::Host), None);
            assert_eq!(device.retained_run_bytes(Memory::Linear), Some(16));
            assert_eq!(device.retained_run_bytes(Memory::Host), Some(8));
            let peak = |operation, memory| device.peak_additional_run_bytes(operation, memory);
            assert_eq!(peak(submit(true), Memory::Host), Ok(Some(32)));
            assert_eq!(peak(submit(false), Memory::Host), Ok(Some(0)));
            assert_eq!(peak(grow, Memory::Linear), Ok(Some(128)));
            assert_eq!(peak(grow, Memory::Host), Ok(Some(0)));
            assert_eq!(
                peak(compact, Memory::Linear),
                Err(fault(Operation::Compact(Memory::Linear)))
            );
            assert_eq!(device.take_run_high_water(), Some(208));
            assert_eq!(device.take_run_high_water(), Some(80));
            assert_eq!(device.compact(Memory::Linear), Ok(true));
        }
        answers(&mut Probe::new());
        answers(&mut (Box::new(Probe::new()) as Box<dyn Backend>));
    }

    #[test]
    fn a_boxed_device_forwards_targeted_commands_and_their_price() {
        let mut device: Box<dyn Backend> = Box::new(Probe::new());
        let unit = crate::Unit::default().check().unwrap();
        let prepared = device
            .prepare_on(
                &[Memory::Device(1), Memory::Device(0), Memory::Device(1)],
                &unit,
                Code::Cuda("site".into()),
            )
            .unwrap();
        let launch = Command::Launch {
            prepared,
            entry: 2,
            frame: &[8, 16],
            extent: Some(&ShapeValue::Length(3)),
            keep: true,
            dimensions: Some(LaunchDimensions {
                grid: [2, 3, 1],
                block: [32, 4, 1],
            }),
        };
        let copy = Command::Copy {
            source: Region {
                base: Memory::Device(0),
                offset: 8,
            },
            destination: Region {
                base: Memory::Device(1),
                offset: 16,
            },
            bytes: 4,
        };
        let mut seen = Vec::new();
        let mut sink = |event: DeviceEvent<'_>| {
            let DeviceEvent::Issued(ticket) = event else {
                panic!("expected issue")
            };
            seen.push(ticket);
        };
        assert_eq!(
            device.submit_after(launch, &[], &mut sink),
            Ok(Submitted(1))
        );
        let after = [Submitted(1)];
        assert_eq!(
            device.peak_additional_run_bytes(
                RunOperation::SubmitAfter {
                    command: copy,
                    after: &after
                },
                Memory::Host
            ),
            Ok(Some(24))
        );
        assert_eq!(
            device.submit_after(copy, &after, &mut sink),
            Ok(Submitted(2))
        );
        assert_eq!(
            device.submit_after(copy, &[Submitted(9)], &mut sink),
            Err(fault(Operation::Submit))
        );
        assert_eq!(seen, [Submitted(1), Submitted(2)]);
    }

    /// The sink takes, through a box, a batch that the device builds inside
    /// the call and lends only for it; the caller keeps its own copy. A
    /// successful wait copies the waited launch's frame into the caller's
    /// slice.
    #[test]
    fn the_sink_takes_a_batch_lent_for_the_call() {
        #[derive(Debug, PartialEq)]
        enum Seen {
            Issued(Submitted),
            Unconfirmed(Submitted),
            Ticket(Submitted),
            Batch(Vec<Submitted>),
            Owner,
        }
        let mut seen = Vec::new();
        let mut sink = |event: DeviceEvent<'_>| {
            seen.push(match event {
                DeviceEvent::Issued(ticket) => Seen::Issued(ticket),
                DeviceEvent::Unconfirmed(ticket) => Seen::Unconfirmed(ticket),
                DeviceEvent::Fault { scope, .. } => match scope {
                    FaultScope::Ticket(ticket) => Seen::Ticket(ticket),
                    FaultScope::Batch(batch) => Seen::Batch(batch.to_vec()),
                    FaultScope::Owner => Seen::Owner,
                },
            })
        };
        let mut device: Box<dyn Backend> = Box::new(Probe::new());
        for ticket in 1..=4 {
            let submitted = device.submit(Prepared(0), 0, &[7; 2], None, true, &mut sink);
            assert_eq!(submitted, Ok(Submitted(ticket)));
        }
        let mut kept = [0; 2];
        let waited = device.wait(Submitted(1), Some(&mut kept), &mut sink);
        assert_eq!(waited, Ok(()));
        assert_eq!(kept, [1; 2]);
        let waited = device.wait(Submitted(4), None, &mut sink);
        assert_eq!(waited, Err(SettlementFailure::Failed));
        assert_eq!(
            device.finish(&mut sink),
            Err(SettlementFailure::Quarantined)
        );
        assert_eq!(
            seen,
            [
                Seen::Issued(Submitted(1)),
                Seen::Issued(Submitted(2)),
                Seen::Issued(Submitted(3)),
                Seen::Issued(Submitted(4)),
                Seen::Batch(vec![Submitted(2), Submitted(4)]),
                Seen::Owner,
            ]
        );
    }
}

mod notation {
    use crate::*;

    fn real(value: f64) -> String {
        Datum::Real(value).notation()
    }

    #[test]
    fn reals_keep_the_session_precision_and_exponent_thresholds() {
        assert_eq!(real(256.0), "256.0");
        assert_eq!(real(12.566370964050293), "12.5664");
        assert_eq!(real(0.1 + 0.2), "0.3");
        assert_eq!(real(-0.0), "-0.0");
        assert_eq!(real(1.5e-7), "1.5e-7");
        assert_eq!(real(0.0001), "0.0001");
        assert_eq!(real(0.00001), "1e-5");
        assert_eq!(real(123456.7), "123456.7");
        assert_eq!(real(1000000.0), "1e6");
        assert_eq!(real(123456789.0), "1.23457e8");
        assert_eq!(real(f64::NAN), "nan");
        assert_eq!(real(f64::NEG_INFINITY), "-inf");
    }

    #[test]
    fn a_range_is_written_as_source_writes_it() {
        let range = |form, lower, upper| RangeValue { form, lower, upper };
        assert_eq!(range(AxisKind::Closed, Some(0), Some(8)).notation(), "0..8");
        assert_eq!(
            range(AxisKind::Periodic, Some(0), Some(8)).notation(),
            "..0..8"
        );
        assert_eq!(range(AxisKind::OpenAbove, Some(2), None).notation(), "2..");
        assert_eq!(
            range(AxisKind::Closed, Some(0), Some(1 << 31)).notation(),
            "0..=2147483647"
        );
    }

    #[test]
    fn a_statement_names_the_value_its_kind_and_its_content() {
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let fiber = Content::Fiber {
            components: names(&["a", "b", "c", "d"]),
            values: vec![256.0, 128.0, 64.0, 32.0]
                .into_iter()
                .map(Datum::Real)
                .collect(),
        };
        assert_eq!(
            fiber.statement("main", "(a: Real, b: Real, c: Real, d: Real)"),
            "main: (a: Real, b: Real, c: Real, d: Real) = (a: 256.0, b: 128.0, c: 64.0, d: 32.0)"
        );
        let mixed = Content::Struct(vec![
            (
                "x".into(),
                Content::Present(Box::new(Content::Scalar(Datum::Bool(true)))),
            ),
            (
                "y".into(),
                Content::Tuple(vec![Content::Absent, Content::String("a\"b\n".into())]),
            ),
        ]);
        assert_eq!(
            mixed.notation(),
            "{x: present(true), y: [absent, \"a\\\"b\\n\"]}"
        );
        let axes = vec![RangeValue {
            form: AxisKind::Closed,
            lower: Some(0),
            upper: Some(2),
        }];
        assert_eq!(
            Content::ArraySummary(axes.clone()).statement("u", "Array<Real, 1>"),
            "u: Array<Real, 1>  (domain [0..2])"
        );
        let array = Content::Array {
            domain: axes,
            components: names(&["0"]),
            sites: vec![vec![Datum::Real(0.5)], vec![Datum::Real(1.0)]],
        };
        assert_eq!(array.notation(), "domain [0..2]\n0.5\n1.0");
    }

    #[test]
    fn a_single_component_keeps_its_name_in_a_fiber() {
        let components = vec!["a".into()];
        let values = vec![Datum::Int(1)];
        assert_eq!(Content::site_notation(&components, &values), "1");
        let fiber = Content::Fiber { components, values };
        for label in ["a\nb", "a\rb"] {
            assert_eq!(
                fiber.statement(label, "(a: Int)"),
                "result: (a: Int) = (a: 1)"
            );
        }
    }

    #[test]
    fn quoted_strings_escape_json_controls_and_preserve_other_unicode() {
        let text = "\"\\/\x08\x0c\n\r\t\0\x1f\x7f\u{85}λ";
        assert_eq!(
            Content::String(text.into()).notation(),
            "\"\\\"\\\\/\\b\\f\\n\\r\\t\\u0000\\u001f\x7f\u{85}λ\""
        );
    }
}
