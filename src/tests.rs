//! Tests for structural validation.

mod decisions {
    use crate::*;
    use std::sync::Arc;

    #[test]
    fn a_step_decision_checks_its_scalar_fixed_writes_and_authored_recovery() {
        let mut program = Program::default();
        let fiber = program.kinds.fiber(Fiber::Int);
        let int = program.kinds.define(Kind::Fiber(fiber));
        let fiber = program.kinds.fiber(Fiber::Bool);
        let boolean = program.kinds.define(Kind::Fiber(fiber));
        let state = StateId(1);
        let param = ParamId(2);
        for (node, label) in [(Node::State(state), "s"), (Node::Param(param), "p")] {
            program.declared.push(Declared {
                node,
                label: label.into(),
                kind: int,
                written: None,
            });
        }
        let text = Arc::new(SourceText {
            name: Some("model.cart".into()),
            text: "ok retry :set p = 1".into(),
        });
        let site = |bytes| WrittenRange {
            source: text.clone(),
            bytes,
        };
        let set = RecoveryCommand {
            location: site(9..19),
            command: RecoveryAction::Set {
                param,
                value: Datum::Int(1),
            },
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
                    action: StepAction::Commit,
                },
                StepArm {
                    variant: "retry".into(),
                    location: site(3..8),
                    action: StepAction::Recover(vec![set]),
                },
            ],
        };
        let update = |decision| Update {
            id: UpdateId(0),
            writes: vec![state],
            decision,
        };
        assert_eq!(update(None).check_decision(&program), Ok(()));
        let checked = |d| update(Some(d)).check_decision(&program);
        assert_eq!(checked(decide.clone()), Ok(()));
        let mut bad = decide.clone();
        bad.expression.kind = boolean;
        assert_eq!(checked(bad), Err(DecisionDefect::Kind));
        let mut bad = decide.clone();
        bad.arms[1].action = StepAction::Commit;
        assert_eq!(checked(bad), Err(DecisionDefect::Arms));
        let mut bad = decide.clone();
        bad.arms[1].variant = "ok".into();
        assert_eq!(checked(bad), Err(DecisionDefect::Variant { arm: 1 }));
        let mut bad = decide.clone();
        bad.arms[0].location = site(3..99);
        assert_eq!(checked(bad), Err(DecisionDefect::Location { arm: 0 }));
        for command in [
            RecoveryAction::Set {
                param,
                value: Datum::Bool(true),
            },
            RecoveryAction::Set {
                param: ParamId(9),
                value: Datum::Int(1),
            },
        ] {
            let mut bad = decide.clone();
            bad.arms[1].action = StepAction::Recover(vec![RecoveryCommand {
                location: site(9..19),
                command,
            }]);
            assert_eq!(
                checked(bad),
                Err(DecisionDefect::Command { arm: 1, command: 0 })
            );
        }
        for writes in [vec![], vec![state, state], vec![StateId(0)]] {
            let mut bad = update(Some(decide.clone()));
            bad.writes = writes;
            assert_eq!(bad.check_decision(&program), Err(DecisionDefect::Writes));
        }
    }
}

mod chunks {
    use crate::*;
    use std::sync::Arc;

    const X: StateId = StateId(0);
    const Y: StateId = StateId(1);
    const P: ParamId = ParamId(0);
    const CHUNK: UpdateId = UpdateId(0);

    fn fiber(kinds: &mut Kinds, fiber: Fiber) -> KindRef {
        let fiber = kinds.fiber(fiber);
        kinds.define(Kind::Fiber(fiber))
    }

    /// A program whose one update writes `x` and `y`, both Int, with a Real
    /// Param `p`. A decided update has the roster `ok | retry`, `ok`
    /// committing. Also its Bool kind, for a predicate.
    fn program(decided: bool) -> (Program, KindRef) {
        let mut program = Program::default();
        let int = fiber(&mut program.kinds, Fiber::Int);
        let real = fiber(&mut program.kinds, Fiber::Real);
        let boolean = fiber(&mut program.kinds, Fiber::Bool);
        for (node, label, kind) in [
            (Node::State(X), "x", int),
            (Node::State(Y), "y", int),
            (Node::Param(P), "p", real),
        ] {
            program.declared.push(Declared {
                node,
                label: label.into(),
                kind,
                written: None,
            });
        }
        let text = Arc::new(SourceText {
            name: None,
            text: "ok retry".into(),
        });
        let site = |bytes| WrittenRange {
            source: text.clone(),
            bytes,
        };
        let decision = decided.then(|| StepDecision {
            expression: Expression {
                node: Node::Derived(DerivedId(9)),
                kind: int,
            },
            arms: vec![
                StepArm {
                    variant: "ok".into(),
                    location: site(0..2),
                    action: StepAction::Commit,
                },
                StepArm {
                    variant: "retry".into(),
                    location: site(3..8),
                    action: StepAction::Recover(Vec::new()),
                },
            ],
        });
        program.updates.push(Update {
            id: CHUNK,
            writes: vec![X, Y],
            decision,
        });
        (program, boolean)
    }

    fn need(element_bytes: u32) -> Need {
        Need {
            memory: Memory::Linear,
            element_bytes,
            align: 4,
            capacity: Capacity(Vec::new()),
        }
    }

    fn slots(slots: &[u32]) -> Vec<Slot> {
        slots.iter().map(|&slot| Slot(slot)).collect()
    }

    /// `step { x <- y, y <- x }` with the whole bounded loop fused into one
    /// invocation. Slots: entry `x` 0 and `y` 1, final `x` 2 and `y` 3,
    /// completion 4, the Param 5.
    fn swap() -> Chunk {
        let mut unit = Unit::default();
        let int = fiber(&mut unit.kinds, Fiber::Int);
        let real = fiber(&mut unit.kinds, Fiber::Real);
        let i32 = unit.layouts.define(Layout::Scalar(Scalar::I32));
        let f32 = unit.layouts.define(Layout::Scalar(Scalar::F32));
        let port = |node, kind, layout, slot| InputPort {
            node,
            kind,
            layout,
            shape: Vec::new(),
            planes: vec![Slot(slot)],
            assumes: Vec::new(),
        };
        unit.inputs = vec![
            port(Node::State(X), int, i32, 0),
            port(Node::State(Y), int, i32, 1),
            port(Node::Param(P), real, f32, 5),
        ];
        unit.storage = vec![
            Storage::Input(need(4)),
            Storage::Input(need(4)),
            Storage::Output(need(4)),
            Storage::Output(need(4)),
            Storage::Output(need(8)),
            Storage::Input(need(4)),
        ];
        unit.stages = vec![Stage {
            entry: "chunk".into(),
            reads: slots(&[0, 1, 5]),
            writes: slots(&[2, 3, 4]),
            ..Stage::default()
        }];
        Chunk {
            unit,
            completion: Slot(4),
            states: vec![
                ChunkState {
                    input: 0,
                    banks: ChunkBanks::Final(slots(&[2])),
                },
                ChunkState {
                    input: 1,
                    banks: ChunkBanks::Final(slots(&[3])),
                },
            ],
        }
    }

    fn request(attempts: u32) -> ChunkRequest {
        ChunkRequest {
            update: CHUNK,
            until: None,
            attempts,
        }
    }

    fn record(count: i32, code: i32) -> [u8; 8] {
        let mut record = [0; 8];
        record[..4].copy_from_slice(&count.to_le_bytes());
        record[4..].copy_from_slice(&code.to_le_bytes());
        record
    }

    fn refused(chunk: Chunk, request: ChunkRequest) -> ChunkRefusal {
        let (program, _) = program(true);
        chunk
            .check(&program, request, Target::Wasm)
            .expect_err("a refused chunk")
    }

    #[test]
    fn a_fused_swap_publishes_each_state_from_its_one_bank() {
        let (program, _) = program(true);
        let chunk = swap().check(&program, request(3), Target::Wasm).unwrap();
        assert_eq!(chunk.target(), Target::Wasm);
        assert_eq!(chunk.completion(), Slot(4));
        let [x, y] = chunk.states() else {
            panic!("two written States");
        };
        // no committed attempt publishes the entry inputs
        assert_eq!(x.banks.selected(0), None);
        assert_eq!(x.banks.selected(3), Some(&[Slot(2)][..]));
        assert_eq!(y.banks.selected(1), Some(&[Slot(3)][..]));
        let entry = Version(10);
        assert_eq!(
            chunk.complete(record(3, -1), entry),
            Ok(Completed {
                completed: 3,
                version: Version(13),
                stop: ChunkStop::Budget,
            })
        );
        // a recovery on the third attempt keeps the two committed before it
        assert_eq!(
            chunk.complete(record(2, 1), entry),
            Ok(Completed {
                completed: 2,
                version: Version(12),
                stop: ChunkStop::Recovery { arm: 1 },
            })
        );
        assert_eq!(
            chunk.complete(record(0, 1), entry).map(|c| c.version),
            Ok(entry)
        );
        for (count, code, defect) in [
            (-1, -1, CompletionDefect::Count),
            (4, -1, CompletionDefect::Count),
            (1, -3, CompletionDefect::Code),
            (i32::MIN, -1, CompletionDefect::Count),
            (2, -1, CompletionDefect::Budget),
            (0, -2, CompletionDefect::Until),
            // the commit arm is no recovery
            (2, 0, CompletionDefect::Recovery),
            // an arm beyond the roster
            (2, 2, CompletionDefect::Recovery),
            // no attempt was left to recover in
            (3, 1, CompletionDefect::Recovery),
        ] {
            assert_eq!(
                chunk.complete(record(count, code), entry),
                Err(defect),
                "({count}, {code})"
            );
        }
    }

    #[test]
    fn a_predicate_stops_a_chunk_on_entry_or_after_any_committed_attempt() {
        let (program, boolean) = program(true);
        let mut asked = request(3);
        asked.until = Some(Expression {
            node: Node::Derived(DerivedId(4)),
            kind: boolean,
        });
        let chunk = swap().check(&program, asked.clone(), Target::Wasm).unwrap();
        for completed in [0, 1, 3] {
            assert_eq!(
                chunk.complete(record(completed as i32, -2), Version(5)),
                Ok(Completed {
                    completed,
                    version: Version(5 + u64::from(completed)),
                    stop: ChunkStop::Until,
                })
            );
        }
        // a predicate true on entry publishes nothing new, at any version
        let last = Version(u64::MAX);
        assert_eq!(
            chunk.complete(record(0, -2), last).map(|c| c.version),
            Ok(last)
        );
        assert_eq!(
            chunk.complete(record(1, -2), last),
            Err(CompletionDefect::Version)
        );
        // the predicate is a scalar Bool, and a node the program declares
        // has the kind the request states
        let int = program.declared[0].kind;
        let mut flag = program.clone();
        flag.declared.push(Declared {
            node: Node::State(StateId(5)),
            label: "done".into(),
            kind: boolean,
            written: None,
        });
        let until = |node, kind| ChunkRequest {
            until: Some(Expression { node, kind }),
            ..asked.clone()
        };
        assert!(swap()
            .check(&flag, until(Node::State(StateId(5)), boolean), Target::Wasm)
            .is_ok());
        for (node, kind) in [
            (Node::Derived(DerivedId(4)), int),
            // an Int State stated as a Bool
            (Node::State(X), boolean),
            // a State the program does not declare
            (Node::State(StateId(6)), boolean),
            (Node::Param(ParamId(3)), boolean),
        ] {
            assert_eq!(
                swap()
                    .check(&flag, until(node, kind), Target::Wasm)
                    .unwrap_err(),
                ChunkRefusal::Defect(ChunkDefect::Until),
                "{node:?}"
            );
        }
    }

    #[test]
    fn alternating_banks_hold_odd_and_even_commits_of_every_state() {
        let mut chunk = swap();
        chunk.unit.storage.push(Storage::Output(need(4)));
        chunk.unit.storage.push(Storage::Output(need(4)));
        chunk.unit.stages[0].writes = slots(&[2, 3, 6, 7, 4]);
        chunk.states[0].banks = ChunkBanks::Alternating([slots(&[2]), slots(&[6])]);
        chunk.states[1].banks = ChunkBanks::Alternating([slots(&[3]), slots(&[7])]);
        let mixed = {
            let mut mixed = chunk.clone();
            mixed.states[1].banks = ChunkBanks::Final(slots(&[3]));
            mixed.unit.storage.pop();
            mixed.unit.stages[0].writes = slots(&[2, 3, 6, 4]);
            mixed
        };
        let (program, _) = program(true);
        let chunk = chunk.check(&program, request(4), Target::Wasm).unwrap();
        let x = &chunk.states()[0].banks;
        assert_eq!(x.selected(0), None);
        assert_eq!(x.selected(1), Some(&[Slot(2)][..]));
        assert_eq!(x.selected(2), Some(&[Slot(6)][..]));
        assert_eq!(x.selected(3), Some(&[Slot(2)][..]));
        assert_eq!(chunk.states()[1].banks.selected(4), Some(&[Slot(7)][..]));
        assert_eq!(
            refused(mixed, request(4)),
            ChunkRefusal::Defect(ChunkDefect::BankForm)
        );
    }

    #[test]
    fn an_unconditional_update_has_no_arm_to_recover_in() {
        let (program, _) = program(false);
        let chunk = swap().check(&program, request(2), Target::Wasm).unwrap();
        assert_eq!(
            chunk.complete(record(2, -1), Version(0)).map(|c| c.stop),
            Ok(ChunkStop::Budget)
        );
        assert_eq!(
            chunk.complete(record(1, 1), Version(0)),
            Err(CompletionDefect::Recovery)
        );
    }

    #[test]
    fn a_request_names_an_update_and_a_count_a_record_holds() {
        let (program, _) = program(true);
        let largest = i32::MAX as u32;
        assert!(swap()
            .check(&program, request(largest), Target::Wasm)
            .is_ok());
        for (asked, defect) in [
            (request(0), ChunkDefect::Attempts),
            (request(largest + 1), ChunkDefect::Attempts),
            (
                ChunkRequest {
                    update: UpdateId(5),
                    ..request(1)
                },
                ChunkDefect::Update,
            ),
        ] {
            assert_eq!(refused(swap(), asked), ChunkRefusal::Defect(defect));
        }
    }

    #[test]
    fn a_malformed_description_is_refused_before_anything_runs() {
        type Change = fn(&mut Chunk);
        let cases: Vec<(Change, ChunkDefect)> = vec![
            (
                |chunk| {
                    let port = &chunk.unit.inputs[0];
                    let output = OutputPort {
                        demand: Demand::Value(Node::State(X)),
                        kind: port.kind,
                        layout: port.layout,
                        shape: Vec::new(),
                        planes: vec![Slot(2)],
                    };
                    chunk.unit.outputs.push(output);
                },
                ChunkDefect::Results,
            ),
            (
                |chunk| chunk.unit.inputs[2].node = Node::Derived(DerivedId(3)),
                ChunkDefect::DerivedInput { input: 2 },
            ),
            (
                |chunk| chunk.unit.inputs[1].node = Node::State(X),
                ChunkDefect::InputRepeated { input: 1 },
            ),
            (
                |chunk| chunk.unit.inputs[2].node = Node::Param(ParamId(7)),
                ChunkDefect::UndeclaredInput { input: 2 },
            ),
            (
                // a read-only Param laid out as the Int the program does
                // not declare it to be
                |chunk| {
                    let int = chunk.unit.inputs[0].kind;
                    let layout = chunk.unit.inputs[0].layout;
                    chunk.unit.inputs[2].kind = int;
                    chunk.unit.inputs[2].layout = layout;
                },
                ChunkDefect::InputKind { input: 2 },
            ),
            (
                // two inputs bound to one slot
                |chunk| chunk.unit.inputs[1].planes = slots(&[0]),
                ChunkDefect::SharedSlot(Slot(0)),
            ),
            (
                |chunk| chunk.states.reverse(),
                ChunkDefect::StateInput { state: 0 },
            ),
            (
                |chunk| {
                    chunk.states.pop();
                },
                ChunkDefect::StateInput { state: 1 },
            ),
            (
                |chunk| chunk.states[1].input = 2,
                ChunkDefect::StateInput { state: 1 },
            ),
            (
                |chunk| chunk.states[0].input = 7,
                ChunkDefect::StateInput { state: 0 },
            ),
            (
                // the input is a Bool, the program's State an Int
                |chunk| {
                    let boolean = fiber(&mut chunk.unit.kinds, Fiber::Bool);
                    chunk.unit.inputs[1].kind = boolean;
                },
                ChunkDefect::InputKind { input: 1 },
            ),
            (
                |chunk| chunk.states[0].banks = ChunkBanks::Final(Vec::new()),
                ChunkDefect::BankPlanes { state: 0 },
            ),
            (
                // an entry input is no bank
                |chunk| chunk.states[0].banks = ChunkBanks::Final(slots(&[0])),
                ChunkDefect::BankSlot {
                    state: 0,
                    slot: Slot(0),
                },
            ),
            (
                |chunk| chunk.unit.storage[3] = Storage::Scratch(need(4)),
                ChunkDefect::BankSlot {
                    state: 1,
                    slot: Slot(3),
                },
            ),
            (
                |chunk| chunk.unit.storage[2] = Storage::Output(need(8)),
                ChunkDefect::BankSlot {
                    state: 0,
                    slot: Slot(2),
                },
            ),
            (
                |chunk| {
                    let mut aligned = need(4);
                    aligned.align = 8;
                    chunk.unit.storage[2] = Storage::Output(aligned);
                },
                ChunkDefect::BankSlot {
                    state: 0,
                    slot: Slot(2),
                },
            ),
            (
                |chunk| chunk.states[1].banks = ChunkBanks::Final(slots(&[2])),
                ChunkDefect::SharedSlot(Slot(2)),
            ),
            (
                // one bank of a State used for both of its banks
                |chunk| {
                    chunk.states[0].banks = ChunkBanks::Alternating([slots(&[2]), slots(&[2])]);
                    chunk.states[1].banks = ChunkBanks::Alternating([slots(&[3]), slots(&[3])]);
                },
                ChunkDefect::SharedSlot(Slot(2)),
            ),
            (
                |chunk| {
                    chunk.unit.storage.push(Storage::Output(need(4)));
                    chunk.unit.stages[0].writes.push(Slot(6));
                },
                ChunkDefect::HiddenResult(Slot(6)),
            ),
            (
                |chunk| chunk.unit.storage.push(Storage::Alias(Slot(0))),
                ChunkDefect::HiddenResult(Slot(6)),
            ),
            (
                |chunk| chunk.unit.storage[4] = Storage::Output(need(4)),
                ChunkDefect::Completion,
            ),
            (|chunk| chunk.completion = Slot(0), ChunkDefect::Completion),
            (
                |chunk| {
                    let mut loose = need(8);
                    loose.align = 2;
                    chunk.unit.storage[4] = Storage::Output(loose);
                },
                ChunkDefect::Completion,
            ),
            (
                // at least four, but not a word boundary
                |chunk| {
                    let mut loose = need(8);
                    loose.align = 10;
                    chunk.unit.storage[4] = Storage::Output(loose);
                },
                ChunkDefect::Completion,
            ),
            (
                |chunk| {
                    let mut two = need(8);
                    two.capacity = Capacity(vec![ShapeEntry::Fixed(ShapeValue::Length(2))]);
                    chunk.unit.storage[4] = Storage::Output(two);
                },
                ChunkDefect::Completion,
            ),
            (|chunk| chunk.completion = Slot(3), ChunkDefect::Completion),
            (
                |chunk| chunk.unit.stages[0].writes = slots(&[2, 4]),
                ChunkDefect::Unwritten(Slot(3)),
            ),
            (
                |chunk| chunk.unit.stages[0].writes = slots(&[2, 3]),
                ChunkDefect::Unwritten(Slot(4)),
            ),
        ];
        for (index, (change, defect)) in cases.into_iter().enumerate() {
            let mut chunk = swap();
            change(&mut chunk);
            assert_eq!(
                refused(chunk, request(3)),
                ChunkRefusal::Defect(defect),
                "case {index}"
            );
        }
        // the update's decision must itself be well formed: an extra or a
        // missing commit arm, or a selector that is not an Int
        for index in 0..3 {
            let (mut program, boolean) = program(true);
            let expected = if let Some(decision) = &mut program.updates[0].decision {
                match index {
                    0 => decision.arms[1].action = StepAction::Commit,
                    1 => decision.arms[0].action = StepAction::Recover(Vec::new()),
                    _ => decision.expression.kind = boolean,
                }
                if index == 2 {
                    DecisionDefect::Kind
                } else {
                    DecisionDefect::Arms
                }
            } else {
                unreachable!("a decided update")
            };
            assert_eq!(
                swap()
                    .check(&program, request(3), Target::Wasm)
                    .unwrap_err(),
                ChunkRefusal::Defect(ChunkDefect::Decision(expected)),
                "decision {index}"
            );
        }
        // an input slot no port binds, read by the stage
        let mut unbound = swap();
        unbound.unit.storage.push(Storage::Input(need(4)));
        unbound.unit.stages[0].reads.push(Slot(6));
        assert_eq!(
            refused(unbound, request(3)),
            ChunkRefusal::Defect(ChunkDefect::UnboundInput(Slot(6)))
        );
        // the unit's own defects come first
        let mut chunk = swap();
        chunk.unit.stages[0].writes.push(Slot(0));
        assert!(matches!(
            refused(chunk, request(3)),
            ChunkRefusal::Unit(Refusal::Defect(_))
        ));
    }

    #[test]
    fn a_description_outside_the_scalar_profile_is_unsupported() {
        let (program, _) = program(true);
        assert_eq!(
            swap()
                .check(&program, request(3), Target::Cuda)
                .unwrap_err(),
            ChunkRefusal::Unsupported(ChunkUnsupported::Target)
        );
        // one owner: Wasm's Linear memory, Metal's Device(0)
        assert_eq!(
            swap()
                .check(&program, request(3), Target::Metal)
                .unwrap_err(),
            ChunkRefusal::Unsupported(ChunkUnsupported::Memory(Slot(0)))
        );
        let mut metal = swap();
        for storage in &mut metal.unit.storage {
            if let Storage::Input(need) | Storage::Output(need) = storage {
                need.memory = Memory::Device(0);
            }
        }
        assert!(metal.check(&program, request(3), Target::Metal).is_ok());
        let mut wide = swap();
        let f64 = wide.unit.layouts.define(Layout::Scalar(Scalar::F64));
        wide.unit.inputs[2].layout = f64;
        wide.unit.storage[5] = Storage::Input(need(8));
        assert_eq!(
            refused(wide, request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Input(2))
        );
        // a scalar input is one element
        let mut counted = swap();
        let mut two = need(4);
        two.capacity = Capacity(vec![ShapeEntry::Fixed(ShapeValue::Length(2))]);
        counted.unit.storage[5] = Storage::Input(two);
        assert_eq!(
            refused(counted, request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Input(2))
        );
        // a scalar input lies on a word boundary, and its bank with it: an
        // input and a bank both aligned to 10 match and are both refused
        let mut both = swap();
        let mut ten = need(4);
        ten.align = 10;
        both.unit.storage[0] = Storage::Input(ten.clone());
        both.unit.storage[2] = Storage::Output(ten);
        assert_eq!(
            refused(both, request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Input(0))
        );
        for align in [2, 6, 10] {
            let mut loose = swap();
            let mut word = need(4);
            word.align = align;
            loose.unit.storage[5] = Storage::Input(word);
            assert_eq!(
                refused(loose, request(3)),
                ChunkRefusal::Unsupported(ChunkUnsupported::Input(2)),
                "align {align}"
            );
        }
        // an empty count is not one element either
        let mut empty = swap();
        let mut none = need(4);
        none.capacity = Capacity(vec![ShapeEntry::Fixed(ShapeValue::Length(0))]);
        empty.unit.storage[5] = Storage::Input(none);
        assert_eq!(
            refused(empty, request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Input(2))
        );
        // A repeated entry's read and write positions must agree.
        let mut split = swap();
        let mut second = split.unit.stages[0].clone();
        split.unit.stages[0].writes = slots(&[2, 3]);
        second.reads = slots(&[0, 1, 5]);
        second.writes = slots(&[4]);
        split.unit.stages.push(second);
        assert_eq!(
            refused(split.clone(), request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Entry(1))
        );
        split.unit.stages[1].entry = "finish".into();
        assert!(split.check(&program, request(3), Target::Wasm).is_ok());
        let mut launched = swap();
        launched.unit.stages[0].extent = Some(ShapeEntry::Fixed(ShapeValue::Length(4)));
        launched.unit.stages[0].writes = slots(&[2, 3, 4]);
        assert_eq!(
            refused(launched, request(3)),
            ChunkRefusal::Unsupported(ChunkUnsupported::Stage(0))
        );
    }

    const DOMAIN: ShapeRef = ShapeRef(0);
    const OTHER_DOMAIN: ShapeRef = ShapeRef(1);
    const ENTRY: Slot = Slot(0);
    const FIRST: Slot = Slot(2);
    const SECOND: Slot = Slot(3);
    const CONTROL: Slot = Slot(4);
    const COMPLETE: Slot = Slot(5);

    fn array_need(domain: ShapeEntry) -> Need {
        Need {
            capacity: Capacity(vec![domain]),
            ..need(4)
        }
    }

    fn array_chunk(domain: ShapeEntry) -> (Program, Chunk) {
        let (mut program, _) = program(true);
        let element = program.kinds.fiber(Fiber::Int);
        let kind = program.kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Closed],
        });
        program.declared[0].kind = kind;
        program.updates[0].writes = vec![X];
        let mut unit = Unit {
            kinds: program.kinds.clone(),
            ..Unit::default()
        };
        let int = unit.layouts.define(Layout::Scalar(Scalar::I32));
        let array = unit.layouts.define(Layout::Array(int));
        let real = unit.layouts.define(Layout::Scalar(Scalar::F32));
        unit.inputs = vec![
            InputPort {
                node: Node::State(X),
                kind,
                layout: array,
                shape: vec![domain.clone()],
                planes: vec![ENTRY],
                assumes: vec![],
            },
            InputPort {
                node: Node::Param(P),
                kind: program.declared[2].kind,
                layout: real,
                shape: vec![],
                planes: slots(&[1]),
                assumes: vec![],
            },
        ];
        let uses = match domain {
            ShapeEntry::Runtime(field) => {
                unit.shape_fields.push(ShapeField::Domain { rank: 1 });
                vec![field]
            }
            ShapeEntry::Fixed(_) => vec![],
        };
        let array = array_need(domain.clone());
        unit.storage = vec![
            Storage::Input(array.clone()),
            Storage::Input(need(4)),
            Storage::Output(array.clone()),
            Storage::Output(array),
            Storage::Scratch(need(12)),
            Storage::Output(need(8)),
        ];
        unit.stages.push(Stage {
            entry: "start".into(),
            writes: vec![CONTROL],
            ..Stage::default()
        });
        for (source, bank) in [(ENTRY, FIRST), (FIRST, SECOND)] {
            unit.stages.extend([
                Stage {
                    entry: "gate".into(),
                    reads: vec![source, CONTROL],
                    writes: vec![CONTROL],
                    uses: uses.clone(),
                    ..Stage::default()
                },
                Stage {
                    entry: "fill".into(),
                    reads: vec![source, Slot(1), CONTROL],
                    writes: vec![bank],
                    uses: uses.clone(),
                    extent: Some(domain.clone()),
                    ..Stage::default()
                },
                Stage {
                    entry: "accept".into(),
                    reads: vec![CONTROL],
                    writes: vec![CONTROL],
                    ..Stage::default()
                },
            ]);
        }
        unit.stages.push(Stage {
            entry: "finish".into(),
            reads: vec![CONTROL],
            writes: vec![COMPLETE],
            ..Stage::default()
        });
        let states = vec![ChunkState {
            input: 0,
            banks: ChunkBanks::Alternating([vec![FIRST], vec![SECOND]]),
        }];
        (
            program,
            Chunk {
                unit,
                completion: COMPLETE,
                states,
            },
        )
    }

    fn two_array_chunk() -> (Program, Chunk) {
        let (mut program, mut chunk) = array_chunk(ShapeEntry::Runtime(DOMAIN));
        let kind = program.declared[0].kind;
        program.declared[1].kind = kind;
        program.updates[0].writes.push(Y);
        let domain = ShapeEntry::Runtime(OTHER_DOMAIN);
        let mut input = chunk.unit.inputs[0].clone();
        input.node = Node::State(Y);
        input.shape = vec![domain.clone()];
        input.planes = slots(&[6]);
        chunk.unit.inputs.push(input);
        chunk.unit.shape_fields.push(ShapeField::Domain { rank: 1 });
        let need = array_need(domain.clone());
        chunk.unit.storage.extend([
            Storage::Input(need.clone()),
            Storage::Output(need.clone()),
            Storage::Output(need),
        ]);
        for (index, source, bank) in [(6, 7, 8), (3, 6, 7)] {
            chunk.unit.stages.insert(
                index,
                Stage {
                    entry: "fill".into(),
                    reads: slots(&[source, 1, 4]),
                    writes: slots(&[bank]),
                    uses: vec![OTHER_DOMAIN],
                    extent: Some(domain.clone()),
                    ..Stage::default()
                },
            );
        }
        chunk.states.push(ChunkState {
            input: 2,
            banks: ChunkBanks::Alternating([slots(&[7]), slots(&[8])]),
        });
        (program, chunk)
    }

    #[test]
    fn array_banks_inherit_held_domains_and_share_compatible_entries() {
        let (program, chunk) = two_array_chunk();
        for target in [Target::Wasm, Target::Metal] {
            let mut chunk = chunk.clone();
            if target == Target::Metal {
                for storage in &mut chunk.unit.storage {
                    match storage {
                        Storage::Input(need) | Storage::Output(need) | Storage::Scratch(need) => {
                            need.memory = Memory::Device(0);
                        }
                        Storage::Alias(_) => unreachable!(),
                    }
                }
            }
            let checked = chunk.check(&program, request(2), target).unwrap();
            let unit = checked.unit();
            assert!(unit.unit().outputs.is_empty() && unit.unit().selected.is_empty());
            assert_eq!(unit.governing(FIRST), [DOMAIN]);
            assert_eq!(unit.governing(SECOND), [DOMAIN]);
            assert_eq!(unit.governing(Slot(7)), [OTHER_DOMAIN]);
            assert_eq!(unit.governing(Slot(8)), [OTHER_DOMAIN]);
            assert_eq!(unit.producer(DOMAIN), Some(Producer::Input(0)));
            assert_eq!(unit.producer(OTHER_DOMAIN), Some(Producer::Input(2)));
            assert_eq!(checked.states()[0].banks.selected(0), None);
            assert_eq!(checked.states()[0].banks.selected(1), Some(&[FIRST][..]));
            assert_eq!(checked.states()[1].banks.selected(2), Some(&[Slot(8)][..]));
            assert_eq!(
                checked.complete(record(1, 1), Version(7)),
                Ok(Completed {
                    completed: 1,
                    version: Version(8),
                    stop: ChunkStop::Recovery { arm: 1 },
                })
            );
        }
    }

    #[test]
    fn an_empty_fixed_array_keeps_its_origin_and_needs_only_one_bank_for_one_attempt() {
        let domain = ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis {
            origin: -17,
            extent: 0,
        }]));
        let (program, mut chunk) = array_chunk(domain.clone());
        chunk.unit.stages.drain(4..7);
        let unsupported = chunk.clone().check(&program, request(2), Target::Wasm);
        assert_eq!(
            unsupported.unwrap_err(),
            ChunkRefusal::Defect(ChunkDefect::Unwritten(SECOND))
        );
        let checked = chunk.check(&program, request(1), Target::Wasm).unwrap();
        assert_eq!(checked.unit().unit().inputs[0].shape, [domain]);
        assert_eq!(checked.states()[0].banks.selected(1), Some(&[FIRST][..]));
    }

    #[test]
    fn a_chunk_refuses_undeclared_or_independently_produced_array_geometry() {
        let (program, chunk) = two_array_chunk();
        let check = |chunk: Chunk| chunk.check(&program, request(2), Target::Wasm).unwrap_err();
        let mut missing = chunk.clone();
        missing.unit.stages[1].uses = vec![OTHER_DOMAIN];
        assert_eq!(
            check(missing),
            ChunkRefusal::Unit(Refusal::Defect(Defect::GoverningShapeUnused {
                stage: 1,
                field: DOMAIN,
            }))
        );
        let mut wrong_extent = chunk.clone();
        wrong_extent.unit.stages[2].uses.push(OTHER_DOMAIN);
        wrong_extent.unit.stages[2].extent = Some(ShapeEntry::Runtime(OTHER_DOMAIN));
        assert_eq!(
            check(wrong_extent),
            ChunkRefusal::Unsupported(ChunkUnsupported::Stage(2))
        );
        let mut wrong_bank = chunk.clone();
        wrong_bank.unit.storage[FIRST.0 as usize] =
            Storage::Output(array_need(ShapeEntry::Runtime(OTHER_DOMAIN)));
        assert_eq!(
            check(wrong_bank),
            ChunkRefusal::Defect(ChunkDefect::BankSlot {
                state: 0,
                slot: FIRST
            })
        );
        let mut wrong_capacity = chunk.clone();
        wrong_capacity.unit.storage[ENTRY.0 as usize] =
            Storage::Input(array_need(ShapeEntry::Runtime(OTHER_DOMAIN)));
        assert_eq!(
            check(wrong_capacity),
            ChunkRefusal::Unsupported(ChunkUnsupported::Input(0))
        );
        let mut shaped_scratch = chunk.clone();
        shaped_scratch.unit.storage[CONTROL.0 as usize] =
            Storage::Scratch(array_need(ShapeEntry::Runtime(DOMAIN)));
        assert_eq!(
            check(shaped_scratch),
            ChunkRefusal::Unsupported(ChunkUnsupported::Shape)
        );
        let mut determined = chunk;
        determined
            .unit
            .shape_fields
            .push(ShapeField::Domain { rank: 1 });
        determined.unit.stages[0].uses = vec![DOMAIN];
        determined.unit.stages[0].determines = vec![ShapeRef(2)];
        assert_eq!(
            check(determined),
            ChunkRefusal::Unsupported(ChunkUnsupported::Stage(0))
        );

        let fixed =
            |origin| ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis { origin, extent: 5 }]));
        let (program, mut moved) = array_chunk(fixed(-2));
        moved.unit.stages[2].extent = Some(fixed(1));
        assert_eq!(
            moved.check(&program, request(2), Target::Wasm).unwrap_err(),
            ChunkRefusal::Unsupported(ChunkUnsupported::Stage(2))
        );
    }

    #[test]
    fn array_stages_keep_old_and_new_storage_separate() {
        let (program, chunk) = array_chunk(ShapeEntry::Runtime(DOMAIN));
        let check = |chunk: Chunk| chunk.check(&program, request(2), Target::Wasm).unwrap_err();
        let mut in_place = chunk.clone();
        in_place.unit.stages[5].writes = vec![FIRST];
        assert_eq!(
            check(in_place),
            ChunkRefusal::Unit(Refusal::Defect(Defect::ReadsWhatItWrites {
                stage: 5,
                slot: FIRST,
            }))
        );
        let mut overlap = chunk.clone();
        overlap.states[0].banks = ChunkBanks::Alternating([vec![FIRST], vec![FIRST]]);
        assert_eq!(
            check(overlap),
            ChunkRefusal::Defect(ChunkDefect::SharedSlot(FIRST))
        );
        let mut early = chunk.clone();
        early.unit.stages[1].reads[0] = SECOND;
        assert_eq!(
            check(early),
            ChunkRefusal::Defect(ChunkDefect::ReadBeforeWrite {
                stage: 1,
                slot: SECOND
            })
        );
        let mut shaped_scalar = chunk;
        shaped_scalar.unit.stages[2].writes.push(COMPLETE);
        assert_eq!(
            check(shaped_scalar),
            ChunkRefusal::Unsupported(ChunkUnsupported::Stage(2))
        );
    }

    #[test]
    fn repeated_entries_rename_slots_and_shapes_without_changing_frame_roles() {
        let (program, chunk) = array_chunk(ShapeEntry::Runtime(DOMAIN));
        let check = |chunk: Chunk| chunk.check(&program, request(2), Target::Wasm).unwrap_err();
        let mut different_words = chunk.clone();
        different_words.unit.storage[1] = Storage::Input(need(8));
        different_words.unit.stages[5].reads.swap(1, 2);
        assert_eq!(
            check(different_words),
            ChunkRefusal::Unsupported(ChunkUnsupported::Entry(5))
        );
        let mut repeated_slot = chunk.clone();
        repeated_slot.unit.storage.push(Storage::Scratch(need(12)));
        repeated_slot.unit.stages[4].writes = slots(&[6]);
        assert_eq!(
            check(repeated_slot),
            ChunkRefusal::Unsupported(ChunkUnsupported::Entry(4))
        );
        let mut repeated_shape = chunk;
        repeated_shape.unit.stages[5].uses = vec![DOMAIN, DOMAIN];
        assert_eq!(
            check(repeated_shape),
            ChunkRefusal::Unsupported(ChunkUnsupported::Entry(5))
        );
        let (program, mut unrelated_word) = two_array_chunk();
        unrelated_word.unit.stages[2].uses.push(OTHER_DOMAIN);
        unrelated_word.unit.stages[3].uses.push(DOMAIN);
        unrelated_word.unit.stages[3].uses.swap(0, 1);
        assert_eq!(
            unrelated_word
                .check(&program, request(2), Target::Wasm)
                .unwrap_err(),
            ChunkRefusal::Unsupported(ChunkUnsupported::Entry(3))
        );
    }

    #[test]
    fn other_array_ranks_topologies_and_leaves_stay_unsupported() {
        for (axes, fiber, scalar) in [
            (vec![AxisKind::Periodic], Fiber::Int, Scalar::I32),
            (vec![AxisKind::Closed; 2], Fiber::Int, Scalar::I32),
            (vec![AxisKind::Closed], Fiber::Real, Scalar::F64),
        ] {
            let (mut program, mut chunk) = array_chunk(ShapeEntry::Runtime(DOMAIN));
            chunk.unit.shape_fields[0] = ShapeField::Domain { rank: axes.len() };
            let element = program.kinds.fiber(fiber);
            let kind = program.kinds.define(Kind::Array { element, axes });
            let leaf = chunk.unit.layouts.define(Layout::Scalar(scalar));
            let layout = chunk.unit.layouts.define(Layout::Array(leaf));
            program.declared[0].kind = kind;
            chunk.unit.kinds = program.kinds.clone();
            chunk.unit.inputs[0].kind = kind;
            chunk.unit.inputs[0].layout = layout;
            if scalar == Scalar::F64 {
                let Storage::Input(need) = &mut chunk.unit.storage[ENTRY.0 as usize] else {
                    unreachable!()
                };
                need.element_bytes = 8;
            }
            assert_eq!(
                chunk.check(&program, request(2), Target::Wasm).unwrap_err(),
                ChunkRefusal::Unsupported(ChunkUnsupported::Input(0))
            );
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
            window: None,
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

    fn by_site(elements: u32) -> WriteOwnership {
        WriteOwnership::BySite {
            elements: elements.try_into().unwrap(),
        }
    }

    /// One input Array and one result Array share a dynamic periodic domain.
    fn window_unit() -> Unit {
        let mut tables = Tables::default();
        let element = tables.kinds.fiber(Fiber::Real);
        let array = tables.kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Periodic],
        });
        let real = tables.layouts.define(Layout::Scalar(Scalar::F64));
        let layout = tables.layouts.define(Layout::Array(real));
        Unit {
            inputs: vec![tables.port(array, layout, vec![at(0)], &[0])],
            outputs: vec![tables.port(array, layout, vec![at(0)], &[1])],
            storage: vec![
                Storage::Input(need(8, vec![at(0)])),
                Storage::Output(need(8, vec![at(0)])),
            ],
            shape_fields: vec![ShapeField::Domain { rank: 1 }],
            stencils: vec![Stencil {
                source: StencilSource::Input(0),
                min_offset: -1,
                max_offset: 1,
                valid_coordinates: None,
            }],
            stages: vec![Stage {
                reads: vec![Slot(0)],
                extent: Some(at(0)),
                window: Some(SlabWindow {
                    reads: vec![Some(StencilRef(0))],
                    writes: vec![by_site(1)],
                }),
                ..stage(&[1], &[0], &[])
            }],
            ..tables.unit()
        }
    }

    fn state_slab_unit(axes: Vec<AxisKind>, fixed: Option<Vec<Axis>>) -> Unit {
        let mut unit = window_unit();
        let rank = axes.len();
        let element = unit.kinds.fiber(Fiber::Real);
        let array = unit.kinds.define(Kind::Array { element, axes });
        unit.inputs[0].node = Node::State(StateId(0));
        unit.inputs[0].kind = array;
        unit.outputs[0].kind = array;
        unit.shape_fields[0] = ShapeField::Domain { rank };
        if let Some(axes) = fixed {
            let domain = ShapeEntry::Fixed(ShapeValue::Domain(axes));
            unit.inputs[0].shape = vec![domain.clone()];
            unit.outputs[0].shape = vec![domain.clone()];
            unit.storage[0] = Storage::Input(need(8, vec![domain.clone()]));
            unit.storage[1] = Storage::Output(need(8, vec![domain.clone()]));
            unit.shape_fields.clear();
            unit.stages[0].uses.clear();
            unit.stages[0].extent = Some(domain);
        }
        unit
    }

    #[test]
    fn dense_state_slabs_keep_the_global_domain_and_the_flat_frame_suffix() {
        let shifted = [
            Axis {
                origin: -4,
                extent: 5,
            },
            Axis {
                origin: 5,
                extent: 3,
            },
            Axis {
                origin: -7,
                extent: 4,
            },
        ];
        let forms = [AxisKind::Closed, AxisKind::Periodic, AxisKind::Closed];
        for rank in 1..=3 {
            let axes = shifted[..rank].to_vec();
            let mut empty = axes.clone();
            empty[rank - 1].extent = 0;
            for geometry in [None, Some(axes.clone()), Some(empty)] {
                let dynamic = geometry.is_none();
                let mut unit = state_slab_unit(forms[..rank].to_vec(), geometry);
                unit.stencils[0].min_offset = -2;
                unit.stencils[0].valid_coordinates = Some(CoordinateBounds { min: -4, max: 0 });
                let checked = unit.check().unwrap();
                let unit = checked.unit();
                let first = if dynamic { 2 + 2 * rank as u32 } else { 2 };
                let frame = unit.stages[0].frame(&unit.shape_fields);
                assert_eq!(frame.slots, [Slot(0), Slot(1)]);
                assert_eq!(frame.words, first + 3);
                assert_eq!(
                    frame.window,
                    Some(WindowFrame {
                        first,
                        count: first + 1,
                        starts: vec![(StencilRef(0), first + 2)],
                    })
                );
            }
        }
    }

    #[test]
    fn published_slab_writes_require_exact_domains() {
        let forms = vec![AxisKind::Periodic; 2];
        let row = Axis {
            origin: -3,
            extent: 7,
        };
        let column = Axis {
            origin: 5,
            extent: 5,
        };
        let unit = state_slab_unit(forms.clone(), Some(vec![row, column]));
        let wrong = Some(Defect::WindowCapacity {
            stage: 0,
            slot: Slot(1),
        });
        for axes in [
            vec![column, row],
            vec![
                row,
                Axis {
                    origin: 6,
                    ..column
                },
            ],
        ] {
            let mut changed = unit.clone();
            changed.stages[0].extent = Some(ShapeEntry::Fixed(ShapeValue::Domain(axes)));
            assert_eq!(changed.check().defect(), wrong);
        }

        let mut dynamic = state_slab_unit(forms, None);
        dynamic.shape_fields.push(ShapeField::Domain { rank: 2 });
        dynamic.stages.insert(0, stage(&[], &[], &[1]));
        dynamic.stages[1].extent = Some(at(1));
        dynamic.stages[1].uses.push(ShapeRef(1));
        dynamic.storage[1] = Storage::Output(need(8, vec![at(1)]));
        assert_eq!(
            dynamic.check().defect(),
            Some(Defect::WindowCapacity {
                stage: 1,
                slot: Slot(1)
            })
        );

        let mut repeated = unit.clone();
        repeated.stages[0].writes.push(Slot(1));
        repeated.stages[0]
            .window
            .as_mut()
            .unwrap()
            .writes
            .push(WriteOwnership::Whole);
        assert_eq!(
            repeated.check().defect(),
            Some(Defect::WindowWriteConflict {
                stage: 0,
                slot: Slot(1)
            })
        );
        let mut oversized = unit;
        oversized.stages[0].window.as_mut().unwrap().writes[0] = by_site(2);
        assert_eq!(oversized.check().defect(), wrong);
    }

    #[test]
    fn higher_rank_compact_reads_require_a_same_rank_state_source() {
        let axis = Axis {
            origin: -2,
            extent: 4,
        };
        let unit = state_slab_unit(
            vec![AxisKind::Periodic, AxisKind::Closed],
            Some(vec![
                axis,
                Axis {
                    origin: 5,
                    extent: 3,
                },
            ]),
        );
        let invalid = Some(Defect::InvalidStencil(StencilRef(0)));
        for node in [Node::Derived(DerivedId(7)), Node::Param(ParamId(0))] {
            let mut source = unit.clone();
            source.inputs[0].node = node;
            assert_eq!(source.clone().check().defect(), invalid);
            source.stencils.clear();
            source.stages[0].window.as_mut().unwrap().reads[0] = None;
            source
                .check()
                .expect("a complete read carries no compact State proof");
        }

        let mut mismatched = unit.clone();
        let element = mismatched.kinds.fiber(Fiber::Real);
        mismatched.inputs[0].kind = mismatched.kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Closed],
        });
        let domain = ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis { extent: 12, ..axis }]));
        mismatched.inputs[0].shape[0] = domain.clone();
        mismatched.storage[0] = Storage::Input(need(8, vec![domain.clone()]));
        assert_eq!(
            mismatched.check().defect(),
            Some(Defect::StencilRead {
                stage: 0,
                slot: Slot(0),
                stencil: StencilRef(0)
            })
        );

        let mut reverse = unit.clone();
        reverse.outputs[0].kind = reverse.kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Closed],
        });
        reverse.outputs[0].shape[0] = domain.clone();
        reverse.stages[0].extent = Some(domain.clone());
        reverse.storage[1] = Storage::Output(need(8, vec![domain]));
        assert_eq!(
            reverse.check().defect(),
            Some(Defect::StencilRead {
                stage: 0,
                slot: Slot(0),
                stencil: StencilRef(0),
            })
        );

        let mut alias = unit.clone();
        alias.storage.push(Storage::Alias(Slot(0)));
        alias.stages[0].reads[0] = Slot(2);
        alias
            .check()
            .expect("an alias still reads the checked State plane");

        let mut shifted_input = unit;
        let domain = ShapeEntry::Fixed(ShapeValue::Domain(vec![
            axis,
            Axis {
                origin: 6,
                extent: 3,
            },
        ]));
        shifted_input.inputs[0].shape[0] = domain.clone();
        shifted_input.storage[0] = Storage::Input(need(8, vec![domain]));
        shifted_input
            .check()
            .expect("the binder can supply a complete input");
    }

    #[test]
    fn an_optional_state_slab_consumes_its_presence_before_reading() {
        let mut unit = state_slab_unit(vec![AxisKind::Closed, AxisKind::Periodic], None);
        unit.inputs[0].kind = unit.kinds.define(Kind::Optional(unit.inputs[0].kind));
        unit.inputs[0].layout = unit.layouts.define(Layout::Optional(unit.inputs[0].layout));
        unit.inputs[0].shape.insert(0, at(1));
        unit.shape_fields.push(ShapeField::Presence);
        assert_eq!(
            unit.clone().check().defect(),
            Some(Defect::GoverningShapeUnused {
                stage: 0,
                field: ShapeRef(1)
            })
        );
        unit.stages[0].uses.push(ShapeRef(1));
        unit.check().unwrap();
    }

    #[test]
    fn slabs_reject_open_compact_axes_empty_rank_and_reversed_certificates() {
        let unit = state_slab_unit(vec![AxisKind::Periodic, AxisKind::Closed], None);
        let invalid = Some(Defect::InvalidStencil(StencilRef(0)));
        let mut open = unit.clone();
        let element = open.kinds.fiber(Fiber::Real);
        open.inputs[0].kind = open.kinds.define(Kind::Array {
            element,
            axes: vec![AxisKind::Periodic, AxisKind::Open],
        });
        assert_eq!(open.check().defect(), invalid);

        let mut scratch = unit.clone();
        scratch.stencils[0].source = StencilSource::Scratch {
            domain: at(0),
            axis: AxisKind::Closed,
        };
        assert_eq!(scratch.check().defect(), invalid);

        let mut reversed_bounds = unit.clone();
        reversed_bounds.stencils[0].valid_coordinates = Some(CoordinateBounds { min: -2, max: -3 });
        assert_eq!(reversed_bounds.check().defect(), invalid);
        let mut reversed_offsets = unit.clone();
        reversed_offsets.stencils[0].min_offset = 2;
        assert_eq!(reversed_offsets.check().defect(), invalid);

        let mut zero_rank = unit;
        zero_rank.stages[0].extent = Some(ShapeEntry::Fixed(ShapeValue::Domain(vec![])));
        assert_eq!(zero_rank.check().defect(), Some(Defect::WindowExtent(0)));
    }

    #[test]
    fn window_frames_preserve_the_prefix_and_share_starts_in_read_order() {
        let frame = |unit: Unit| {
            let checked = unit.check().unwrap();
            let unit = checked.unit();
            unit.stages[0].frame(&unit.shape_fields)
        };
        let mut unit = window_unit();
        let stencil = StencilRef(0);
        let compact = frame(unit.clone());
        assert_eq!(compact.slots, [Slot(0), Slot(1)]);
        assert_eq!(compact.shapes, [(ShapeRef(0), 2)]);
        assert_eq!(compact.words, 7);
        assert_eq!(
            compact.window,
            Some(WindowFrame {
                first: 4,
                count: 5,
                starts: vec![(stencil, 6)]
            })
        );

        // A second product plane and an alias of the first share the same
        // input. Descriptor 1 occurs first, even though its index is larger.
        let real = unit.kinds.fiber(Fiber::Real);
        let int = unit.kinds.fiber(Fiber::Int);
        let product = unit
            .kinds
            .fiber(Fiber::Product(vec![("x".into(), real), ("n".into(), int)]));
        unit.inputs[0].kind = unit.kinds.define(Kind::Array {
            element: product,
            axes: vec![AxisKind::Closed],
        });
        let wide = unit.layouts.define(Layout::Scalar(Scalar::F64));
        let narrow = unit.layouts.define(Layout::Scalar(Scalar::I32));
        let parts = unit
            .layouts
            .define(Layout::Group(vec![part(wide, 0, 0), part(narrow, 1, 0)]));
        unit.inputs[0].layout = unit.layouts.define(Layout::Array(parts));
        unit.inputs[0].planes.push(Slot(2));
        unit.storage.extend([
            Storage::Input(need(4, vec![at(0)])),
            Storage::Alias(Slot(0)),
        ]);
        unit.stencils.push(Stencil {
            source: StencilSource::Input(0),
            min_offset: -2,
            max_offset: 0,
            valid_coordinates: Some(CoordinateBounds { min: 7, max: 7 }),
        });
        unit.stages[0].reads = vec![Slot(0), Slot(3), Slot(2)];
        let first = StencilRef(1);
        unit.stages[0].window.as_mut().unwrap().reads =
            vec![Some(first), Some(stencil), Some(first)];
        let shared = frame(unit.clone());
        assert_eq!(shared.words, 10);
        assert_eq!(
            shared.window,
            Some(WindowFrame {
                first: 6,
                count: 7,
                starts: vec![(first, 8), (stencil, 9)]
            })
        );
        unit.stages[0].window.as_mut().unwrap().reads[1] = None;
        assert_eq!(frame(unit.clone()).words, 9);
        unit.stages[0].window.as_mut().unwrap().reads.fill(None);
        assert_eq!(
            frame(unit.clone()).window,
            Some(WindowFrame {
                first: 6,
                count: 7,
                starts: vec![]
            })
        );
        unit.stages[0].window = None;
        let whole = frame(unit);
        assert_eq!(whole.slots, shared.slots);
        assert_eq!(whole.shapes, shared.shapes);
        assert_eq!(whole.words, 6);
        assert_eq!(whole.window, None);
        assert!(Unit::default().stencils.is_empty());
        assert!(Stage::default().window.is_none());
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
    fn cuda_kernels_take_frames_by_value_where_their_stage_cannot_write_them() {
        let frame = |words| Frame {
            slots: Vec::new(),
            shapes: Vec::new(),
            window: None,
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
    fn unrepresentable_shape_words_and_window_suffixes_are_refused() {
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
        unit.clone().check().expect("the legacy prefix fits");
        unit.stages[1].window = Some(SlabWindow {
            reads: vec![],
            writes: vec![],
        });
        assert_eq!(unit.check().defect(), Some(Defect::FrameTooLarge(1)));
    }

    #[test]
    fn window_stencils_require_matching_port_plane_domain_and_entry() {
        let refused = |change: fn(&mut Unit), defect| {
            let mut unit = window_unit();
            change(&mut unit);
            assert_eq!(unit.check().defect(), Some(defect));
        };
        let stencil = StencilRef(0);
        refused(
            |u| u.stencils[0].min_offset = 2,
            Defect::InvalidStencil(stencil),
        );
        refused(
            |u| u.stencils[0].source = StencilSource::Input(1),
            Defect::InvalidStencil(stencil),
        );
        refused(
            |u| u.stencils[0].valid_coordinates = Some(CoordinateBounds { min: 1, max: 0 }),
            Defect::InvalidStencil(stencil),
        );
        let read = Defect::StencilRead {
            stage: 0,
            slot: Slot(0),
            stencil: StencilRef(0),
        };
        refused(|u| u.stencils.clear(), read);
        refused(
            |u| {
                u.storage.push(Storage::Input(need(8, vec![at(0)])));
                let mut other = u.inputs[0].clone();
                other.planes = vec![Slot(2)];
                u.inputs.push(other);
                u.stencils[0].source = StencilSource::Input(1);
            },
            read,
        );
        refused(
            |u| u.stages[0].window.as_mut().unwrap().reads.clear(),
            Defect::WindowArity(0),
        );
        refused(
            |u| u.stages[0].window.as_mut().unwrap().writes.clear(),
            Defect::WindowArity(0),
        );
        refused(
            |u| u.stages[0].extent = Some(ShapeEntry::Fixed(ShapeValue::Length(7))),
            Defect::WindowExtent(0),
        );
        refused(|u| u.stages[0].extent = None, Defect::WindowExtent(0));
        refused(
            |u| {
                u.shape_fields.push(ShapeField::Length);
                u.stages[0].determines.push(ShapeRef(1));
            },
            Defect::WindowExtent(0),
        );

        refused(
            |u| {
                let element = u.kinds.fiber(Fiber::Real);
                u.inputs[0].kind = u.kinds.define(Kind::Array {
                    element,
                    axes: vec![AxisKind::Open],
                });
            },
            Defect::InvalidStencil(stencil),
        );
        refused(
            |u| {
                let real = u.kinds.fiber(Fiber::Real);
                u.inputs[0].kind = u.kinds.define(Kind::Fiber(real));
                u.inputs[0].layout = u.layouts.define(Layout::Scalar(Scalar::F64));
                u.inputs[0].shape.clear();
            },
            Defect::InvalidStencil(stencil),
        );
        refused(
            |u| {
                u.shape_fields.push(ShapeField::Domain { rank: 1 });
                u.inputs[0].shape = vec![at(1)];
                u.storage[0] = Storage::Input(need(8, vec![at(1)]));
                u.stages.insert(0, stage(&[], &[], &[0]));
            },
            Defect::GoverningShapeUnused {
                stage: 1,
                field: ShapeRef(1),
            },
        );
    }

    /// Two scratch planes share a seven-site domain. The result adds a site
    /// at the end while keeping the same nonzero origin.
    fn scratch_window_unit(source: ShapeEntry) -> Unit {
        let mut tables = Tables::default();
        let (kind, layout) = tables.reals();
        let output = ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis {
            origin: 10,
            extent: 8,
        }]));
        let (shape_fields, uses) = if matches!(source, ShapeEntry::Runtime(_)) {
            (vec![ShapeField::Domain { rank: 1 }], vec![0])
        } else {
            (vec![], vec![])
        };
        Unit {
            outputs: vec![tables.port(kind, layout, vec![output.clone()], &[2])],
            storage: vec![
                Storage::Scratch(need(4, vec![source.clone()])),
                Storage::Scratch(need(8, vec![source.clone()])),
                Storage::Output(need(8, vec![output.clone()])),
            ],
            shape_fields,
            stencils: vec![Stencil {
                source: StencilSource::Scratch {
                    domain: source.clone(),
                    axis: AxisKind::Closed,
                },
                min_offset: -1,
                max_offset: 0,
                valid_coordinates: Some(CoordinateBounds { min: 10, max: 17 }),
            }],
            stages: vec![
                Stage {
                    entry: "produce".into(),
                    extent: Some(source),
                    window: Some(SlabWindow {
                        reads: vec![],
                        writes: vec![by_site(1), by_site(1)],
                    }),
                    ..stage(&[0, 1], &uses, &[])
                },
                Stage {
                    entry: "consume".into(),
                    reads: vec![Slot(0), Slot(1)],
                    extent: Some(output),
                    window: Some(SlabWindow {
                        reads: vec![Some(StencilRef(0)); 2],
                        writes: vec![by_site(1)],
                    }),
                    ..stage(&[2], &uses, &[])
                },
            ],
            ..tables.unit()
        }
    }

    fn scratch_domain() -> ShapeEntry {
        ShapeEntry::Fixed(ShapeValue::Domain(vec![Axis {
            origin: 10,
            extent: 7,
        }]))
    }

    #[test]
    fn scratch_stencil_planes_share_a_frame_start_across_unequal_extents() {
        let checked = scratch_window_unit(scratch_domain()).check().unwrap();
        let unit = checked.unit();
        let frame = unit.stages[1].frame(&unit.shape_fields);
        assert_eq!(frame.slots, [Slot(0), Slot(1), Slot(2)]);
        assert_eq!(frame.words, 6);
        assert_eq!(
            frame.window,
            Some(WindowFrame {
                first: 3,
                count: 4,
                starts: vec![(StencilRef(0), 5)],
            })
        );
    }

    #[test]
    fn scratch_stencils_require_the_latest_exact_domain_initializer() {
        let read = |stage, slot| {
            Some(Defect::StencilRead {
                stage,
                slot: Slot(slot),
                stencil: StencilRef(0),
            })
        };
        let mut unit = scratch_window_unit(scratch_domain());
        // A valid declaration may leave the other scratch plane unwritten,
        // but a shared certificate must reject that particular read.
        unit.stages[0].writes.pop();
        unit.stages[0].window.as_mut().unwrap().writes.pop();
        assert_eq!(unit.check().defect(), read(1, 1));

        let mut unit = scratch_window_unit(scratch_domain());
        unit.stages.insert(1, stage(&[0], &[], &[]));
        assert_eq!(unit.check().defect(), read(2, 0));

        // With zero sites, one or two elements per site give the same
        // capacity. The write discipline still has to match.
        let mut empty = scratch_window_unit(cells(0));
        empty.clone().check().unwrap();
        empty.stages[0].window.as_mut().unwrap().writes[0] = by_site(2);
        assert_eq!(empty.check().defect(), read(1, 0));

        let mut unit = scratch_window_unit(scratch_domain());
        let mut later = unit.stages[0].clone();
        // Same capacity, different ordinal interpretation.
        later.extent = Some(cells(7));
        unit.stages.insert(1, later);
        assert_eq!(unit.check().defect(), read(2, 0));

        let mut unit = scratch_window_unit(scratch_domain());
        unit.storage[0] = Storage::Scratch(need(4, vec![cells(6)]));
        assert_eq!(
            unit.check().defect(),
            Some(Defect::WindowCapacity {
                stage: 0,
                slot: Slot(0),
            })
        );

        let mut unit = scratch_window_unit(scratch_domain());
        unit.storage[0] = Storage::Output(need(4, vec![scratch_domain()]));
        assert_eq!(unit.check().defect(), read(1, 0));
    }

    #[test]
    fn closed_scratch_stencils_require_rank_one_and_their_dynamic_use() {
        let mut unit = scratch_window_unit(at(0));
        unit.stages.insert(0, stage(&[], &[], &[0]));
        let checked = unit.clone().check().unwrap();
        let frame = checked.unit().stages[2].frame(&unit.shape_fields);
        assert_eq!(frame.shapes, [(ShapeRef(0), 3)]);
        assert_eq!(frame.window.unwrap().starts, [(StencilRef(0), 7)]);

        let mut unavailable = unit.clone();
        unavailable.stages.remove(0);
        assert_eq!(
            unavailable.check().defect(),
            Some(Defect::ShapeNotYetKnown {
                stage: 0,
                field: ShapeRef(0),
            })
        );

        let mut missing_use = unit.clone();
        missing_use.stages[2].uses.clear();
        assert_eq!(
            missing_use.check().defect(),
            Some(Defect::GoverningShapeUnused {
                stage: 2,
                field: ShapeRef(0),
            })
        );

        let mut wrong_domain = unit.clone();
        wrong_domain
            .shape_fields
            .push(ShapeField::Domain { rank: 1 });
        wrong_domain.stages[0].determines.push(ShapeRef(1));
        wrong_domain.stages[2].uses.push(ShapeRef(1));
        wrong_domain.stencils[0].source = StencilSource::Scratch {
            domain: at(1),
            axis: AxisKind::Closed,
        };
        assert_eq!(
            wrong_domain.check().defect(),
            Some(Defect::StencilRead {
                stage: 2,
                slot: Slot(0),
                stencil: StencilRef(0),
            })
        );

        let invalid = Some(Defect::InvalidStencil(StencilRef(0)));
        for (domain, axis) in [
            (at(0), AxisKind::Open),
            (at(1), AxisKind::Closed),
            (ShapeEntry::Fixed(ShapeValue::Length(7)), AxisKind::Closed),
        ] {
            let mut malformed = unit.clone();
            malformed.stencils[0].source = StencilSource::Scratch { domain, axis };
            assert_eq!(malformed.check().defect(), invalid);
        }
        unit.stencils[0].valid_coordinates = Some(CoordinateBounds { min: 17, max: 10 });
        assert_eq!(unit.check().defect(), invalid);
    }

    /// Four private planes share one periodic stencil, all written over
    /// the same domain as the consumer and the bound State.
    fn periodic_scratch_unit(rank: usize, axes: Option<Vec<Axis>>) -> Unit {
        let mut unit = state_slab_unit(vec![AxisKind::Periodic; rank], axes);
        let domain = unit.stages[0].extent.clone().unwrap();
        let planes: Vec<_> = (2..6).map(Slot).collect();
        unit.storage.extend(
            planes
                .iter()
                .map(|_| Storage::Scratch(need(8, vec![domain.clone()]))),
        );
        unit.stencils.push(Stencil {
            source: StencilSource::Scratch {
                domain,
                axis: AxisKind::Periodic,
            },
            min_offset: -1,
            max_offset: 1,
            valid_coordinates: Some(CoordinateBounds { min: -4, max: 0 }),
        });

        let mut producer = unit.stages[0].clone();
        producer.entry = "produce".into();
        producer.writes = planes.clone();
        producer.window.as_mut().unwrap().writes = vec![by_site(1); planes.len()];
        let consumer = &mut unit.stages[0];
        consumer.entry = "consume".into();
        consumer.reads = planes;
        consumer.window.as_mut().unwrap().reads = vec![Some(StencilRef(1)); consumer.reads.len()];
        unit.stages.insert(0, producer);
        unit
    }

    fn scratch_axes() -> Vec<Axis> {
        vec![
            Axis {
                origin: -4,
                extent: 5,
            },
            Axis {
                origin: 7,
                extent: 3,
            },
            Axis {
                origin: 2,
                extent: 9,
            },
        ]
    }

    #[test]
    fn periodic_scratch_shares_a_frame_start_for_each_plane() {
        for rank in 1..=3 {
            let axes = &scratch_axes()[..rank];
            let mut empty = axes.to_vec();
            empty[rank - 1].extent = 0;
            for geometry in [None, Some(axes.to_vec()), Some(empty)] {
                let dynamic = geometry.is_none();
                let checked = periodic_scratch_unit(rank, geometry).check().unwrap();
                let unit = checked.unit();
                let frame = unit.stages[1].frame(&unit.shape_fields);
                assert_eq!(frame.slots, [Slot(2), Slot(3), Slot(4), Slot(5), Slot(1)]);
                let first = 5 + if dynamic { 2 * rank as u32 } else { 0 };
                assert_eq!(frame.words, first + 3);
                assert_eq!(
                    frame.window,
                    Some(WindowFrame {
                        first,
                        count: first + 1,
                        starts: vec![(StencilRef(1), first + 2)],
                    })
                );
            }
        }
    }

    #[test]
    fn periodic_scratch_requires_the_consumers_exact_domain() {
        let read = Some(Defect::StencilRead {
            stage: 1,
            slot: Slot(2),
            stencil: StencilRef(1),
        });
        let mut unequal = scratch_window_unit(scratch_domain());
        let StencilSource::Scratch { axis, .. } = &mut unequal.stencils[0].source else {
            unreachable!("scratch stencil fixture");
        };
        *axis = AxisKind::Periodic;
        assert_eq!(
            unequal.check().defect(),
            Some(Defect::StencilRead {
                stage: 1,
                slot: Slot(0),
                stencil: StencilRef(0)
            })
        );

        let axes = scratch_axes()[..2].to_vec();
        let mut shifted = axes.clone();
        shifted[1].origin += 1;
        let mut reshaped = axes.clone();
        reshaped.swap(0, 1);
        for changed in [shifted, reshaped] {
            let mut unit = periodic_scratch_unit(2, Some(axes.clone()));
            let extent = ShapeEntry::Fixed(ShapeValue::Domain(changed));
            unit.stages[1].extent = Some(extent.clone());
            unit.outputs[0].shape = vec![extent.clone()];
            unit.storage[1] = Storage::Output(need(8, vec![extent]));
            assert_eq!(unit.check().defect(), read);
        }

        let mut unit = periodic_scratch_unit(2, None);
        unit.shape_fields.push(ShapeField::Domain { rank: 2 });
        unit.stages.insert(0, stage(&[], &[], &[1]));
        unit.stages[2].extent = Some(at(1));
        unit.stages[2].uses.push(ShapeRef(1));
        unit.outputs[0].shape = vec![at(1)];
        unit.storage[1] = Storage::Output(need(8, vec![at(1)]));
        assert_eq!(
            unit.check().defect(),
            Some(Defect::StencilRead {
                stage: 2,
                slot: Slot(2),
                stencil: StencilRef(1)
            })
        );
    }

    #[test]
    fn periodic_scratch_checks_each_planes_latest_writer_after_reuse() {
        let axes = scratch_axes()[..2].to_vec();
        let unit = periodic_scratch_unit(2, Some(axes.clone()));
        let read = |stage, slot| {
            Some(Defect::StencilRead {
                stage,
                slot,
                stencil: StencilRef(1),
            })
        };

        let mut missing = unit.clone();
        missing.stages[0].writes.pop();
        missing.stages[0].window.as_mut().unwrap().writes.pop();
        assert_eq!(missing.check().defect(), read(1, Slot(5)));

        let mut reused = unit.clone();
        let mut latest = reused.stages[0].clone();
        latest.entry = "rewrite".into();
        latest.writes.truncate(1);
        latest.window.as_mut().unwrap().writes.truncate(1);
        let mut again = reused.stages[1].clone();
        again.entry = "consume_again".into();
        reused.stages.extend([latest, again]);
        reused.clone().check().unwrap();

        let mut unwindowed = reused.clone();
        unwindowed.stages[2].window = None;
        assert_eq!(unwindowed.check().defect(), read(3, Slot(2)));

        let mut wrong_writer_domain = reused;
        let mut shifted = axes.clone();
        shifted[0].origin += 1;
        wrong_writer_domain.stages[2].extent = Some(ShapeEntry::Fixed(ShapeValue::Domain(shifted)));
        assert_eq!(wrong_writer_domain.check().defect(), read(3, Slot(2)));

        let mut bad_capacity = unit;
        bad_capacity.storage[2] = Storage::Scratch(need(8, vec![cells(14)]));
        assert_eq!(
            bad_capacity.check().defect(),
            Some(Defect::WindowCapacity {
                stage: 0,
                slot: Slot(2)
            })
        );

        let mut empty = axes;
        empty[1].extent = 0;
        let mut wrong_ownership = periodic_scratch_unit(2, Some(empty));
        wrong_ownership.stages[0].window.as_mut().unwrap().writes[0] = by_site(2);
        assert_eq!(wrong_ownership.check().defect(), read(1, Slot(2)));
    }

    #[test]
    fn periodic_scratch_requires_a_finite_domain_and_declared_shape_use() {
        let unit = periodic_scratch_unit(2, None);
        let invalid = Some(Defect::InvalidStencil(StencilRef(1)));
        for (domain, axis) in [
            (at(0), AxisKind::Open),
            (at(0), AxisKind::OpenBelow),
            (at(0), AxisKind::OpenAbove),
            (at(8), AxisKind::Periodic),
            (ShapeEntry::Fixed(ShapeValue::Length(5)), AxisKind::Periodic),
            (
                ShapeEntry::Fixed(ShapeValue::Domain(vec![])),
                AxisKind::Periodic,
            ),
        ] {
            let mut malformed = unit.clone();
            malformed.stencils[1].source = StencilSource::Scratch { domain, axis };
            assert_eq!(malformed.check().defect(), invalid);
        }
        let mut missing_use = unit;
        missing_use.stages[1].uses.clear();
        assert_eq!(missing_use.check().defect(), Some(Defect::ExtentUnused(1)));
    }

    #[test]
    fn optional_stencil_aliases_require_presence_and_existing_shape_assumptions() {
        let mut unit = window_unit();
        unit.inputs[0].kind = unit.kinds.define(Kind::Optional(unit.inputs[0].kind));
        unit.inputs[0].layout = unit.layouts.define(Layout::Optional(unit.inputs[0].layout));
        unit.inputs[0].shape.insert(0, at(1));
        unit.shape_fields.push(ShapeField::Presence);
        let missing = Defect::GoverningShapeUnused {
            stage: 0,
            field: ShapeRef(1),
        };
        assert_eq!(unit.clone().check().defect(), Some(missing));
        unit.stages[0].uses.push(ShapeRef(1));
        unit.clone().check().unwrap();

        unit.storage.push(Storage::Alias(Slot(0)));
        unit.stages[0].reads[0] = Slot(2);
        unit.inputs[0].assumes.push(Assumed {
            field: 1,
            equals: ShapeRef(2),
        });
        unit.shape_fields.push(ShapeField::Domain { rank: 1 });
        unit.stages.push(stage(&[], &[], &[2]));
        let late = Defect::ShapeNotYetKnown {
            stage: 0,
            field: ShapeRef(2),
        };
        assert_eq!(unit.clone().check().defect(), Some(late));
        unit.stages.swap(0, 1);
        unit.check().unwrap();
    }

    #[test]
    fn by_site_capacity_requires_the_right_domain_and_exact_fixed_multiplier() {
        let mut unit = window_unit();
        unit.storage[0] = Storage::Input(need(8, vec![at(0), cells(2)]));
        let wrong = |slot| {
            Some(Defect::WindowCapacity {
                stage: 0,
                slot: Slot(slot),
            })
        };
        assert_eq!(unit.check().defect(), wrong(0));

        let mut unit = window_unit();
        unit.storage
            .push(Storage::Scratch(need(4, vec![cells(2), at(0), cells(3)])));
        unit.stages[0].writes.push(Slot(2));
        unit.stages[0]
            .window
            .as_mut()
            .unwrap()
            .writes
            .push(by_site(6));
        unit.clone().check().unwrap();
        // Both write disciplines are valid together; Whole requires full dispatch.
        unit.stages[0].window.as_mut().unwrap().writes[1] = WriteOwnership::Whole;
        unit.clone().check().unwrap();
        unit.stages[0].window.as_mut().unwrap().writes[1] = by_site(6);
        for factors in [
            vec![at(0), cells(5)],
            vec![at(0), at(0)],
            vec![cells(6)],
            vec![at(0), cells(u64::MAX), cells(2)],
        ] {
            unit.storage[2] = Storage::Scratch(need(4, factors));
            assert_eq!(unit.clone().check().defect(), wrong(2));
        }
        unit.storage[2] = Storage::Scratch(need(4, vec![at(0), cells(6)]));
        unit.stages[0].writes.push(Slot(2));
        unit.stages[0]
            .window
            .as_mut()
            .unwrap()
            .writes
            .push(WriteOwnership::Whole);
        assert_eq!(
            unit.clone().check().defect(),
            Some(Defect::WindowWriteConflict {
                stage: 0,
                slot: Slot(2)
            })
        );
        unit.stages[0].window.as_mut().unwrap().writes[2] = by_site(6);
        unit.clone().check().unwrap();
        // Even when the slot has enough capacity, a published Array has one
        // logical plane element per global site.
        unit.stages[0].window.as_mut().unwrap().writes[0] = by_site(2);
        unit.storage[1] = Storage::Output(need(8, vec![at(0), cells(2)]));
        assert_eq!(unit.check().defect(), wrong(1));

        let mut fixed = window_unit();
        fixed.inputs[0].shape = vec![cells(7)];
        fixed.outputs[0].shape = vec![cells(7)];
        fixed.stages[0].extent = Some(cells(7));
        fixed.stages[0].uses.clear();
        let seven = ShapeEntry::Fixed(ShapeValue::Length(7));
        fixed.storage[0] = Storage::Input(need(8, vec![seven.clone()]));
        fixed.storage[1] = Storage::Output(need(8, vec![seven.clone()]));
        fixed.clone().check().unwrap();
        fixed.outputs[0].shape[0] = cells(8);
        assert_eq!(fixed.check().defect(), wrong(1));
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
