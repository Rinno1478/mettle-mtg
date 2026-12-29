//! KD-26 to KD-29, the known differences plan E4g found ([`super::KNOWN`]
//! lists them with the others).

use mettle_types::PlayerId;

use super::{CONTROL_COMMANDER, KnownDifference, MOON, extra_places, extras};
use crate::run::{Divergence, DivergenceKind, Input};
use crate::snapshot::{
    ActionSnapshot, DecisionDetail, DecisionSnapshot, ObjRef, PermanentSummary, PlanSnapshot,
    PublicSummary, StackSummary, StepSnapshot,
};

/// The E4h pool's and the real cards' permanents with a mana ability that
/// adds one mana of any color a land an opponent controls could produce (CR
/// 106.7), the only mana ability each prints, so the first of a permanent's
/// mana abilities (a land type can add another after it, CR 305.6); a test
/// checks the list against the pools and `cards/defs`.
pub const OPPONENT_LAND_COLOR_SOURCES: &[&str] =
    &["Test Orchard", "Exotic Orchard", "Fellwar Stone"];

/// The E4h pool's and the real cards' lands whose mana ability picks the
/// mana it adds by a condition (plan E4g, decided 6): {C}, or one mana of any
/// color while the land has a luck counter (CR 122.1); a test checks the
/// list against the pools and `cards/defs`.
pub const CONDITIONAL_MANA_LANDS: &[&str] = &["Test Caverns", "Gemstone Caverns"];

/// The name of the counter that makes a [`CONDITIONAL_MANA_LANDS`] land add
/// a color.
const LUCK: &str = "luck";

/// The one-mana bags of each color, W U B R G (CR 105.1), in the order both
/// engines offer them.
const ONE_OF_EACH_COLOR: [[u8; 6]; 5] = [
    [1, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0],
    [0, 0, 0, 1, 0, 0],
    [0, 0, 0, 0, 1, 0],
];

/// The colors' symbols, W U B R G (CR 105.1), in the order of
/// [`ONE_OF_EACH_COLOR`].
const COLOR_SYMBOLS: [char; 5] = ['W', 'U', 'B', 'R', 'G'];

/// KD-26. The mana a land could produce is what its abilities would produce
/// if they resolved now (CR 106.7), so a Test Caverns or Gemstone Caverns
/// with no luck counter could produce only {C}, and gives no color to a Test
/// Orchard, Exotic Orchard or Fellwar Stone of an opponent's. The old engine
/// counts every mana a conditional mana ability could add, both of its
/// branches: for it such a land gives all five colors (plan E4g, decided 6
/// and 13; S6).
///
/// Recognised only as that, in a decision divergence between states that
/// are the same: the decisions have the same id and asker; the player asked
/// controls a permanent of [`OPPONENT_LAND_COLOR_SOURCES`]; an opponent of
/// theirs still in the game controls a [`CONDITIONAL_MANA_LANDS`] land with
/// no luck counter, and none controls one with a luck counter (mettle-core
/// would count every color too); no Test Moon makes those lands Mountains
/// without their own abilities (CR 305.7). In the first three forms the
/// decisions have the same kind and rule, and the old engine's options are
/// mettle-core's, in order, with extras the colors could explain:
/// - `ChooseMana` for such a permanent of the player's: the old engine
///   offers the five colors, mettle-core two or more of them (it adds a
///   single outcome without asking, so one would be its own error);
/// - priority: an extra option casts a card the player holds or activates
///   an ability of one (CR 601.2h): a card in their hand, or a commander of
///   theirs in the command zone (CR 903.8; ruling R-6b-1); or activates an
///   ability of a permanent the player controls, of that name at that place
///   in the battlefield (CR 602.2; ruling R-6b of plan E4h: Najeela's
///   {W}{U}{B}{R}{G} ability with a Fellwar Stone, seen in the
///   e4g-real-smoke suite); whose mana cost has a colored mana symbol (CR
///   202.2, [`Divergence::old_colored_costs`]),
///   or any mana cost when such a permanent of the player's that the player
///   can tap `for mana` in both engines adds no mana in mettle-core
///   ([`Divergence::new_dry_readers`]; plan E4g, Task 8a), as the old engine
///   has it add one mana more; and which is no [`CONTROL_COMMANDER`] card
///   (ruling R-6b-3); or the option that taps such a permanent of the
///   player's for its first mana ability is labelled `for mana` by the old
///   engine and `for` one color by mettle-core; and the player can tap such
///   a permanent so in both engines (the old label `for mana`);
/// - `PayMana`: an extra plan activates the first mana ability of such a
///   permanent of the player's for one mana of a color, and spends that mana
///   alone.
///
/// The fourth form (ruling R-6b-1): the player tapped such a permanent of
/// theirs for its first mana ability at priority (the option labelled `for
/// mana` in both engines). The old engine asks which of the five colors to
/// add (CR 106.4); for mettle-core no opponent's land could produce a color,
/// so the ability added no mana (CR 106.7) and the player has priority again
/// (CR 117.3c). Checked: the state then and now differ only in that
/// permanent being tapped, both engines' states now are the same (no mana
/// was added), and mettle-core's options are the ones before but that
/// permanent's mana abilities. Had mettle-core been able to add one color, it
/// would have labelled the option `for` that color, and the engines would
/// have parted one decision earlier (the priority form), so that case cannot
/// come here.
///
/// The fifth form (ruling R-7a): a `PayMana` of the same kind, rule, spell
/// and last option ("Pay manually") in which both engines list the most
/// plans they offer (the old engine's `MAX_PLANS`, 32, which mettle-core's
/// equals; CR 601.2h). Both stop their search at that cap and then sort what
/// they found, so a color only the old engine's reader adds changes which
/// plans make the list, not its length ([`capped_with_fewer_colors`]). Each
/// plan only the old engine lists activates the first mana ability of such a
/// permanent of the player's for one mana of a color that no plan of
/// mettle-core's gets from that ability, and may also tap other sources or
/// take mana from the pool. Each plan only mettle-core lists is made of
/// activations the old engine's plans make too, each of another permanent
/// (CR 107.5), and pays the cost: as much mana in all as every old plan, and
/// of each type no more than the player's pool and its activations give (CR
/// 601.2h, 118.3). The cost's colored symbols are not matched against it, as
/// the summaries do not show the cost. The plans both list come in the same
/// order, and each label is its plan's.
///
/// This form and the sixth must take plans only mettle-core lists that spend
/// less of a type than every old plan does. A floor of each type (no less
/// than every old plan spends of it, standing for the cost's colored symbols
/// as the cost is locked in before it is paid, CR 601.2f; M7b-3) was tried
/// in plan E4g's final fix wave, in both, and dropped: it refused 7
/// divergences of real cards that they explain, 1 in the e4g-real gate and 6
/// in e4f-real, all payments in which the old plans spend more of some type
/// than a plan only mettle-core lists. In e4g-real's `p4-real-greedy` game
/// 32, a {4} payment for Grim Monolith's ability, each old plan taps a Mana
/// Vault or a Grim Monolith and spends {C}, which the generic cost does not
/// need, while plans only mettle-core lists tap Mountains and an Exotic
/// Orchard.
///
/// The sixth form (plan E4g, Task 8a) is a `PayMana` of the same kind, rule,
/// spell and last option that the steps of paying by hand tell apart
/// ([`Divergence::old_manual_steps`], [`Divergence::new_manual_steps`]): the
/// old engine's are mettle-core's with extras, in order. Each extra taps such
/// a permanent of the player's for its first mana ability for one mana of a
/// color, or, with the old engine's list below the cap (so it lists every
/// plan), taps another source in a way that only those colors complete: some
/// old plan makes it, and every old plan that does also makes one of those
/// activations; or (seen in the E4h gates, plan E4h Task 9) taps another
/// permanent for one mana of a color other than the one bag mettle-core's
/// steps tap it for, which one of those colors makes, and every old plan
/// that makes it, if any, also makes one of those activations: mettle-core
/// needs that permanent's mana to complete the payment, the old engine can
/// take the reader's instead. Each plan only the old engine lists makes one of those
/// activations; plans only mettle-core lists come only with the old list at
/// the cap ([`paid_with_more_colors`]). Every such plan pays the cost from its
/// engine's steps as in the fifth form, the plans both list come in the same
/// order, and each label is its plan's.
///
/// The seventh form (plan E4g, Task 8a): a `ManaStep` of the same kind, rule
/// and spell. Paying by hand, a player may take any step that leaves the cost
/// payable (CR 601.2g, 601.2h), so the old engine offers to tap such a
/// permanent of the player's for colors that mettle-core's does not add even
/// when every plan agrees. The old engine's steps are mettle-core's with
/// extras, in order, each of which taps such a permanent for its first mana
/// ability for one mana of a color, labelled as that step.
///
/// The other shapes the same cause could give were not seen and stay
/// unexplained (it fails closed): a step by hand that only the reader's colors
/// make payable at a later step or with a list at the cap, a spend from the
/// pool among the extra steps, and the fourth form after an activation during
/// a payment, or with mettle-core adding mana or asking anything but priority.
/// A KD-25 extra (a [`CONTROL_COMMANDER`] card) together with a KD-26 one
/// stays unexplained too, as do extras whose mana cost needs no color while
/// the player's reader adds mana in mettle-core.
///
/// Two limits are known (ruling R-6b-3). The colors an extra's cost needs
/// are not matched against the colors the old engine adds: the summaries do
/// not show which colors the opponents' other lands could produce, so any
/// colored cost is taken, and another old-engine difference that adds such
/// an option in exactly this state would be taken for KD-26. For the same
/// reason the fifth form does not check that the colors only the old
/// engine's plans get from the reader are ones only a conditional land's
/// other branch gives (ruling R-7a). And two commanders of one name in the
/// command zone are told apart only by place and ownership: the place must
/// hold that name and the player must own a commander of that name, not
/// necessarily the card at that place.
///
/// Two more were left open by the final review of plan E4g (M8a-1, M8a-2).
/// An extra whose mana cost needs no color (M6b-7) is not checked to be
/// payable only with the one mana the dry reader adds in the old engine. And
/// the sixth and seventh forms do not check that the reader's extra colors
/// are ones mettle-core's reader cannot add: the summaries do not show its
/// colors, so a step mettle-core left out for a color its reader does add
/// would be taken for KD-26.
pub const KD_26: KnownDifference = KnownDifference {
    id: "KD-26",
    cr: "106.7",
    summary: "old engine counts both branches of an opponent's conditional mana land as colors it could produce",
    matches: kd_26,
};

/// The state both engines are in, and each one's decision, of a decision
/// divergence between states that are the same, with the same id and asker:
/// where KD-26 to KD-28 start.
fn same_state_and_asker(
    d: &Divergence,
) -> Option<(&PublicSummary, &DecisionSnapshot, &DecisionSnapshot)> {
    let (Some(old), Some(new), Some(o), Some(n)) = (
        &d.old_summary,
        &d.new_summary,
        &d.old_decision,
        &d.new_decision,
    ) else {
        return None;
    };
    (d.kind == DivergenceKind::Decision
        && old == new
        && (o.id, o.player, o.decider) == (n.id, n.player, n.decider))
        .then_some((old, o, n))
}

fn kd_26(d: &Divergence) -> bool {
    let Some((old, o, n)) = same_state_and_asker(d) else {
        return false;
    };
    if !opponent_counts_both_branches(old, o.player) {
        return false;
    }
    let same_ask = (&o.tag, &o.cr) == (&n.tag, &n.cr);
    // A permanent of the player's that reads its opponents' lands, at `at`.
    let reader = |at: &ObjRef| {
        at.zone == "Battlefield"
            && OPPONENT_LAND_COLOR_SOURCES.contains(&at.name.as_str())
            && old
                .battlefield
                .get(at.index)
                .is_some_and(|p| p.name == at.name && p.controller == o.player)
    };
    let held = |at: &ObjRef| holds(old, o.player, at);
    // A permanent of the player's whose ability the old engine offers to
    // activate (ruling R-6b of plan E4h).
    let controlled = |at: &ObjRef| {
        at.zone == "Battlefield"
            && old
                .battlefield
                .get(at.index)
                .is_some_and(|p| p.name == at.name && p.controller == o.player)
    };
    match (&o.detail, &n.detail) {
        (
            DecisionDetail::ChooseMana {
                source,
                options: more,
            },
            DecisionDetail::ChooseMana {
                source: same,
                options: fewer,
            },
        ) => {
            // mettle-core asks only between two outcomes or more: one it
            // adds without asking (CR 106.4; M6b-1).
            same_ask
                && source == same
                && reader(source)
                && *more == ONE_OF_EACH_COLOR
                && fewer.len() >= 2
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| extras(&more, &fewer).is_some())
        }
        (
            DecisionDetail::Priority { actions: more },
            DecisionDetail::Priority { actions: fewer },
        ) => {
            same_ask
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| {
                        // A reader that adds no mana in mettle-core (CR
                        // 106.7) is one more mana in the old engine.
                        let dry = |at: &ObjRef| {
                            at.zone == "Battlefield" && d.new_dry_readers.contains(&at.index)
                        };
                        more_colors_at_priority(
                            &reader,
                            &held,
                            &controlled,
                            &dry,
                            &d.old_colored_costs,
                            &more,
                            &fewer,
                        )
                    })
        }
        (DecisionDetail::ChooseMana { source, options }, DecisionDetail::Priority { actions }) => {
            (o.tag.as_str(), o.cr.as_str()) == ("ChooseMana", "106.4")
                && reader(source)
                && *options == ONE_OF_EACH_COLOR
                && o.labels == COLOR_SYMBOLS.map(|c| format!("Add {{{c}}}"))
                && added_nothing(d, old, n, source, actions)
        }
        (
            DecisionDetail::PayMana { spell, plans: more },
            DecisionDetail::PayMana {
                spell: same,
                plans: fewer,
            },
        ) => {
            // Every plan has a label, then comes "Pay manually".
            let (Some((last, ours)), Some((same_last, theirs))) =
                (o.labels.split_last(), n.labels.split_last())
            else {
                return false;
            };
            let one_color = |(label, plan): &&(&String, &PlanSnapshot)| {
                let [(source, 0, bag)] = plan.activations.as_slice() else {
                    return false;
                };
                reader(source)
                    && ONE_OF_EACH_COLOR.contains(bag)
                    && plan.spend == bag.map(u32::from)
                    && **label == format!("Pay with {}", source.name)
            };
            same_ask
                && spell == same
                && last == same_last
                && labelled(ours, more)
                    .zip(labelled(theirs, fewer))
                    .is_some_and(|(more, fewer)| {
                        extras(&more, &fewer).is_some_and(|x| x.iter().all(one_color))
                            || old.players.get(usize::from(o.player)).is_some_and(|p| {
                                capped_with_fewer_colors(&reader, p.mana_pool, &more, &fewer)
                                    || paid_with_more_colors(
                                        &reader,
                                        p.mana_pool,
                                        &more,
                                        &fewer,
                                        (&d.old_manual_steps, &d.new_manual_steps),
                                    )
                            })
                    })
        }
        (
            DecisionDetail::ManaStep { spell, steps: more },
            DecisionDetail::ManaStep {
                spell: same,
                steps: fewer,
            },
        ) => {
            same_ask
                && spell == same
                && labelled(&o.labels, more)
                    .zip(labelled(&n.labels, fewer))
                    .is_some_and(|(more, fewer)| {
                        extras(&more, &fewer).is_some_and(|x| {
                            x.iter().all(|(label, step)| {
                                reader_color_step(&reader, step)
                                    && **label == step_label(step).unwrap_or_default()
                            })
                        })
                    })
        }
        _ => false,
    }
}

/// Whether `step` taps one of the player's `reader` permanents for its first
/// mana ability for one mana of a color (KD-26).
fn reader_color_step(reader: &dyn Fn(&ObjRef) -> bool, step: &StepSnapshot) -> bool {
    matches!(step, StepSnapshot::Activate { source, ability: 0, bag }
        if reader(source) && ONE_OF_EACH_COLOR.contains(bag))
}

/// The label both engines give a step of paying by hand that taps a source
/// for one mana of a color (`Tap Test Orchard for {U}`); `None` for another
/// step.
fn step_label(step: &StepSnapshot) -> Option<String> {
    let StepSnapshot::Activate { source, bag, .. } = step else {
        return None;
    };
    let at = ONE_OF_EACH_COLOR.iter().position(|b| b == bag)?;
    Some(format!("Tap {} for {{{}}}", source.name, COLOR_SYMBOLS[at]))
}

/// KD-26's sixth form, a payment the steps by hand tell apart (plan E4g, Task
/// 8a). If the player chose to pay by hand, the old engine would offer
/// mettle-core's steps (`steps.1`) and more, in order (CR 601.2g). Some of
/// those extras tap one of the player's `reader` permanents for its first
/// mana ability for one mana of a color: the activations that the colors only
/// the old engine counts give (CR 106.7). Any other extra is an activation
/// that only those colors complete: with the old list below the cap of plans
/// (`MAX_PLANS`, which mettle-core's equals) the old engine lists every plan,
/// so some old plan makes it and each old plan that does also makes one of
/// those activations. Each plan only the old engine lists (`more`) makes one
/// of them too. Each plan only mettle-core lists (`fewer`) is one the old
/// engine's search could have found but left out at the cap, so it comes
/// only with the old list at the cap, made of activations mettle-core's steps
/// offer. Every plan only one engine lists pays the cost from its engine's
/// steps: activations of distinct permanents (CR 107.5), as much mana in all
/// as every old plan, and of each type no more than the asker's `pool` (the
/// same in both engines) and its activations give (CR 601.2h, 118.3). The
/// plans both list come in the same order, and each label is its plan's.
fn paid_with_more_colors(
    reader: &dyn Fn(&ObjRef) -> bool,
    pool: [u32; 6],
    more: &[(&String, &PlanSnapshot)],
    fewer: &[(&String, &PlanSnapshot)],
    (old_steps, new_steps): (&[StepSnapshot], &[StepSnapshot]),
) -> bool {
    let Some(extra) = extras(old_steps, new_steps) else {
        return false;
    };
    let step = |a: &(ObjRef, u8, [u8; 6])| StepSnapshot::Activate {
        source: a.0.clone(),
        ability: a.1,
        bag: a.2,
    };
    type Plans<'a> = Vec<&'a (&'a String, &'a PlanSnapshot)>;
    let (old_only, old_shared): (Plans, Plans) = more.iter().partition(|x| !fewer.contains(x));
    let (new_only, new_shared): (Plans, Plans) = fewer.iter().partition(|x| !more.contains(x));
    let own_label = |(label, plan): &&(&String, &PlanSnapshot)| **label == plan_label(plan);
    let total = |p: &PlanSnapshot| p.spend.iter().sum::<u32>();
    let Some(cost) = more.first().map(|(_, p)| total(p)) else {
        return false;
    };
    // A payment of that cost from `steps`: distinct permanents, the cost's
    // amount, no type beyond the pool and the bags.
    let pays = |p: &PlanSnapshot, steps: &[StepSnapshot]| {
        let mut supply = pool;
        for a in &p.activations {
            for (s, n) in supply.iter_mut().zip(a.2) {
                *s += u32::from(n);
            }
        }
        p.activations.iter().enumerate().all(|(i, a)| {
            steps.contains(&step(a))
                && p.activations[..i]
                    .iter()
                    .all(|b| (&b.0.zone, b.0.index) != (&a.0.zone, a.0.index))
        }) && total(p) == cost
            && p.spend.iter().zip(supply).all(|(s, n)| *s <= n)
    };
    // The reader's colors, and the activations only they complete: some old
    // plan makes one, and every old plan that does makes a color too.
    let (colors, others): (Vec<&StepSnapshot>, Vec<&StepSnapshot>) = extra
        .into_iter()
        .partition(|s| reader_color_step(reader, s));
    // A plan makes an activation.
    let makes = |p: &PlanSnapshot, s: &StepSnapshot| p.activations.iter().any(|a| step(a) == *s);
    // Every old plan that makes it makes one of those colors too: a plan of
    // mettle-core's would make it otherwise.
    let with_a_color = |s: &StepSnapshot| {
        more.iter()
            .filter(|(_, p)| makes(p, s))
            .all(|(_, p)| p.activations.iter().any(|a| colors.contains(&&step(a))))
    };
    // The activations of a permanent for one mana of a color that
    // mettle-core's steps tap it only for another bag of, which an extra
    // reader color can make instead (seen in the E4h gates, plan E4h Task
    // 9): mettle-core needs that permanent's mana of that bag to complete
    // the payment, the old engine not.
    let substituted = |s: &&StepSnapshot| {
        let StepSnapshot::Activate { source, bag, .. } = s else {
            return false;
        };
        if !ONE_OF_EACH_COLOR.contains(bag) || !with_a_color(s) {
            return false;
        }
        let mut bags = new_steps.iter().filter_map(|t| match t {
            StepSnapshot::Activate {
                source: x, bag: b, ..
            } if (&x.zone, x.index, &x.name) == (&source.zone, source.index, &source.name) => {
                Some(b)
            }
            _ => None,
        });
        let Some(only) = bags.next() else {
            return false;
        };
        bags.all(|b| b == only)
            && only != bag
            && colors
                .iter()
                .any(|c| matches!(c, StepSnapshot::Activate { bag: b, .. } if b == only))
    };
    let (_, others): (Vec<&StepSnapshot>, Vec<&StepSnapshot>) =
        others.into_iter().partition(substituted);
    let completed = |s: &&StepSnapshot| {
        matches!(s, StepSnapshot::Activate { .. })
            && more.iter().any(|(_, p)| makes(p, s))
            && with_a_color(s)
    };
    !colors.is_empty()
        && (others.is_empty() || more.len() < kiln_engine::mana::MAX_PLANS)
        && others.iter().all(completed)
        && more.iter().all(|(_, p)| total(p) == cost)
        && !old_only.is_empty()
        && old_only.iter().all(own_label)
        && new_only.iter().all(own_label)
        && old_only.iter().all(|(_, p)| {
            pays(p, old_steps) && p.activations.iter().any(|a| colors.contains(&&step(a)))
        })
        && (new_only.is_empty() || more.len() == kiln_engine::mana::MAX_PLANS)
        && new_only.iter().all(|(_, p)| pays(p, new_steps))
        && old_shared == new_shared
}

/// KD-26's fifth form, a capped payment (ruling R-7a): both engines list the
/// most plans they offer (the old engine's `MAX_PLANS`, which mettle-core's
/// equals), so a color only the old engine's reader adds (CR 106.7) changes
/// which plans make the list, not its length (CR 601.2h). The plans only the
/// old engine lists (`more`) each activate the first mana ability of one of
/// the player's `reader` permanents for one mana of a color that no plan of
/// mettle-core's (`fewer`) gets from that ability of that permanent. Each
/// plan only mettle-core lists is made of activations the old engine's plans
/// make too, each of another permanent (CR 107.5, 118.3). It spends in all
/// what every old plan spends, since every plan pays the one cost (CR
/// 601.2h), and of each type no more than the asker's `pool` (the same in
/// both engines) and its activations give. The cost's colored symbols are
/// not matched, as the summaries do not show the cost; no floor of each type
/// stands for them, as one refused a real form (see [`KD_26`]). The plans
/// both list come in the same order: both engines sort their plans by one
/// key, which a color neither plan uses does not change. And each label is
/// its plan's.
fn capped_with_fewer_colors(
    reader: &dyn Fn(&ObjRef) -> bool,
    pool: [u32; 6],
    more: &[(&String, &PlanSnapshot)],
    fewer: &[(&String, &PlanSnapshot)],
) -> bool {
    let ours: Vec<&(ObjRef, u8, [u8; 6])> = more.iter().flat_map(|(_, p)| &p.activations).collect();
    let theirs: Vec<&(ObjRef, u8, [u8; 6])> =
        fewer.iter().flat_map(|(_, p)| &p.activations).collect();
    // The plans only one engine lists, and those both list, in order.
    type Plans<'a> = Vec<&'a (&'a String, &'a PlanSnapshot)>;
    let (old_only, old_shared): (Plans, Plans) = more.iter().partition(|x| !fewer.contains(x));
    let (new_only, new_shared): (Plans, Plans) = fewer.iter().partition(|x| !more.contains(x));
    let own_label = |(label, plan): &&(&String, &PlanSnapshot)| **label == plan_label(plan);
    let total = |p: &PlanSnapshot| p.spend.iter().sum::<u32>();
    let Some(cost) = more.first().map(|(_, p)| total(p)) else {
        return false;
    };
    // A payment of that cost from the old engine's activations: distinct
    // permanents, the cost's amount, no type beyond the pool and the bags.
    let pays = |p: &PlanSnapshot| {
        let mut supply = pool;
        for a in &p.activations {
            for (s, n) in supply.iter_mut().zip(a.2) {
                *s += u32::from(n);
            }
        }
        p.activations.iter().enumerate().all(|(i, a)| {
            ours.contains(&a)
                && p.activations[..i]
                    .iter()
                    .all(|b| (&b.0.zone, b.0.index) != (&a.0.zone, a.0.index))
        }) && total(p) == cost
            && p.spend.iter().zip(supply).all(|(s, n)| *s <= n)
    };
    more.len() == kiln_engine::mana::MAX_PLANS
        && fewer.len() == kiln_engine::mana::MAX_PLANS
        && more.iter().all(|(_, p)| total(p) == cost)
        && !old_only.is_empty()
        && old_only.iter().all(own_label)
        && new_only.iter().all(own_label)
        // A color the reader adds in the old engine's plans only.
        && old_only.iter().all(|(_, p)| {
            p.activations.iter().any(|a| {
                reader(&a.0) && a.1 == 0 && ONE_OF_EACH_COLOR.contains(&a.2) && !theirs.contains(&a)
            })
        })
        && new_only.iter().all(|(_, p)| pays(p))
        && old_shared == new_shared
}

/// The label both engines give a payment plan: the names of the sources it
/// activates, then the mana it takes from the pool.
fn plan_label(plan: &PlanSnapshot) -> String {
    let mut parts: Vec<String> = plan.activations.iter().map(|a| a.0.name.clone()).collect();
    let produced: u32 = plan
        .activations
        .iter()
        .map(|a| a.2.iter().map(|n| u32::from(*n)).sum::<u32>())
        .sum();
    let from_pool = plan.spend.iter().sum::<u32>().saturating_sub(produced);
    if from_pool > 0 {
        parts.push(format!("{from_pool} from pool"));
    }
    format!("Pay with {}", parts.join(", "))
}

/// Each of `items` with its label, when there is one label for each.
pub(super) fn labelled<'a, T>(
    labels: &'a [String],
    items: &'a [T],
) -> Option<Vec<(&'a String, &'a T)>> {
    (labels.len() == items.len()).then(|| labels.iter().zip(items).collect())
}

/// Whether an opponent of `player` still in the game controls a
/// [`CONDITIONAL_MANA_LANDS`] land with no luck counter in `s`, none controls
/// one with a luck counter, and no Test Moon is on the battlefield (KD-26).
fn opponent_counts_both_branches(s: &PublicSummary, player: u8) -> bool {
    let in_game = |p: u8| s.players.get(usize::from(p)).is_some_and(|x| x.in_game);
    let lucky = |p: &PermanentSummary| p.counters.iter().any(|(k, n)| k == LUCK && *n > 0);
    let lands: Vec<&PermanentSummary> = s
        .battlefield
        .iter()
        .filter(|p| {
            p.controller != player
                && in_game(p.controller)
                && CONDITIONAL_MANA_LANDS.contains(&p.name.as_str())
        })
        .collect();
    lands.iter().any(|p| !lucky(p))
        && !lands.iter().any(|p| lucky(p))
        && !s.battlefield.iter().any(|p| p.name == MOON)
}

/// KD-26's priority shape: the old options `more` are `fewer` with extras
/// that each cast a card the player holds (`held`) or activate an ability of
/// one or of a permanent the player controls (`controlled`), with a colored
/// mana symbol in that mana cost (`colored`, by place among `more`) and no
/// [`CONTROL_COMMANDER`] card; the label of tapping one
/// of the player's `reader` permanents for its first mana ability is `for
/// mana` in the old engine where mettle-core may name one color, every other
/// option the same; something differs, and one such permanent can be tapped
/// so in both engines. An extra whose mana cost has no colored symbol is
/// taken only when such a permanent that adds no mana in mettle-core (`dry`,
/// CR 106.7) can be tapped `for mana` in both engines: the old engine has it
/// add one mana more (plan E4g, Task 8a; M6b-7).
fn more_colors_at_priority(
    reader: &dyn Fn(&ObjRef) -> bool,
    held: &dyn Fn(&ObjRef) -> bool,
    controlled: &dyn Fn(&ObjRef) -> bool,
    dry: &dyn Fn(&ObjRef) -> bool,
    colored: &[bool],
    more: &[(&String, &ActionSnapshot)],
    fewer: &[(&String, &ActionSnapshot)],
) -> bool {
    let mut rest = fewer.iter().peekable();
    let (mut differs, mut tappable) = (false, false);
    // An extra whose mana cost needs no color, and a reader that adds no
    // mana in mettle-core, which the player can tap in both engines.
    let (mut generic, mut dry_tappable) = (false, false);
    for (at, (label, action)) in more.iter().enumerate() {
        match rest.peek() {
            Some((same, kept)) if kept == action => {
                if let ActionSnapshot::ActivateMana { source, ability: 0 } = action
                    && reader(source)
                {
                    let one = |c: &char| **same == format!("Tap {} for {{{c}}}", source.name);
                    if **label != format!("Tap {} for mana", source.name)
                        || label != same && !COLOR_SYMBOLS.iter().any(one)
                    {
                        return false;
                    }
                    tappable = true;
                    dry_tappable |= dry(source) && label == same;
                } else if label != same {
                    return false;
                }
                differs |= label != same;
                rest.next();
            }
            _ => {
                // Its mana cost needs a color (CR 202.2), and the card is no
                // KD-25 one: a mix of both kinds stays unexplained.
                let card = match action {
                    ActionSnapshot::Cast(c) => Some(&c.name),
                    ActionSnapshot::Activate { source, .. } => Some(&source.name),
                    _ => None,
                };
                let Some(colored) = colored.get(at) else {
                    return false;
                };
                if card.is_some_and(|c| CONTROL_COMMANDER.contains(&c.as_str())) {
                    return false;
                }
                generic |= !colored;
                let payable = match action {
                    ActionSnapshot::Cast(c) => held(c) && **label == format!("Cast {}", c.name),
                    ActionSnapshot::Activate { source, ability } => {
                        (held(source) || controlled(source))
                            && **label
                                == format!(
                                    "Activate {} ability {}",
                                    source.name,
                                    u16::from(*ability) + 1
                                )
                    }
                    _ => false,
                };
                if !payable {
                    return false;
                }
                differs = true;
            }
        }
    }
    rest.next().is_none() && differs && tappable && (!generic || dry_tappable)
}

/// KD-26's form where mettle-core adds no mana (ruling R-6b-1): the last
/// input chose, at the player's priority, the option labelled `for mana`
/// that taps `source` for its first mana ability; the state then (`d`'s
/// previous state) is the state now (`old`, the same in both engines) with
/// `source` untapped; mettle-core's decision `n` is the same kind of
/// decision for the same player under the same rule (CR 117.3c), and its
/// options `actions` are the ones offered then, in order, but those that
/// activate a mana ability of `source`.
fn added_nothing(
    d: &Divergence,
    old: &PublicSummary,
    n: &DecisionSnapshot,
    source: &ObjRef,
    actions: &[ActionSnapshot],
) -> bool {
    let (Some(Input::Choose(i)), Some(previous), Some(before)) =
        (d.last_input, &d.previous, &d.previous_summary)
    else {
        return false;
    };
    let DecisionDetail::Priority { actions: offered } = &previous.detail else {
        return false;
    };
    let i = usize::try_from(i).unwrap_or(usize::MAX);
    let picked = ActionSnapshot::ActivateMana {
        source: source.clone(),
        ability: 0,
    };
    let mut tapped = before.clone();
    let untapped_then = match tapped.battlefield.get_mut(source.index) {
        Some(p) if !p.tapped => {
            p.tapped = true;
            true
        }
        _ => false,
    };
    let of_source = |a: &ActionSnapshot| matches!(a, ActionSnapshot::ActivateMana { source: s, .. } if s == source);
    untapped_then
        && tapped == *old
        && (
            previous.player,
            previous.decider,
            &previous.tag,
            &previous.cr,
        ) == (n.player, n.decider, &n.tag, &n.cr)
        && offered.get(i) == Some(&picked)
        && previous.labels.get(i) == Some(&format!("Tap {} for mana", source.name))
        && labelled(&previous.labels, offered)
            .zip(labelled(&n.labels, actions))
            .is_some_and(|(then, now)| then.into_iter().filter(|(_, a)| !of_source(a)).eq(now))
}

/// Whether `player` holds the card at `at` in `s` where they may cast it or
/// activate its abilities: in their hand, or a commander of theirs in the
/// command zone (CR 903.8).
fn holds(s: &PublicSummary, player: u8, at: &ObjRef) -> bool {
    at.zone == format!("Hand({})", PlayerId(player))
        || at.zone == "Command"
            && s.command.get(at.index) == Some(&at.name)
            && s.commanders
                .iter()
                .any(|c| c.name == at.name && c.owner == usize::from(player))
}

/// The cards whose mana ability adds {G} for each creature its controller
/// controls: the E4h pool's and the real one; a test checks the list
/// against that pool and `cards/defs`.
pub const CREATURE_COUNT_LANDS: &[&str] = &["Test Cradle", "Gaea's Cradle"];

/// The cards with a mana ability that may be activated only while its
/// controller controls that many artifacts or more, with that
/// number: the E4h pool's and the real one; a test checks the list against
/// that pool and `cards/defs`.
pub const ARTIFACT_COUNT_MOXES: &[(&str, u32)] = &[("Test Metal Mox", 3), ("Mox Opal", 3)];

/// KD-27. A phased-out permanent is treated as though it does not exist (CR
/// 702.26b), so a Test Cradle or Gaea's Cradle adds {G} for each creature
/// its controller controls that is phased in. The old engine counts the
/// phased-out ones too, so its Cradle adds more mana, and the player can cast
/// more (plan E4g, Task 8a; candidate (a)).
///
/// Recognised only as that, in a priority decision divergence between states
/// that are the same, with the same id, asker, kind and rule. The player
/// controls `k` phased-out creatures in mettle-core, at least one
/// ([`Divergence::new_phased_creatures`]). The old options are mettle-core's,
/// in order, with extras that each cast a card the player holds or activate
/// an ability of one (a card in their hand, or a commander of theirs in the
/// command zone, CR 903.8), and that is no [`CONTROL_COMMANDER`] card. Each
/// option that taps a [`CREATURE_COUNT_LANDS`] land of the player's for its
/// first mana ability adds `m` {G} for the old engine and `m - k` for
/// mettle-core, which labels it `for mana` when that is none; there is at
/// least one such option, and every other label is the same. The other
/// shapes the same cause could give were not seen and stay unexplained (it
/// fails closed): a payment, a choice, a Cradle of another player's, and a
/// count that differs by another number, such as a phased-out permanent
/// that only an effect makes a creature. A limit is known (M8a-1, left open
/// by the final review of plan E4g): the extras are not checked to be
/// payable only with the `k` {G} more the old engine's Cradle adds, so
/// another old-engine difference that adds such an option in exactly this
/// state would be taken for KD-27.
///
/// In a second form (seen in the E4h gate, plan E4h Task 9), the same count
/// in an activation's condition: a Test Metal Mox or Mox Opal,
/// which the player may tap for mana only while controlling three artifacts
/// or more. In a priority decision divergence between states that are the
/// same, with the same id, asker, kind and rule, the player controls `a`
/// artifacts phased in and `b` phased out in mettle-core
/// ([`Divergence::new_artifact_counts`], by printed type line) with `a`
/// under that number and `a + b` not. The old options are mettle-core's, in
/// order, with extras: at least one a mana ability of an untapped
/// [`ARTIFACT_COUNT_MOXES`] permanent of the player's, labelled `Tap <card>
/// for ...`, and each either that or an option whose mana cost only that
/// permanent can pay ([`Divergence::old_mox_bound`]).
pub const KD_27: KnownDifference = KnownDifference {
    id: "KD-27",
    cr: "702.26b",
    summary: "old engine counts phased-out creatures for a Cradle's mana, and phased-out artifacts for a Metal Mox's",
    matches: kd_27,
};

fn kd_27(d: &Divergence) -> bool {
    cradle_counts(d) || mox_counts(d)
}

/// KD-27's second form: a Mox whose condition counts artifacts.
fn mox_counts(d: &Divergence) -> bool {
    let Some((old, o, n)) = same_state_and_asker(d) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: more }, DecisionDetail::Priority { actions: fewer }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    let Some(&(phased_in, phased)) = d.new_artifact_counts.get(usize::from(o.player)) else {
        return false;
    };
    if phased == 0 || (&o.tag, &o.cr) != (&n.tag, &n.cr) {
        return false;
    }
    let Some((more, fewer)) = labelled(&o.labels, more).zip(labelled(&n.labels, fewer)) else {
        return false;
    };
    let Some(places) = extra_places(&more, &fewer) else {
        return false;
    };
    let mox = |(l, a): &(&String, &ActionSnapshot)| {
        let ActionSnapshot::ActivateMana { source, .. } = a else {
            return false;
        };
        let counts = ARTIFACT_COUNT_MOXES
            .iter()
            .find(|(name, _)| *name == source.name)
            .is_some_and(|(_, at_least)| phased_in < *at_least && phased_in + phased >= *at_least);
        counts
            && source.zone == "Battlefield"
            && l.starts_with(&format!("Tap {} for ", source.name))
            && old
                .battlefield
                .get(source.index)
                .is_some_and(|p| p.name == source.name && p.controller == o.player && !p.tapped)
    };
    let moxes = places
        .iter()
        .filter(|i| more.get(**i).is_some_and(mox))
        .count();
    moxes > 0
        && places
            .iter()
            .all(|i| more.get(*i).is_some_and(mox) || d.old_mox_bound.get(*i) == Some(&true))
}

/// KD-27's first form: a Cradle.
fn cradle_counts(d: &Divergence) -> bool {
    let Some((old, o, n)) = same_state_and_asker(d) else {
        return false;
    };
    let Some(&k) = d.new_phased_creatures.get(usize::from(o.player)) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: more }, DecisionDetail::Priority { actions: fewer }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    if k == 0 || (&o.tag, &o.cr) != (&n.tag, &n.cr) {
        return false;
    }
    let Some((more, fewer)) = labelled(&o.labels, more).zip(labelled(&n.labels, fewer)) else {
        return false;
    };
    let cradle = |at: &ObjRef| {
        at.zone == "Battlefield"
            && CREATURE_COUNT_LANDS.contains(&at.name.as_str())
            && old
                .battlefield
                .get(at.index)
                .is_some_and(|p| p.name == at.name && p.controller == o.player)
    };
    // The number of {G} a label `for {G}{G}…` names.
    let greens = |text: &str| -> Option<u32> {
        let n = u32::try_from(text.len() / 3).ok()?;
        (n > 0 && text == "{G}".repeat(text.len() / 3)).then_some(n)
    };
    let mut rest = fewer.iter().peekable();
    let mut tapped = false;
    for (label, action) in &more {
        match rest.peek() {
            Some((same, kept)) if kept == action => {
                if let ActionSnapshot::ActivateMana { source, ability: 0 } = action
                    && cradle(source)
                {
                    let tap = format!("Tap {} for ", source.name);
                    let Some(m) = label.strip_prefix(&tap).and_then(greens) else {
                        return false;
                    };
                    let fewer_label = match m.checked_sub(k) {
                        Some(0) => format!("{tap}mana"),
                        Some(left) => format!("{tap}{}", "{G}".repeat(left as usize)),
                        None => return false,
                    };
                    if **same != fewer_label {
                        return false;
                    }
                    tapped = true;
                } else if label != same {
                    return false;
                }
                rest.next();
            }
            _ => {
                let held = match action {
                    ActionSnapshot::Cast(c) => {
                        Some(c).filter(|c| **label == format!("Cast {}", c.name))
                    }
                    ActionSnapshot::Activate { source, ability } => Some(source).filter(|s| {
                        **label
                            == format!("Activate {} ability {}", s.name, u16::from(*ability) + 1)
                    }),
                    _ => None,
                };
                if !held.is_some_and(|c| {
                    holds(old, o.player, c) && !CONTROL_COMMANDER.contains(&c.name.as_str())
                }) {
                    return false;
                }
            }
        }
    }
    rest.next().is_none() && tapped
}

/// The E4h pool's and the real cards with a static ability that stops a
/// player's opponents from activating the abilities of artifacts, creatures
/// and enchantments during that player's turn (CR 109.2); a test checks the
/// list against that pool and `cards/defs`.
pub const ABOLISHERS: &[&str] = &["Test Abolisher", "Grand Abolisher"];

/// The E4h pool's and the real artifact, creature and enchantment cards with
/// an activated ability that works from a hand, as its cost exiles the card
/// from there (CR 113.6m); a test checks the list against that pool and,
/// with a card database, the verified decks'.
pub const HAND_ABILITY_CARDS: &[&str] = &[
    "Test Spirit Guide",
    "Elvish Spirit Guide",
    "Simian Spirit Guide",
];

/// KD-28. A description of an object that names a card type but no zone
/// means a permanent of that type on the battlefield (CR 109.2), so a Test
/// Abolisher or Grand Abolisher, whose controller's opponents can't activate
/// the abilities of artifacts, creatures and enchantments during that
/// player's turn, does not stop an ability that works from a hand (CR
/// 113.6m), such as a Test Spirit Guide's. The old engine judges the card in
/// the hand by its card type and stops it (plan E4g, decided 3 and Task 8a;
/// candidate (b)).
///
/// Recognised only as that, in a priority decision divergence between states
/// that are the same, with the same id, asker, kind and rule: the active
/// player controls a permanent of [`ABOLISHERS`] and is not the asker, and
/// mettle-core's options are the old engine's, in order, with extras that
/// each activate the mana ability of a [`HAND_ABILITY_CARDS`] card in the
/// asker's hand, labelled as such. The other shapes the same cause could give
/// were not seen and stay unexplained (it fails closed): such an ability
/// during a payment, an ability that is not a mana ability, another card that
/// stops abilities, and a card of another type.
pub const KD_28: KnownDifference = KnownDifference {
    id: "KD-28",
    cr: "109.2",
    summary: "old engine stops an ability that works from a hand under an Abolisher",
    matches: kd_28,
};

fn kd_28(d: &Divergence) -> bool {
    let Some((old, o, n)) = same_state_and_asker(d) else {
        return false;
    };
    let (DecisionDetail::Priority { actions: fewer }, DecisionDetail::Priority { actions: more }) =
        (&o.detail, &n.detail)
    else {
        return false;
    };
    if (&o.tag, &o.cr) != (&n.tag, &n.cr)
        || old.active == o.player
        || !old
            .battlefield
            .iter()
            .any(|p| ABOLISHERS.contains(&p.name.as_str()) && p.controller == old.active)
    {
        return false;
    }
    let hand = format!("Hand({})", PlayerId(o.player));
    let from_hand = |(label, action): &&(&String, &ActionSnapshot)| match action {
        ActionSnapshot::ActivateMana { source, .. } => {
            source.zone == hand
                && HAND_ABILITY_CARDS.contains(&source.name.as_str())
                && label.starts_with(&format!("Activate {} for ", source.name))
        }
        _ => false,
    };
    labelled(&n.labels, more)
        .zip(labelled(&o.labels, fewer))
        .is_some_and(|(more, fewer)| extras(&more, &fewer).is_some_and(|x| x.iter().all(from_hand)))
}

/// The E4h pool's and the real cards with a triggered ability whose
/// intervening "if" asks whether the card is tapped (CR 603.4), with that
/// ability's place among the card's abilities; a test checks the list
/// against that pool and `cards/defs`.
pub const TAPPED_TRIGGERS: &[(&str, u8)] = &[("Test Strongbox", 2), ("Mana Vault", 2)];

/// The E4h pool's and the real cards with a triggered ability on an
/// opponent of its controller losing life, with that ability's place among
/// the card's abilities; a test checks the list against that pool and
/// `cards/defs`.
pub const LIFE_LOSS_WATCHERS: &[(&str, u8)] = &[("Test Blood", 0), ("Exquisite Blood", 0)];

/// KD-29. A triggered ability with an intervening "if" checks the condition
/// again as it resolves (CR 603.4), and an effect that needs information from
/// its source once the source has left the battlefield uses the source's last
/// known information (CR 608.2h). So the draw-step trigger of a Test
/// Strongbox or Mana Vault that was tapped when it left the battlefield still
/// deals 1 damage to its controller. The old engine finds such a source
/// untapped, and the ability does nothing (plan E4g, decided 10 and Task 8a;
/// candidate (c)).
///
/// Recognised only as that, in a state divergence. The last input passed
/// priority (the option labelled `Pass`) with that trigger on top of the
/// stack: in the state then, a triggered ability of a [`TAPPED_TRIGGERS`]
/// card at its place, with no targets or modes, whose source had left the
/// battlefield in mettle-core, and was tapped when it left
/// ([`Divergence::new_departed_tapped`], by name and controller: tapped at a
/// decision both engines agreed on with that trigger on top, and not
/// untapped in mettle-core since). Both stacks now are the stack then
/// without it, and the states now are the same but for that controller's
/// life: one less in mettle-core, and in the old engine what it was then.
/// mettle-core's stack may have one item more on top (seen with Exquisite
/// Blood in the E4g real-card gate, plan E4h Task 9): the triggered ability
/// of a [`LIFE_LOSS_WATCHERS`] card at its place, with no targets or modes,
/// of an opponent of that controller still in the game, which that loss of
/// life triggered (CR 603.2, 603.3). A source that was untapped when it left
/// is not this: the CR has the ability do nothing then, as the old engine
/// does, so mettle-core's damage would be its own error. The other shapes
/// the same cause could give were not seen and stay unexplained (it fails
/// closed): a source that phased out (Q55), a source never seen tapped with
/// that trigger on top, and the trigger resolving with other things
/// happening at once.
pub const KD_29: KnownDifference = KnownDifference {
    id: "KD-29",
    cr: "603.4",
    summary: "old engine finds a Mana Vault that left the battlefield untapped for its draw-step trigger",
    matches: kd_29,
};

fn kd_29(d: &Divergence) -> bool {
    let (Some(old), Some(new), Some(then), Some(previous), Some(Input::Choose(i))) = (
        &d.old_summary,
        &d.new_summary,
        &d.previous_summary,
        &d.previous,
        d.last_input,
    ) else {
        return false;
    };
    let Some((name, controller, true)) = &d.new_departed_tapped else {
        return false;
    };
    let Some((top, rest)) = then.stack.split_last() else {
        return false;
    };
    let c = usize::from(*controller);
    // mettle-core's state with the damage undone.
    let mut undone = new.clone();
    let Some(p) = undone.players.get_mut(c) else {
        return false;
    };
    p.life += 1;
    // An opponent's trigger on that loss of life, on top of mettle-core's
    // stack.
    let watcher = |x: &StackSummary| {
        x.triggered
            && x.controller != *controller
            && new
                .players
                .get(usize::from(x.controller))
                .is_some_and(|p| p.in_game)
            && x.targets.is_empty()
            && x.modes.is_empty()
            && x.ability
                .is_some_and(|a| LIFE_LOSS_WATCHERS.contains(&(x.name.as_str(), a)))
    };
    let watched = new
        .stack
        .split_last()
        .is_some_and(|(x, below)| below == rest && watcher(x));
    rest.clone_into(&mut undone.stack);
    let life = |s: &PublicSummary| s.players.get(c).map(|p| p.life);
    d.kind == DivergenceKind::Summary
        && previous.tag == "Priority"
        && usize::try_from(i)
            .ok()
            .and_then(|i| previous.labels.get(i))
            .is_some_and(|l| l == "Pass")
        && top.triggered
        && top.name == *name
        && top.controller == *controller
        && top.targets.is_empty()
        && top.modes.is_empty()
        && top
            .ability
            .is_some_and(|a| TAPPED_TRIGGERS.contains(&(name.as_str(), a)))
        && old.stack == rest
        && (new.stack == rest || watched)
        && undone == *old
        && life(then) == life(old)
}
