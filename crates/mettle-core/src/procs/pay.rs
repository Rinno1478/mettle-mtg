//! Paying a mana cost (CR 601.2g, CR 601.2h): the sources a player may tap,
//! paying with a plan, the answer to a payment decision, and the steps of
//! paying by hand. A spell's cost and a cost an effect asks for ("unless",
//! H12) are paid the same way. The meaning of each function is the old
//! engine's (`mana.rs:410-454`, `mana.rs:699-727`, `cast.rs:1409-1453`).

use smallvec::SmallVec;

use crate::card::{AbilityZone, ManaType};
use crate::cost::{CostReq, Source, payable};
use crate::decision::{ManaStep, PaymentPlan};
use crate::engine::{ManualPayTask, Task};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::procs::effect::EffectCtx;
use crate::state::{ManaPool, RestrictedMana, StackItem, ZoneId};

impl Game {
    /// G4: `p`'s untapped permanents with {T}-only mana abilities, battlefield order.
    /// Each ability is named by its [`crate::AbilityRef`], in definition
    /// order; the key is (card definition, damage) (decision 11).
    #[cfg(test)]
    pub(crate) fn mana_sources(&self, p: PlayerId) -> Vec<Source> {
        self.mana_sources_except(p, None)
    }

    /// [`Game::mana_sources`] without `except`: the source whose own {T} or
    /// {Q} is part of the cost being paid can't also pay for it (M:419).
    pub(crate) fn mana_sources_except(&self, p: PlayerId, except: Option<ObjectId>) -> Vec<Source> {
        let mut out = Vec::new();
        for &id in self.state().zone(ZoneId::Battlefield) {
            if Some(id) == except {
                continue;
            }
            let Some(o) = self.state().object(id) else {
                continue;
            };
            // CR 302.6: a creature that is summoning sick can't be tapped for
            // mana (the old engine skips the whole object, K5).
            if o.controller() != p || o.tapped() || self.tap_sick(id) {
                continue;
            }
            // CR 101.2: a source a static ability stops is no payment source.
            if self.activation_blocker(p, id).is_some() {
                continue;
            }
            let Some(c) = self.chars(id) else {
                continue;
            };
            let abilities: SmallVec<[_; 2]> = c
                .mana_abilities()
                .filter(|m| m.tap_only && m.zone == AbilityZone::Battlefield)
                // CR 602.5, CR 602.1b: an ability whose condition is false
                // can't be activated (decided 5 of plan E4g).
                .filter(|m| {
                    m.condition.as_ref().is_none_or(|cond| {
                        self.condition(&EffectCtx::new(id, p, c.ability(m.slot)), cond)
                    })
                })
                .map(|m| (c.ability(m.slot), self.mana_ability_bags(m, id, p)))
                // Mana that makes nothing now can't help pay.
                .filter(|(_, bags)| !bags.is_empty())
                .collect();
            if abilities.is_empty() {
                continue;
            }
            out.push(Source {
                object: id,
                abilities,
                key: (o.card(), o.damage()),
            });
        }
        out
    }

    /// S7, decided 7 of plan E4g: the mana of `p`'s pool that can pay for
    /// `spell` (CR 106.6), the one view every payment and every judge of
    /// one reads: the pool without each restricted unit that can't be spent
    /// on it. `spell` is the spell being cast, or the card whose cast is
    /// judged; an ability's cost and an effect's payment have none, so no
    /// restricted mana pays for them. Empty for a seat that isn't there.
    pub(crate) fn usable_pool(&self, p: PlayerId, spell: Option<ObjectId>) -> ManaPool {
        let Some(player) = self.state().player(p) else {
            return ManaPool::default();
        };
        let mut pool = player.mana_pool();
        for r in player.restricted() {
            if !self.restriction_allows(p, r, spell) {
                let n = &mut pool.0[r.mana.index()];
                *n = n.saturating_sub(1);
            }
        }
        pool
    }

    /// CR 106.6: whether `p`'s restricted unit `r` can pay for `spell`: the
    /// spell matches what its mana ability's mana may be spent on, read
    /// with `p` as "you" (the old engine's `restriction_allows`).
    fn restriction_allows(&self, p: PlayerId, r: &RestrictedMana, spell: Option<ObjectId>) -> bool {
        let Some(spell) = spell else {
            return false;
        };
        self.mana_ability_def(r.ability)
            .and_then(|m| m.restriction.as_ref())
            .is_some_and(|x| self.matches(&x.spells, spell, p, None))
    }

    /// CR 601.2h: `p` spends `spend` from their pool, by [`ManaType`]
    /// index, for `spell` (see [`Game::usable_pool`]). Of each type, the
    /// restricted units that can pay for `spell` go first, in the order
    /// they were added: the old engine's `consume_restricted`, never worse
    /// for the player, though CR 106.6 and CR 601.2h leave the choice to
    /// them (decided 13 of plan E4g). If one of them makes the spell
    /// uncounterable, the spell's item is marked so (CR 101.2).
    pub(crate) fn spend_mana_for(&mut self, p: PlayerId, spend: [u32; 6], spell: Option<ObjectId>) {
        self.state_mut().player_mut(p).spend_mana(spend);
        if self
            .state()
            .player(p)
            .is_none_or(|x| x.restricted().is_empty())
        {
            return;
        }
        let mut uncounterable = false;
        for t in ManaType::ALL {
            let mut left = spend[t.index()];
            let mut i = 0;
            while left > 0 {
                let Some(&r) = self.state().player(p).and_then(|x| x.restricted().get(i)) else {
                    break;
                };
                if r.mana == t && self.restriction_allows(p, &r, spell) {
                    self.state_mut().player_mut(p).remove_restricted(i);
                    uncounterable |= r.uncounterable;
                    left -= 1;
                } else {
                    i += 1;
                }
            }
        }
        // Only the spell being paid for, on top of the stack, is marked: an
        // ability of the same object is not.
        let spell = spell.filter(|s| {
            let top = self.state().stack().last();
            top.is_some_and(|i| i.object() == *s && i.is_spell())
        });
        if uncounterable && let Some(item) = spell.and_then(|s| self.state_mut().stack_item_mut(s))
        {
            item.make_uncounterable();
        }
    }

    /// Pays with the plan (decided 8, J12, the old engine's `execute_plan`):
    /// its sources' mana abilities run in order, then `p` spends from the
    /// pool for `spell` (see [`Game::spend_mana_for`]). Pushes tasks, the
    /// spending first so it comes last, and the activations in reverse so
    /// the first runs first; callers push what follows the payment before.
    pub(crate) fn pay_with_plan(
        &mut self,
        p: PlayerId,
        plan: &PaymentPlan,
        spell: Option<ObjectId>,
    ) {
        self.push_task(Task::SpendMana {
            player: p,
            spend: plan.spend,
            spell,
        });
        for &(source, ability, bag) in plan.activations.iter().rev() {
            self.activate_mana(source, ability, Some(bag));
        }
    }

    /// The answer `option` to a PayMana that asked `pay.payer` to pay
    /// `pay.remaining` for `pay.spell` with `plans` (CR 601.2h): a plan pays
    /// now; the last option, "Pay manually", pushes `pay` to be paid by hand
    /// (CR 601.2g). Casting and effects both answer through here; the caller
    /// has already pushed what comes after the payment.
    pub(crate) fn pay_mana_answer(
        &mut self,
        plans: &[PaymentPlan],
        option: usize,
        pay: ManualPayTask,
    ) {
        match plans.get(option) {
            Some(plan) => {
                let spell = self.paying_for_spell(&pay);
                self.pay_with_plan(pay.payer, plan, spell);
            }
            None => self.push_task(Task::ManualPay(pay)),
        }
    }

    /// The spell a payment is for, whose restricted mana it may spend (CR
    /// 106.6): that of a spell being cast, not of an ability being
    /// activated or of an effect (the old engine's `spell_being_cast`).
    pub(crate) fn paying_for_spell(&self, pay: &ManualPayTask) -> Option<ObjectId> {
        let spell = self
            .state()
            .stack_item(pay.spell)
            .is_some_and(StackItem::is_spell);
        (pay.for_cast && spell).then_some(pay.spell)
    }

    /// Manual steps that keep `remaining` payable (cast.rs:1410-1453): Spend for
    /// each type in the pool `spell` may use, W U B R G C order, then Activate
    /// for each source, ability and outcome.
    pub(crate) fn manual_steps(
        &self,
        p: PlayerId,
        remaining: &CostReq,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Vec<ManaStep> {
        let pool = self.usable_pool(p, spell);
        let sources = self.mana_sources_except(p, except);
        let mut steps = Vec::new();
        for m in ManaType::ALL {
            if pool.get(m) == 0 {
                continue;
            }
            let mut rem = *remaining;
            if !rem.pay_one(m) {
                continue;
            }
            let mut p2 = pool;
            p2.0[m.index()] -= 1;
            if payable(&rem, &p2, &sources) {
                steps.push(ManaStep::Spend(m));
            }
        }
        for (i, s) in sources.iter().enumerate() {
            let rest: Vec<Source> = sources
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, x)| x.clone())
                .collect();
            for (ability, bags) in &s.abilities {
                for bag in bags {
                    let mut p2 = pool;
                    for m in ManaType::ALL {
                        p2.0[m.index()] += u32::from(bag[m.index()]);
                    }
                    if payable(remaining, &p2, &rest) {
                        steps.push(ManaStep::Activate {
                            source: s.object,
                            ability: *ability,
                            bag: *bag,
                        });
                    }
                }
            }
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use crate::card::ManaType;
    use crate::cost::{CostReq, enumerate_plans};
    use crate::decision::ManaStep;
    use crate::events::Event;
    use crate::game::Game;
    use crate::ids::{ObjectId, PlayerId};
    use crate::state::{GameObject, ManaPool, PlayerState, ZoneId};
    use crate::testing::{
        FOREST, MOUNTAIN, MURDER, SWAMP, WALL, WASTES, main_phase, put, run_pushed,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);

    /// What remains of `{1}{B}{B}` (CR 202.1a).
    fn cost_1bb() -> CostReq {
        CostReq {
            colored: [0, 0, 2, 0, 0],
            colorless: 0,
            generic: 1,
        }
    }

    /// The step's label as Task 7 shows it (G10).
    fn names(g: &Game, steps: &[ManaStep]) -> Vec<String> {
        steps
            .iter()
            .map(|s| match *s {
                ManaStep::Spend(m) => format!("Spend {}", m.symbol()),
                ManaStep::Activate { source, bag, .. } => {
                    let name = g.chars(source).map_or("?", |c| c.name());
                    let mana: String = ManaType::ALL
                        .iter()
                        .flat_map(|t| std::iter::repeat_n(t.symbol(), usize::from(bag[t.index()])))
                        .collect();
                    format!("Tap {name} for {mana}")
                }
            })
            .collect()
    }

    #[test] // CR 605.3a
    fn sources_are_untapped_lands_of_the_player_in_battlefield_order() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
        put(&mut g, FOREST, P2, ZoneId::Battlefield);
        put(&mut g, WALL, P1, ZoneId::Battlefield);
        let s = put(&mut g, SWAMP, P1, ZoneId::Battlefield);
        let tapped = put(&mut g, WASTES, P1, ZoneId::Battlefield);
        g.state_mut().set_tapped(tapped, true);
        let objects: Vec<ObjectId> = g.mana_sources(P1).iter().map(|s| s.object).collect();
        assert_eq!(objects, vec![m, s]);
    }

    #[test] // CR 601.2g, CR 601.2h: the sources in order, then the pool
    fn paying_with_a_plan_taps_its_sources_then_spends_from_the_pool() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        let [a, b, c] =
            [SWAMP, SWAMP, MOUNTAIN].map(|card| put(&mut g, card, P1, ZoneId::Battlefield));
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 0, 1, 0]);
        let pool = |g: &Game| g.state().player(P1).map(PlayerState::mana_pool);
        let left = cost_1bb();
        let plans = enumerate_plans(&left, &pool(&g).unwrap_or_default(), &g.mana_sources(P1));
        // The old engine's order: tap all three and keep {G}; or two Swamps and {G}.
        let tapped: Vec<Vec<ObjectId>> = plans
            .iter()
            .map(|p| p.activations.iter().map(|x| x.0).collect())
            .collect();
        assert_eq!(tapped, vec![vec![a, b, c], vec![a, b]]);
        assert_eq!(plans[0].spend, [0, 0, 2, 1, 0, 0]);
        assert_eq!(plans[1].spend, [0, 0, 2, 0, 1, 0]);
        let before = g.events().len();
        g.pay_with_plan(P1, &plans[1], None);
        run_pushed(&mut g);
        assert_eq!(pool(&g), Some(ManaPool::default()));
        let is_tapped = |id| g.state().object(id).is_some_and(GameObject::tapped);
        assert!(is_tapped(a) && is_tapped(b) && !is_tapped(c));
        let black = Event::ManaAdded {
            player: P1,
            mana: [0, 0, 1, 0, 0, 0],
        };
        assert_eq!(
            g.events()[before..],
            [
                Event::Tapped { object: a },
                black.clone(),
                Event::Tapped { object: b },
                black,
            ]
        );
    }

    #[test] // CR 601.2g: only steps that keep the payment completable
    fn manual_steps_keep_the_payment_possible() {
        let mut g = main_phase(2, vec![MURDER; 20]);
        for card in [SWAMP, SWAMP, MOUNTAIN] {
            put(&mut g, card, P1, ZoneId::Battlefield);
        }
        g.state_mut().player_mut(P1).add_mana([0, 0, 0, 0, 1, 0]);
        let mut left = cost_1bb();
        let steps = g.manual_steps(P1, &left, None, None);
        assert_eq!(
            names(&g, &steps),
            [
                "Spend {G}",
                "Tap Test Swamp for {B}",
                "Tap Test Swamp for {B}",
                "Tap Test Mountain for {R}"
            ]
        );
        left.pay_one(ManaType::Green);
        g.state_mut().player_mut(P1).spend_mana([0, 0, 0, 0, 1, 0]);
        assert_eq!(names(&g, &g.manual_steps(P1, &left, None, None)).len(), 3);
        let mountain = g.mana_sources(P1)[2].clone();
        g.activate_mana(mountain.object, mountain.abilities[0].0, None);
        run_pushed(&mut g);
        // {R} can pay neither {B}: no Spend step; the two Swamps remain.
        assert_eq!(
            names(&g, &g.manual_steps(P1, &left, None, None)),
            ["Tap Test Swamp for {B}", "Tap Test Swamp for {B}"]
        );
    }
}
