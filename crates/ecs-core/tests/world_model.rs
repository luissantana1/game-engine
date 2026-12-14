//! Property test: random operation sequences on `World` must match a trivial
//! model (a map of entity -> components), including across snapshot/restore.

use ecs_core::world::World;
use proptest::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct Pos(i32);

#[derive(Clone, Debug, PartialEq)]
struct Name(String);

#[derive(Clone, Debug, Default, PartialEq)]
struct ModelEntity {
    pos: Option<Pos>,
    name: Option<Name>,
}

/// `None` = despawned.
type Model = Vec<Option<ModelEntity>>;

#[derive(Clone, Debug)]
enum Op {
    Spawn,
    Despawn(usize),
    AddPos(usize, i32),
    AddName(usize, String),
    RemovePos(usize),
    RemoveName(usize),
    MutateName(usize),
    Snapshot,
    Restore,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => Just(Op::Spawn),
        1 => any::<usize>().prop_map(Op::Despawn),
        3 => (any::<usize>(), any::<i32>()).prop_map(|(e, v)| Op::AddPos(e, v)),
        2 => (any::<usize>(), "[a-z]{0,8}").prop_map(|(e, s)| Op::AddName(e, s)),
        1 => any::<usize>().prop_map(Op::RemovePos),
        1 => any::<usize>().prop_map(Op::RemoveName),
        1 => any::<usize>().prop_map(Op::MutateName),
        1 => Just(Op::Snapshot),
        1 => Just(Op::Restore),
    ]
}

fn check(world: &World, model: &Model) {
    for (i, slot) in model.iter().enumerate() {
        let id = i as u64 + 1;
        match slot {
            None => {
                assert!(!world.is_alive(id));
                assert_eq!(world.get::<Pos>(id), None);
                assert_eq!(world.get::<Name>(id), None);
            }
            Some(e) => {
                assert!(world.is_alive(id));
                assert_eq!(world.get::<Pos>(id), e.pos.as_ref());
                assert_eq!(world.get::<Name>(id), e.name.as_ref());
            }
        }
    }
    let mut queried: Vec<_> = world
        .query::<Pos>()
        .map(|(id, p)| (id, p.clone()))
        .collect();
    queried.sort_by_key(|(id, _)| *id);
    let expected: Vec<_> = model
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((i as u64 + 1, e.as_ref()?.pos.clone()?)))
        .collect();
    assert_eq!(queried, expected);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn world_matches_model(ops in proptest::collection::vec(op(), 1..200)) {
        let mut world = World::new();
        let mut model: Model = Vec::new();
        let mut saved: Option<(ecs_core::WorldSnapshot, Model)> = None;

        for op in ops {
            let pick = |n: usize| if model.is_empty() { None } else { Some(n % model.len()) };
            match op {
                Op::Spawn => {
                    let id = world.spawn(());
                    model.push(Some(ModelEntity::default()));
                    prop_assert_eq!(id, model.len() as u64);
                }
                Op::Despawn(n) => if let Some(i) = pick(n) {
                    world.despawn(i as u64 + 1);
                    model[i] = None;
                },
                Op::AddPos(n, v) => if let Some(i) = pick(n) {
                    world.add_component(i as u64 + 1, Pos(v));
                    if let Some(e) = &mut model[i] { e.pos = Some(Pos(v)); }
                },
                Op::AddName(n, s) => if let Some(i) = pick(n) {
                    world.add_component(i as u64 + 1, Name(s.clone()));
                    if let Some(e) = &mut model[i] { e.name = Some(Name(s)); }
                },
                Op::RemovePos(n) => if let Some(i) = pick(n) {
                    world.remove_component::<Pos>(i as u64 + 1);
                    if let Some(e) = &mut model[i] { e.pos = None; }
                },
                Op::RemoveName(n) => if let Some(i) = pick(n) {
                    world.remove_component::<Name>(i as u64 + 1);
                    if let Some(e) = &mut model[i] { e.name = None; }
                },
                Op::MutateName(n) => if let Some(i) = pick(n) {
                    if let Some(name) = world.get_mut::<Name>(i as u64 + 1) {
                        name.0.push_str("-mutated-to-force-reallocation");
                    }
                    if let Some(Some(ModelEntity { name: Some(name), .. })) = model.get_mut(i) {
                        name.0.push_str("-mutated-to-force-reallocation");
                    }
                },
                Op::Snapshot => saved = Some((world.save_snapshot(), model.clone())),
                Op::Restore => if let Some((snap, m)) = &saved {
                    world.restore_snapshot(snap);
                    model = m.clone();
                },
            }
            check(&world, &model);
        }
    }
}
