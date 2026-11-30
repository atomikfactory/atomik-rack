//! The graph planner against its pure twin of the plug-in, on arbitrary pairs of graphs: applying
//! the plan to the old graph gives the new one, every edit is one the interface accepts (a parent
//! exists and is active when a child is put under it, children are gone before their parent is
//! destroyed or deactivated, persistent ids stay unique), the order of the edits follows the
//! creation and destruction order, and chains of changes (the undo history) hold.

use atomik_plugin_ara::*;
use proptest::prelude::*;
use std::path::PathBuf;

/// The raw material of a graph: small ranges of ids and variants so that two graphs overlap a
/// lot, and every kind of change (same id with another persistent id, another source, another
/// sequence, a deactivation) happens often.
#[derive(Debug, Clone)]
struct Raw {
    name: u8,
    context: Option<(u8, u8)>,
    sequences: Vec<(u8, u8, i8, bool)>,
    sources: Vec<(u8, u8, u8, u8, u8, u8, bool)>,
    modifications: Vec<(u8, usize, u8, u8, Option<u8>, bool)>,
    regions: Vec<(u8, usize, usize, u8, u8, u8)>,
}

fn raw() -> impl Strategy<Value = Raw> {
    (
        0u8..3,
        proptest::option::of((0u8..2, 0u8..3)),
        proptest::collection::vec((0u8..5, 0u8..2, -2i8..3, any::<bool>()), 0..5),
        proptest::collection::vec(
            (
                0u8..4,
                0u8..2,
                0u8..2,
                0u8..2,
                0u8..3,
                0u8..2,
                any::<bool>(),
            ),
            0..5,
        ),
        proptest::collection::vec(
            (
                0u8..6,
                0usize..8,
                0u8..2,
                0u8..2,
                proptest::option::of(0u8..6),
                any::<bool>(),
            ),
            0..7,
        ),
        proptest::collection::vec((0u8..8, 0usize..8, 0usize..8, 0u8..3, 0u8..3, 0u8..2), 0..9),
    )
        .prop_map(
            |(name, context, sequences, sources, modifications, regions)| Raw {
                name,
                context,
                sequences,
                sources,
                modifications,
                regions,
            },
        )
}

fn build(raw: &Raw) -> GraphSpec {
    let mut g = GraphSpec {
        name: ["", "doc", "other"][usize::from(raw.name)].to_string(),
        ..GraphSpec::default()
    };
    if let Some((name, points)) = raw.context {
        g.context = Some(ContextSpec {
            name: format!("ctx{name}"),
            tempo: (0..points)
                .map(|i| TempoPoint {
                    frame: i64::from(i) * 1000,
                    quarter: f64::from(i) * 2.0,
                })
                .collect(),
            bars: vec![BarPoint {
                quarter: 0.0,
                numerator: 4,
                denominator: 4,
            }],
        });
        for &(id, name, order, colored) in &raw.sequences {
            g.sequences.insert(
                SequenceId(u64::from(id)),
                SequenceSpec {
                    name: format!("seq{name}"),
                    order: i32::from(order),
                    color: colored.then_some([1, 2, 3]),
                },
            );
        }
    }
    for &(id, variant, name, path, frames, channels, dormant) in &raw.sources {
        g.sources.insert(
            SourceId(u64::from(id)),
            SourceSpec {
                persistent: format!("s{id}-{variant}"),
                name: format!("source{name}"),
                path: PathBuf::from(format!("file{path}.wav")),
                frames: 1000 * (u64::from(frames) + 1),
                rate: 48_000,
                channels: u16::from(channels) + 1,
                dormant,
            },
        );
    }
    let source_ids: Vec<SourceId> = g.sources.keys().copied().collect();
    if !source_ids.is_empty() {
        for &(id, pick, variant, name, clone_of, dormant) in &raw.modifications {
            let source = source_ids[pick % source_ids.len()];
            let source_dormant = g.sources[&source].dormant;
            g.modifications.insert(
                ModificationId(u64::from(id)),
                ModificationSpec {
                    source,
                    persistent: format!("m{id}-{variant}"),
                    name: format!("mod{name}"),
                    clone_of: clone_of.map(|c| ModificationId(u64::from(c))),
                    dormant: dormant || source_dormant,
                },
            );
        }
    }
    let active: Vec<ModificationId> = g
        .modifications
        .iter()
        .filter(|(_, m)| !m.dormant)
        .map(|(id, _)| *id)
        .collect();
    let sequences: Vec<SequenceId> = g.sequences.keys().copied().collect();
    if !active.is_empty() && !sequences.is_empty() {
        for &(id, m, q, start, frames, colored) in &raw.regions {
            g.regions.insert(
                RegionId(u64::from(id)),
                RegionSpec {
                    modification: active[m % active.len()],
                    sequence: sequences[q % sequences.len()],
                    mod_start: u64::from(start) * 10,
                    frames: 100 * (u64::from(frames) + 1),
                    play_start: u64::from(start) * 100,
                    name: format!("region{id}"),
                    color: (colored == 1).then_some([9, 8, 7]),
                },
            );
        }
    }
    g
}

fn graph() -> impl Strategy<Value = GraphSpec> {
    raw().prop_map(|r| build(&r))
}

/// Where an edit belongs in the order of a plan.
fn rank(op: &GraphOp) -> u8 {
    match op {
        GraphOp::SetDocument { .. } => 0,
        GraphOp::DropRegion { .. } => 1,
        GraphOp::DropModification {
            keep_for_undo: false,
            ..
        } => 2,
        GraphOp::DropSource {
            keep_for_undo: false,
            ..
        } => 3,
        GraphOp::DropSequence { .. } => 4,
        GraphOp::DropContext => 5,
        GraphOp::PutContext { .. } => 6,
        GraphOp::PutSequence { .. } => 7,
        GraphOp::PutSource { .. } | GraphOp::SourceContentChanged { .. } => 8,
        GraphOp::PutModification { .. } | GraphOp::CloneModification { .. } => 9,
        GraphOp::PutRegion { .. } => 10,
        GraphOp::DropModification {
            keep_for_undo: true,
            ..
        } => 11,
        GraphOp::DropSource {
            keep_for_undo: true,
            ..
        } => 12,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// The graphs the strategy makes are valid ones.
    #[test]
    fn generated_graphs_are_valid(g in graph()) {
        prop_assert_eq!(g.check(), Ok(()));
    }

    /// The plan, applied to the old graph, gives the new one, and the twin of the plug-in
    /// accepts every edit on the way (a parent before its children, children before the
    /// destruction of their parent).
    #[test]
    fn the_plan_turns_the_old_graph_into_the_new_one(a in graph(), b in graph()) {
        let ops = plan(&a, &b);
        let result = apply_ops(&a.without_hints(), &ops);
        prop_assert_eq!(result, Ok(b.without_hints()), "ops: {:?}", ops);
    }

    /// The edits come in the order of creation and destruction: destroy children first, then
    /// create parents first, then put away what only the history holds.
    #[test]
    fn the_edits_follow_the_creation_and_destruction_order(a in graph(), b in graph()) {
        let ranks: Vec<u8> = plan(&a, &b).iter().map(rank).collect();
        prop_assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "ranks: {:?}", ranks);
    }

    /// Nothing changed, nothing sent: the creation hints of the old graph do not matter.
    #[test]
    fn a_graph_against_itself_plans_nothing(a in graph()) {
        prop_assert!(plan(&a, &a).is_empty());
    }

    /// A whole graph is made from nothing and torn down to nothing.
    #[test]
    fn a_graph_is_made_from_nothing_and_destroyed_back_to_nothing(a in graph()) {
        let empty = GraphSpec::default();
        let made = apply_ops(&empty, &plan(&empty, &a)).unwrap();
        prop_assert_eq!(&made, &a.without_hints());
        let gone = apply_ops(&made, &plan_teardown(&made)).unwrap();
        prop_assert_eq!(gone, empty);
    }

    /// A chain of changes, as the undo history makes: each plan starts from what the last one
    /// left.
    #[test]
    fn a_chain_of_changes_holds(a in graph(), b in graph(), c in graph()) {
        let mut held = GraphSpec::default();
        for next in [&a, &b, &c, &a] {
            held = apply_ops(&held, &plan(&held, next)).unwrap();
            prop_assert_eq!(&held, &next.without_hints());
        }
    }

    /// A plan of the planner is accepted whatever the plug-in's table: no edit names an object
    /// that is not there (the twin refuses those, so applying proves it) and nothing is sent
    /// twice for one object in one cycle except a recreation.
    #[test]
    fn no_object_is_put_twice_in_a_plan(a in graph(), b in graph()) {
        let ops = plan(&a, &b);
        let mut puts = Vec::new();
        for op in &ops {
            let key = match op {
                GraphOp::PutSource { id, .. } => Some((1u8, id.0)),
                GraphOp::PutModification { id, .. } | GraphOp::CloneModification { id, .. } => {
                    Some((2, id.0))
                }
                GraphOp::PutRegion { id, .. } => Some((3, id.0)),
                GraphOp::PutSequence { id, .. } => Some((4, id.0)),
                _ => None,
            };
            if let Some(key) = key {
                prop_assert!(!puts.contains(&key), "{key:?} twice in {ops:?}");
                puts.push(key);
            }
        }
    }
}
