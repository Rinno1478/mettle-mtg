//! Reading and writing what abilities remember (CR 607.2a, 406.6): within one
//! resolution in [`EffectCtx::remembered`], across resolutions in the state's
//! `Links` (plan E4e, decided 5).

use smallvec::SmallVec;

use crate::game::Game;
use crate::ids::ObjectId;
use crate::procs::effect::EffectCtx;
use crate::state::ZoneId;

impl EffectCtx {
    /// Replaces what this resolution remembers under `name` (CR 607.2a).
    pub(crate) fn set_remembered(&mut self, name: u8, objects: SmallVec<[ObjectId; 2]>) {
        match self.remembered.iter_mut().find(|(n, _)| *n == name) {
            Some((_, held)) => *held = objects,
            None => self.remembered.push((name, objects)),
        }
    }
}

impl Game {
    /// CR 607.2a: the context's list, else the source's link, else none.
    pub(crate) fn remembered(&self, ctx: &EffectCtx, name: u8) -> SmallVec<[ObjectId; 2]> {
        if let Some((_, held)) = ctx.remembered.iter().find(|(n, _)| *n == name) {
            return held.clone();
        }
        self.state()
            .links()
            .get(ctx.source, name)
            .map_or_else(SmallVec::new, SmallVec::from_slice)
    }

    /// CR 607.2a: replaces the context's list, and the source's link if the
    /// source is on the battlefield (decided 5).
    pub(crate) fn remember(
        &mut self,
        ctx: &mut EffectCtx,
        name: u8,
        objects: SmallVec<[ObjectId; 2]>,
    ) {
        if self.on_battlefield(ctx.source) {
            self.state_mut()
                .links_mut()
                .set(ctx.source, name, objects.clone());
        }
        ctx.set_remembered(name, objects);
    }

    /// CR 400.7, 607.2a: drops the links of sources gone from the battlefield
    /// with nothing on the stack and no pending trigger (P8).
    pub(crate) fn prune_links(&mut self) {
        let state = self.state();
        if state.links().is_empty() {
            return;
        }
        // A phased-out source is still in the battlefield zone (CR 702.26d),
        // so its link stays.
        let gone: Vec<ObjectId> = state
            .links()
            .sources()
            .filter(|&s| {
                state.zone_of(s) != Some(ZoneId::Battlefield)
                    && !state.stack().iter().any(|i| i.object() == s)
                    && !state.pending_triggers().iter().any(|t| t.source == s)
            })
            .collect();
        if !gone.is_empty() {
            self.state_mut()
                .links_mut()
                .retain(|l| !gone.contains(&l.source));
        }
    }
}

#[cfg(test)]
mod tests {
    use smallvec::smallvec;

    use crate::card::{AbilityRef, AbilitySlot};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::MoveRequest;
    use crate::procs::effect::EffectCtx;
    use crate::state::ZoneId;
    use crate::testing::{
        BOLT, MOUNTAIN, MURDER, cast, choose, def_e4e, e4e, main_phase_in, pass_until_resolved,
        put, zone_names,
    };

    const P1: PlayerId = PlayerId(0);
    const BF: ZoneId = ZoneId::Battlefield;

    fn imprinted() -> u8 {
        e4e()
            .remember_name("imprinted")
            .unwrap_or_else(|| panic!("nothing remembers \"imprinted\""))
    }

    /// The one Test Scepter on the battlefield.
    fn scepter_on_battlefield(g: &Game) -> ObjectId {
        let card = def_e4e("Test Scepter");
        g.state()
            .zone(BF)
            .iter()
            .copied()
            .find(|id| g.state().object(*id).is_some_and(|o| o.card() == card))
            .unwrap_or_else(|| panic!("no Scepter on the battlefield"))
    }

    /// P1 has `bolts` Test Bolts in hand and casts Test Scepter; its enters
    /// trigger is resolving and asks its "may".
    fn scepter_trigger(bolts: usize) -> Game {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        for _ in 0..bolts {
            put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        }
        put(&mut g, def_e4e("Test Scepter"), P1, ZoneId::Hand(P1));
        for _ in 0..4 {
            put(&mut g, MOUNTAIN, P1, BF);
        }
        cast(&mut g, "Test Scepter", &[]);
        pass_until_resolved(&mut g);
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("Optional", P1, "608.2d".to_owned())
        );
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        g
    }

    fn answer(g: &mut Game, label: &str) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(g, label);
    }

    fn link(g: &Game, source: ObjectId) -> Option<Vec<ObjectId>> {
        g.state()
            .links()
            .get(source, imprinted())
            .map(<[ObjectId]>::to_vec)
    }

    fn exiled_from_hand(g: &Game) -> Vec<ObjectId> {
        g.events()
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    from: ZoneId::Hand(P1),
                    to: ZoneId::Exile,
                    new,
                    ..
                } => Some(*new),
                _ => None,
            })
            .collect()
    }

    #[test] // CR 607.2a, CR 406.6
    fn the_scepter_imprints_an_instant_from_hand() {
        // One card fits: taken unasked.
        let mut g = scepter_trigger(1);
        let scepter = scepter_on_battlefield(&g);
        assert_eq!(link(&g, scepter), None);
        answer(&mut g, "Yes");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt"]);
        assert_eq!(link(&g, scepter), Some(exiled_from_hand(&g)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

        // Two fit: asked, with no "Stop"; only the chosen one is remembered.
        let mut g = scepter_trigger(2);
        let scepter = scepter_on_battlefield(&g);
        answer(&mut g, "Yes");
        let d = g.pending().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.cr.to_string()),
            ("ChooseCard", "608.2d".to_owned())
        );
        assert_eq!(g.option_labels(), ["Exile Test Bolt", "Exile Test Bolt"]);
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(zone_names(&g, ZoneId::Exile), ["Test Bolt"]);
        assert_eq!(link(&g, scepter), Some(exiled_from_hand(&g)));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

        // None fits: nothing to choose, and nothing is remembered.
        let mut g = scepter_trigger(0);
        let scepter = scepter_on_battlefield(&g);
        answer(&mut g, "Yes");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert!(g.state().zone(ZoneId::Exile).is_empty());
        assert_eq!(link(&g, scepter), Some(Vec::new()));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // P8 D1.3: written again, even with nothing, it is replaced
    fn remember_replaces_even_with_nothing() {
        let mut g = main_phase_in(e4e(), 2, vec![MURDER; 20]);
        let card = def_e4e("Test Scepter");
        let source = put(&mut g, card, P1, BF);
        let a = put(&mut g, BOLT, P1, ZoneId::Exile);
        let b = put(&mut g, BOLT, P1, ZoneId::Exile);
        let ability = AbilityRef {
            card,
            face: 0,
            slot: AbilitySlot::Printed(0),
        };
        let mut ctx = EffectCtx::new(source, P1, ability);
        let n = imprinted();
        assert!(g.remembered(&ctx, n).is_empty());
        g.remember(&mut ctx, n, smallvec![a]);
        g.remember(&mut ctx, n, smallvec![b]);
        assert_eq!(g.remembered(&ctx, n).as_slice(), [b]);
        assert_eq!(link(&g, source), Some(vec![b]));
        // A new context reads the link.
        let fresh = EffectCtx::new(source, P1, ability);
        assert_eq!(g.remembered(&fresh, n).as_slice(), [b]);
        g.remember(&mut ctx, n, smallvec![]);
        assert!(g.remembered(&ctx, n).is_empty());
        assert_eq!(link(&g, source), Some(Vec::new()));
        // A source not on the battlefield keeps it in the context only.
        let gone = put(&mut g, card, P1, ZoneId::Graveyard(P1));
        let mut ctx = EffectCtx::new(gone, P1, ability);
        g.remember(&mut ctx, n, smallvec![a]);
        assert_eq!(g.remembered(&ctx, n).as_slice(), [a]);
        assert_eq!(link(&g, gone), None);
    }

    /// The Scepter has imprinted a Bolt and P1 has priority.
    fn imprinted_game() -> (Game, ObjectId) {
        let mut g = scepter_trigger(1);
        let scepter = scepter_on_battlefield(&g);
        answer(&mut g, "Yes");
        (g, scepter)
    }

    /// Activates the Scepter and passes until its "may" is asked.
    fn activate(g: &mut Game) {
        let label = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Activate Test Scepter"))
            .unwrap_or_else(|| panic!("no activation in {:?}", g.option_labels()));
        choose(g, &label);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(g);
        assert_eq!(g.option_labels(), ["No", "Yes"]);
    }

    #[test] // CR 607.2a: the link lasts while something of its source remains
    fn links_are_pruned_when_their_source_is_gone() {
        let (mut g, scepter) = imprinted_game();
        let label = g
            .option_labels()
            .into_iter()
            .find(|l| l.starts_with("Activate Test Scepter"))
            .unwrap_or_else(|| panic!("no activation"));
        choose(&mut g, &label);
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        g.move_object(MoveRequest::new(scepter, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
        g.prune_links();
        assert!(link(&g, scepter).is_some(), "its ability is on the stack");
        pass_until_resolved(&mut g);
        answer(&mut g, "No");
        assert_eq!(link(&g, scepter), None);
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));

        // With no ability of it left, the cleanup step drops the link.
        let (mut g, scepter) = imprinted_game();
        g.move_object(MoveRequest::new(scepter, ZoneId::Graveyard(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
        assert!(link(&g, scepter).is_some());
        crate::testing::pass_until(&mut g, |g| g.state().turn().number() == 2);
        assert_eq!(link(&g, scepter), None);
    }

    #[test] // CR 400.7: a Scepter that left and returned has nothing imprinted
    fn a_returned_scepter_has_nothing_imprinted() {
        let (mut g, scepter) = imprinted_game();
        let in_hand = g
            .move_object(MoveRequest::new(scepter, ZoneId::Hand(P1)))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.move_object(MoveRequest::new(in_hand, BF).controller(P1))
            .moved()
            .unwrap_or_else(|| panic!("no move"));
        g.ask_again();
        // The new Scepter's enters trigger: declined.
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
        pass_until_resolved(&mut g);
        answer(&mut g, "No");
        activate(&mut g);
        answer(&mut g, "Yes");
        // The inner "may" is asked, though there is nothing to copy.
        assert_eq!(g.option_labels(), ["No", "Yes"]);
        answer(&mut g, "Yes");
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
        assert!(g.state().stack().is_empty());
        assert!(
            !g.events()
                .iter()
                .any(|e| matches!(e, Event::CopyCreated { .. }))
        );
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
    }
}
