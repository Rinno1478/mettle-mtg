//! Mana abilities (CR 605). A mana ability runs as an effect task, its cost
//! first (J12, the old engine's `activate_mana`, `mana.rs:665-694`): no
//! stack (CR 605.3b), and the cost's mana is paid by a nested `PayMana`
//! (CR 601.2h). Only the {T}-only ones are payment sources (decided 7).

use mettle_types::{Color, Colors};
use smallvec::{SmallVec, smallvec};

use crate::card::effect::{DynMana, Eff};
use crate::card::{AbilityRef, AbilitySlot, EngineAbility, ManaAbilityDef, ManaBag, ManaType};
use crate::chars::Chars;
use crate::engine::Task;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::{EffectCtx, EffectTask};
use crate::procs::priority::Refusal;
use crate::state::{GameObject, ZoneId};

/// One bag of one mana of each of `colors`, in W U B R G order.
fn one_each(colors: Colors) -> SmallVec<[ManaBag; 5]> {
    colors
        .iter()
        .map(|c| {
            let mut bag = [0; 6];
            bag[ManaType::of_color(c).index()] = 1;
            bag
        })
        .collect()
}

impl Game {
    /// Every distinct outcome of one activation of `m`, an ability of
    /// `source` controlled by `p`, the old engine's `mana_ability_bags`:
    /// precomputed, or, when it is dynamic (S5, decided 6 of plan E4g),
    /// what it would add now, sorted and without repeats. Labels, payment
    /// sources and what a payment may fix all read it.
    pub(crate) fn mana_ability_bags(
        &self,
        m: &ManaAbilityDef,
        source: ObjectId,
        p: PlayerId,
    ) -> SmallVec<[ManaBag; 1]> {
        if !m.is_dynamic() {
            return m.bags.clone();
        }
        let Some(ability) = self.chars(source).map(|c| c.ability(m.slot)) else {
            return SmallVec::new();
        };
        // The old engine's context: nothing chosen, nothing remembered by
        // a resolution, no X.
        let ctx = EffectCtx::new(source, p, ability);
        let mut bags = SmallVec::new();
        self.effect_bags(&m.effect, &ctx, &mut bags);
        bags.sort_unstable();
        bags.dedup();
        bags
    }

    /// The mana `e` would add now (the old engine's `mana_effect_bags`): an
    /// "if" adds what the branch its condition picks now adds (CR 106.7),
    /// and a sequence what its steps add.
    fn effect_bags(&self, e: &Eff, ctx: &EffectCtx, out: &mut SmallVec<[ManaBag; 1]>) {
        match e {
            Eff::AddMana { bags, .. } => out.extend_from_slice(bags),
            Eff::AddManaDynamic { spec, .. } => out.extend(self.dynamic_bags(ctx, spec)),
            Eff::Seq(steps) => {
                for step in steps {
                    self.effect_bags(step, ctx, out);
                }
            }
            Eff::If {
                cond,
                then,
                otherwise,
            } => {
                if self.condition(ctx, cond) {
                    self.effect_bags(then, ctx, out);
                } else if let Some(o) = otherwise {
                    self.effect_bags(o, ctx, out);
                }
            }
            _ => {}
        }
    }

    /// S5, decided 6 of plan E4g: the outcomes of `spec` for the ability of
    /// `ctx` now, the one place they are worked out (the old engine's
    /// `dynamic_mana_bags`): distinct bags in W U B R G order; none if it
    /// adds no mana.
    pub(crate) fn dynamic_bags(&self, ctx: &EffectCtx, spec: &DynMana) -> SmallVec<[ManaBag; 5]> {
        match spec {
            // CR 903.4f: none with no commander or a colorless identity.
            DynMana::CommanderIdentity => one_each(
                self.commander_identity(ctx.controller)
                    .unwrap_or(Colors::COLORLESS),
            ),
            DynMana::OpponentLandColors => one_each(self.opponent_land_colors(ctx.controller)),
            // The old engine's `u8` amount and saturating product.
            DynMana::Times { per, times } => {
                let n = u8::try_from(self.amount(ctx, times)).unwrap_or(u8::MAX);
                let bag = per.map(|k| k.saturating_mul(n));
                if bag.iter().all(|k| *k == 0) {
                    SmallVec::new()
                } else {
                    smallvec![bag]
                }
            }
            // CR 607.2a: what the linked ability remembered; a card that
            // left exile is a new object (CR 400.7) and has no color here.
            DynMana::ColorOf(r) => one_each(
                self.object_refs(ctx, r)
                    .iter()
                    .filter_map(|id| self.chars(*id))
                    .fold(Colors::COLORLESS, |all, c| all.union(c.colors())),
            ),
            // CR 702.26b: the battlefield's list has no phased-out permanent.
            DynMana::ColorsAmong(f) => one_each(
                self.state()
                    .zone(ZoneId::Battlefield)
                    .iter()
                    .filter(|id| self.matches(f, **id, ctx.controller, Some(ctx)))
                    .filter_map(|id| self.chars(*id))
                    .fold(Colors::COLORLESS, |all, c| all.union(c.colors())),
            ),
        }
    }

    /// CR 106.7, decided 6 of plan E4g: the colors of the mana the lands of
    /// `p`'s opponents still in the game could produce: what each of their
    /// mana abilities would add now (`mana_ability_bags`), tapped or not,
    /// whatever its cost. An ability that adds this kind of mana is passed
    /// over: such abilities define no type of mana for each other. Colorless
    /// mana is no color.
    pub(crate) fn opponent_land_colors(&self, p: PlayerId) -> Colors {
        let mut out = Colors::COLORLESS;
        for &id in self.state().zone(ZoneId::Battlefield) {
            let Some(controller) = self.state().object(id).map(GameObject::controller) else {
                continue;
            };
            if controller == p || !self.in_game(controller) {
                continue;
            }
            let Some(c) = self.chars(id).filter(Chars::is_land) else {
                continue;
            };
            for m in c.mana_abilities() {
                if m.effect.adds_opponent_land_colors() {
                    continue;
                }
                for bag in self.mana_ability_bags(m, id, controller) {
                    for color in Color::ALL {
                        if bag[ManaType::of_color(color).index()] > 0 {
                            out.insert(color);
                        }
                    }
                }
            }
        }
        out
    }

    /// J12, the old engine's `can_activate_mana`: why `source`'s mana ability
    /// `ability` can't be activated by its controller now, if it can't: the
    /// object has no such ability, a static ability stops it (CR 101.2), its
    /// condition is false (CR 602.5, CR 602.1b; decided 5 of plan E4g), or
    /// it is not where the ability works or its cost can't be paid (CR
    /// 118.3, CR 119.4 for life, CR 602.2b through CR 601.2h for the rest).
    /// The timing of a sorcery and "once each turn" are not looked at, as in
    /// the old engine.
    pub(crate) fn mana_refusal(&self, source: ObjectId, ability: AbilityRef) -> Option<Refusal> {
        let (Some(c), Some(o)) = (self.chars(source), self.state().object(source)) else {
            return Some(Refusal::CannotActivate);
        };
        let Some(m) = c.mana_ability(ability) else {
            return Some(Refusal::CannotActivate);
        };
        // CR 101.2: no exception for mana abilities (decided 12); only a
        // permanent's are stopped (CR 109.2).
        if let Some(blocker) = self.activation_blocker(o.controller(), source) {
            return Some(Refusal::CantActivate { source: blocker });
        }
        // CR 302.6: a sick creature's {T} ability.
        if m.cost.taps_source() && self.tap_sick(source) {
            return Some(Refusal::SummoningSick);
        }
        let controller = o.controller();
        let ctx = EffectCtx::new(source, controller, ability);
        // CR 602.5, CR 602.1b: "activate only if" (Mox Opal's metalcraft).
        if m.condition
            .as_ref()
            .is_some_and(|c| !self.condition(&ctx, c))
        {
            return Some(Refusal::ConditionFalse);
        }
        // CR 113.6b, 113.6m: it works from the battlefield, where a phased-out
        // permanent doesn't count (CR 702.26b), or from its controller's
        // hand (decided 3 of plan E4g).
        let payable = self.works_from_here(controller, source, m.zone)
            && self.can_pay_in(&ctx, controller, &m.cost);
        (!payable).then_some(Refusal::CannotPay)
    }

    /// CR 605.3b: activates `source`'s mana ability `ability`: its cost, then
    /// its effect, as one effect task and no stack item. `forced`: the
    /// outcome a payment fixed, which must be one of the ability's outcomes
    /// (otherwise nothing happens); `None` lets the controller choose among
    /// them (CR 106.4). The cost's frames go on top of the effect's. Pushes a
    /// task, so callers push what follows first.
    pub(crate) fn activate_mana(
        &mut self,
        source: ObjectId,
        ability: AbilityRef,
        forced: Option<ManaBag>,
    ) {
        let Some(controller) = self.state().object(source).map(GameObject::controller) else {
            return;
        };
        let Some(cost) = self
            .chars(source)
            .and_then(|c| c.mana_ability(ability))
            .filter(|m| {
                forced.is_none_or(|b| self.mana_ability_bags(m, source, controller).contains(&b))
            })
            .map(|m| m.cost.clone())
        else {
            return;
        };
        let mut ctx = EffectCtx::new(source, controller, ability);
        ctx.forced_mana = forced;
        let mut task = EffectTask::new(ctx);
        task.push_costs(controller, cost);
        self.push_task(Task::Effect(Box::new(task)));
    }

    /// The mana ability `ability` names, from the pool: it is there whether
    /// or not its source still is (a sacrificed Petal's, CR 113.7a).
    pub(crate) fn mana_ability_def(&self, ability: AbilityRef) -> Option<&ManaAbilityDef> {
        // CR 305.6: one a basic land type gave a land is the pool's.
        if let AbilitySlot::Engine(EngineAbility::BasicLandMana(t)) = ability.slot {
            return Some(self.pool().intrinsic(t));
        }
        self.pool()
            .get(ability.card)
            .faces()
            .get(usize::from(ability.face))?
            .mana_abilities
            .iter()
            .find(|m| m.slot == ability.slot)
    }
}

#[cfg(test)]
mod tests {
    use crate::cost::{CostReq, enumerate_plans, payable};
    use crate::decision::{Action, DecisionKind, ManaStep};
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::procs::priority::Refusal;
    use crate::state::{GameObject, PlayerState, ZoneId};
    use crate::testing::{
        BLAST, MOUNTAIN, MURDER, choose, def_b, e3b, extra, extra_def, main_phase_in, put,
        run_pushed,
    };

    const P1: PlayerId = PlayerId(0);

    fn game() -> Game {
        main_phase_in(e3b(), 2, vec![MURDER; 20])
    }

    /// The first mana ability of `source`, as an action.
    fn mana_action(g: &Game, source: ObjectId) -> Action {
        let c = g.chars(source).unwrap_or_else(|| panic!("no such object"));
        Action::ActivateMana {
            source,
            ability: c.ability(
                c.mana_abilities()
                    .next()
                    .map(|m| m.slot)
                    .unwrap_or_else(|| panic!("no mana ability")),
            ),
        }
    }

    fn pool(g: &Game) -> [u32; 6] {
        g.state().player(P1).map_or([0; 6], |p| p.mana_pool().0)
    }

    fn life(g: &Game) -> i64 {
        g.state().player(P1).map_or(0, PlayerState::life)
    }

    /// Checks that the pending decision asks the same when asked again
    /// (Q55), then applies the option with this label.
    fn answer(g: &mut Game, label: &str) {
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        choose(g, label);
    }

    /// The events logged since `from`.
    fn since(g: &Game, from: usize) -> Vec<Event> {
        g.events()[from..].to_vec()
    }

    fn added(mana: [u8; 6]) -> Event {
        Event::ManaAdded { player: P1, mana }
    }

    #[test] // CR 605.3b, CR 106.4: a fixed outcome must be one the ability makes
    fn activating_with_an_outcome_the_ability_cannot_make_does_nothing() {
        let mut g = main_phase_in(e3b(), 2, vec![MURDER; 20]);
        let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let ability = g
            .chars(m)
            .map(|c| {
                c.ability(
                    c.mana_abilities()
                        .next()
                        .map(|m| m.slot)
                        .unwrap_or_else(|| panic!("no mana ability")),
                )
            })
            .unwrap_or_else(|| panic!("no chars"));
        let (state, events) = (g.state().clone(), g.events().len());
        g.activate_mana(m, ability, Some([0, 0, 0, 0, 1, 0]));
        run_pushed(&mut g);
        assert_eq!((g.state(), g.events().len()), (&state, events));
        g.activate_mana(m, ability, Some([0, 0, 0, 1, 0, 0]));
        run_pushed(&mut g);
        assert!(g.state().object(m).is_some_and(GameObject::tapped));
        assert_eq!(pool(&g), [0, 0, 0, 1, 0, 0]);
    }

    #[test] // CR 605.3a, J12, decided 7: two colorless, and Tomb hurts
    fn rock_and_tomb_are_payment_sources_with_two_colorless() {
        let mut g = game();
        let rock = put(&mut g, def_b("Test Rock"), P1, ZoneId::Battlefield);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BLAST, P1, ZoneId::Hand(P1));
        let sources = g.mana_sources(P1);
        assert_eq!(
            sources.iter().map(|s| s.object).collect::<Vec<_>>(),
            [rock, mountain]
        );
        assert_eq!(sources[0].abilities[0].1.as_slice(), [[0, 0, 0, 0, 0, 2]]);
        // {2}{R}: Rock pays the {2}, Mountain the {R}.
        answer(&mut g, "Cast Test Blast");
        answer(&mut g, "Target P2");
        let Some(DecisionKind::PayMana { plans, .. }) = g.pending().map(|d| d.kind.clone()) else {
            panic!("{:?}", g.pending());
        };
        let tapped: Vec<Vec<ObjectId>> = plans
            .iter()
            .map(|p| p.activations.iter().map(|a| a.0).collect())
            .collect();
        assert_eq!(tapped, [[rock, mountain]]);

        // Test Tomb: its two damage follow the mana it adds.
        let mut g = game();
        let tomb = put(&mut g, def_b("Test Tomb"), P1, ZoneId::Battlefield);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, BLAST, P1, ZoneId::Hand(P1));
        answer(&mut g, "Cast Test Blast");
        answer(&mut g, "Target P2");
        let before = g.events().len();
        answer(&mut g, "Pay with Test Tomb, Test Mountain");
        let colorless = [0, 0, 0, 0, 0, 1];
        let events = since(&g, before);
        let at = |f: &dyn Fn(&Event) -> bool| {
            events
                .iter()
                .position(f)
                .unwrap_or_else(|| panic!("no such event in {events:?}"))
        };
        assert_eq!(
            events[..3],
            [
                Event::Tapped { object: tomb },
                added(colorless),
                added(colorless)
            ]
        );
        let damage = at(&|e| matches!(e, Event::Damage { amount: 2, .. }));
        let lost = at(&|e| {
            *e == Event::LifeLost {
                player: P1,
                amount: 2,
            }
        });
        let red = at(&|e| *e == Event::Tapped { object: mountain });
        assert_eq!((damage, lost, red), (3, 4, 5), "{events:?}");
        assert_eq!(life(&g), 18);
        assert_eq!(pool(&g), [0; 6]);
    }

    #[test] // CR 605.1a, CR 106.4, CR 701.21a, decided 7
    fn petal_is_sacrificed_and_asks_its_color() {
        let mut g = game();
        let petal = put(&mut g, def_b("Test Petal"), P1, ZoneId::Battlefield);
        assert!(g.mana_sources(P1).is_empty(), "decided 7");
        assert!(
            g.option_labels()
                .contains(&"Activate Test Petal for mana".to_owned())
        );
        let before = g.events().len();
        answer(&mut g, "Activate Test Petal for mana");
        let events = since(&g, before);
        assert!(
            matches!(
                events.as_slice(),
                [
                    Event::Tapped { object: t },
                    Event::Sacrificed { object: s },
                    Event::ZoneChange { to: ZoneId::Graveyard(_), .. },
                ] if *t == petal && *s == petal
            ),
            "{events:?}"
        );
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("ChooseMana", P1, "106.4".to_owned())
        );
        assert_eq!(
            g.option_labels(),
            ["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]
        );
        answer(&mut g, "Add {W}");
        assert_eq!(pool(&g), [1, 0, 0, 0, 0, 0]);
        assert_eq!(g.events().last(), Some(&added([1, 0, 0, 0, 0, 0])));
    }

    #[test] // CR 119.4, CR 601.2h, J12
    fn confluence_pays_life_and_signet_pays_mana_first() {
        let mut g = game();
        let confluence = put(&mut g, def_b("Test Confluence"), P1, ZoneId::Battlefield);
        let before = g.events().len();
        answer(&mut g, "Activate Test Confluence for mana");
        assert_eq!(
            since(&g, before),
            [
                Event::Tapped { object: confluence },
                Event::LifeLost {
                    player: P1,
                    amount: 1
                }
            ]
        );
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseMana"));
        assert_eq!(life(&g), 19);
        answer(&mut g, "Add {R}");
        assert_eq!(pool(&g), [0, 0, 0, 1, 0, 0]);

        let mut g = game();
        let signet = put(&mut g, def_b("Test Signet"), P1, ZoneId::Battlefield);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        answer(&mut g, "Activate Test Signet for {W}{U}");
        // The {1} is asked first: nothing is tapped yet.
        let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
        assert_eq!(
            (d.kind.tag(), d.player, d.cr.to_string()),
            ("PayMana", P1, "601.2h".to_owned())
        );
        assert!(
            matches!(&d.kind, DecisionKind::PayMana { spell, .. } if *spell == signet),
            "{d:?}"
        );
        assert_eq!(
            g.option_labels(),
            ["Pay with Test Mountain", "Pay manually"]
        );
        assert!(!g.state().object(signet).is_some_and(GameObject::tapped));
        let before = g.events().len();
        answer(&mut g, "Pay with Test Mountain");
        assert_eq!(
            since(&g, before),
            [
                Event::Tapped { object: mountain },
                added([0, 0, 0, 1, 0, 0]),
                Event::Tapped { object: signet },
                added([1, 0, 0, 0, 0, 0]),
                added([0, 1, 0, 0, 0, 0]),
            ]
        );
        assert_eq!(pool(&g), [1, 1, 0, 0, 0, 0]);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test] // CR 119.4, CR 118.3, CR 605.3a
    fn mana_abilities_with_unpayable_costs_are_not_offered() {
        let mut g = game();
        let confluence = put(&mut g, def_b("Test Confluence"), P1, ZoneId::Battlefield);
        let signet = put(&mut g, def_b("Test Signet"), P1, ZoneId::Battlefield);
        let rock = put(&mut g, def_b("Test Rock"), P1, ZoneId::Battlefield);
        // The Rock pays the Signet's {1}; tapped, it can't, and is not offered.
        let labels = g.option_labels();
        assert!(labels.contains(&"Activate Test Signet for {W}{U}".to_owned()));
        assert!(labels.contains(&"Tap Test Rock for {C}{C}".to_owned()));
        g.state_mut().set_tapped(rock, true);
        g.ask_again();
        let labels = g.option_labels();
        assert!(!labels.contains(&"Tap Test Rock for {C}{C}".to_owned()));
        assert!(!labels.contains(&"Activate Test Signet for {W}{U}".to_owned()));
        assert_eq!(
            g.check_action(P1, &mana_action(&g, signet)),
            [Refusal::CannotPay]
        );
        assert_eq!(
            g.check_action(P1, &mana_action(&g, rock)),
            [Refusal::CannotPay]
        );
        // CR 119.4: with no life, there is none to pay.
        g.state_mut().player_mut(P1).add_life(-20);
        assert_eq!(
            g.check_action(P1, &mana_action(&g, confluence)),
            [Refusal::CannotPay]
        );
    }

    #[test] // J12: only the controller, and only a mana ability the permanent has
    fn a_mana_ability_is_refused_for_the_wrong_player_or_ability() {
        let mut g = game();
        let rock = put(&mut g, def_b("Test Rock"), P1, ZoneId::Battlefield);
        let mountain = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        let Action::ActivateMana { ability, .. } = mana_action(&g, rock) else {
            panic!("not a mana action");
        };
        let p2 = PlayerId(1);
        assert_eq!(
            g.check_action(p2, &mana_action(&g, rock)),
            [Refusal::NoPriority, Refusal::NotYourPermanent]
        );
        let wrong = Action::ActivateMana {
            source: mountain,
            ability,
        };
        assert_eq!(g.check_action(P1, &wrong), [Refusal::CannotActivate]);
    }

    #[test] // Q53, decided 9: a cost can be payable and have no plan
    fn q53_a_payable_cost_can_have_no_plan() {
        let mut g = main_phase_in(extra(), 2, vec![MURDER; 20]);
        let rock = put(&mut g, def_b("Test Rock"), P1, ZoneId::Battlefield);
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 0, 0, 1]);
        let req = CostReq {
            colored: [0; 5],
            colorless: 0,
            generic: 3,
        };
        let pool_now = g.usable_pool(P1, None);
        let sources = g.mana_sources(P1);
        // The floating {C} and the Rock's {C}{C} pay {3} ...
        assert!(payable(&req, &pool_now, &sources));
        // ... but the plans take the pool's mana before the sources', and
        // never the pool's again: none of them is the whole.
        assert!(enumerate_plans(&req, &pool_now, &sources).is_empty());
        // So a spell of {3} offers only "Pay manually", which pays it.
        put(&mut g, extra_def("Test Triple"), P1, ZoneId::Hand(P1));
        answer(&mut g, "Cast Test Triple");
        assert_eq!(g.option_labels(), ["Pay manually"]);
        answer(&mut g, "Pay manually");
        assert_eq!(g.option_labels(), ["Spend {C}", "Tap Test Rock for {C}{C}"]);
        let Some(DecisionKind::ManaStep { steps, .. }) = g.pending().map(|d| d.kind.clone()) else {
            panic!("{:?}", g.pending());
        };
        assert!(matches!(
            steps[1],
            ManaStep::Activate { source, bag: [0, 0, 0, 0, 0, 2], .. } if source == rock
        ));
        answer(&mut g, "Tap Test Rock for {C}{C}");
        assert_eq!(pool(&g), [0, 0, 0, 0, 0, 3]);
        for _ in 0..3 {
            answer(&mut g, "Spend {C}");
        }
        assert_eq!(pool(&g), [0; 6]);
        assert_eq!(g.state().stack().len(), 1);
        assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    }

    #[test] // Q55: every decision a mana ability asks is asked the same again
    fn every_mana_ability_decision_can_be_asked_again() {
        let mut g = game();
        for name in ["Test Petal", "Test Confluence", "Test Signet"] {
            put(&mut g, def_b(name), P1, ZoneId::Battlefield);
        }
        put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        for label in [
            "Activate Test Petal for mana",
            "Add {U}",
            "Activate Test Confluence for mana",
            "Add {G}",
            "Activate Test Signet for {W}{U}",
            "Pay manually",
            "Tap Test Mountain for {R}",
            "Spend {R}",
        ] {
            answer(&mut g, label);
        }
        g.check_rerun().unwrap_or_else(|e| panic!("{e}"));
        g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pool(&g), [1, 2, 0, 0, 1, 0]);
    }

    #[test] // CR 903.4, decided 6 of plan E4g: E4f's identity mana is dynamic mana
    fn the_tower_still_adds_the_identity() {
        use crate::card::effect::{DynMana, Eff};
        use crate::testing::{commander_main, def_cmd};
        let mut g = commander_main([&["Test Partner Red", "Test Partner Blue"], &[]]);
        let tower = put(&mut g, def_cmd("Test Tower"), P1, ZoneId::Battlefield);
        let c = g.chars(tower).unwrap_or_else(|| panic!("no chars"));
        let [m] = c.mana_abilities().collect::<Vec<_>>()[..] else {
            panic!("Test Tower has one mana ability");
        };
        assert_eq!(
            m.effect,
            Eff::AddManaDynamic {
                to: None,
                spec: DynMana::CommanderIdentity
            }
        );
        assert!(m.is_dynamic() && m.bags.is_empty());
        // Sorted, as the old engine's: {R} before {U}.
        assert_eq!(
            g.mana_ability_bags(m, tower, P1).as_slice(),
            [[0, 0, 0, 1, 0, 0], [0, 1, 0, 0, 0, 0]]
        );
        answer(&mut g, "Tap Test Tower for mana");
        assert_eq!(g.option_labels(), ["Add {U}", "Add {R}"]);
        answer(&mut g, "Add {U}");
        assert_eq!(pool(&g), [0, 1, 0, 0, 0, 0]);
    }

    #[test] // CR 302.6, CR 605.3a (K5)
    fn a_sick_mana_creature_is_no_payment_source() {
        use crate::cost::requirement;
        use crate::testing::{BOLT, def_a, e4a, pass_until};
        let mut g = main_phase_in(e4a(), 2, vec![MURDER; 20]);
        let elf = put(&mut g, def_a("Test Elf"), P1, ZoneId::Battlefield);
        let bird = put(&mut g, def_a("Test Prism Bird"), P1, ZoneId::Battlefield);
        let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
        let req = g
            .chars(bolt)
            .and_then(|c| c.cost().map(|s| requirement(s, 0, &[]).0))
            .unwrap_or_else(|| panic!("no cost"));
        let cast = Action::Cast {
            card: bolt,
            face: 0,
        };
        let tap_elf = "Tap Test Elf for {G}".to_owned();
        // This turn: not a payment source in a plan or by hand, and not offered.
        assert!(g.mana_sources(P1).is_empty());
        assert!(g.manual_steps(P1, &req, None, None).is_empty());
        assert!(!g.option_labels().contains(&tap_elf));
        assert_eq!(g.check_action(P1, &cast), [Refusal::CannotPay]);
        assert_eq!(
            g.check_action(P1, &mana_action(&g, elf)),
            [Refusal::SummoningSick]
        );
        assert_eq!(
            g.check_action(P1, &mana_action(&g, bird)),
            [Refusal::SummoningSick]
        );
        // P1's next turn: both are sources, offered, and pay.
        pass_until(&mut g, |g| g.state().turn().number() == 3);
        let sources: Vec<ObjectId> = g.mana_sources(P1).iter().map(|s| s.object).collect();
        assert_eq!(sources, [elf, bird]);
        assert!(!g.manual_steps(P1, &req, None, None).is_empty());
        assert!(g.option_labels().contains(&tap_elf));
        assert!(g.check_action(P1, &cast).is_empty());
        assert!(g.check_action(P1, &mana_action(&g, bird)).is_empty());
    }
}
