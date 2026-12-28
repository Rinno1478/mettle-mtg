//! Compiles a [`CardInput`] into a [`CardDef`]: the card's types, cost,
//! keywords and abilities (decided 3). An ability's effect lowers in
//! `lower_effect`. What can't run yet is refused, naming the plan that
//! brings it: plan E4 (plan E3b, which brought costs and activation, is
//! done; the refusals keep naming plan E4 until its last part, E4e).

use std::fmt;

use mettle_cards::ir::{self, Ability, ActivatedAbility, Effect, Keyword};
use mettle_types::{CardType, Colors, ManaCost, ManaSymbol};
use smallvec::smallvec;

use super::effect::{Cond, Eff, ObjRef};
use super::lower_effect::{
    activated_def, enchant_kind, equip_def, lower_cost, mana_ability_def, opening_hand_def,
    protection_filter, spell_def, triggered_def,
};
use super::lower_static::{ReplacementLowered, StaticLowered, replacement_def, static_def};
use super::{
    AbilitySlot, AbilityZone, CardDef, CardInput, EngineAbility, FaceDef, Keywords, Layout,
    ManaAbilityDef, ManaBag, ManaType, Names, Unsupported, supertype_bit, type_bit,
};
use crate::cost::{CostPart as Part, CostReq, CostShape, ManaShape, ManaSym, requirement};

/// The plan that brings what a card needs (decided 3): plan E3b is done, so
/// only plan E4 is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Plan {
    /// Everything else: triggers, statics, replacement, combat, layers…
    E4,
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Plan::E4 => "E4",
        })
    }
}

/// The card types whose cards E3a runs.
const RUNNABLE: [CardType; 6] = [
    CardType::Artifact,
    CardType::Creature,
    CardType::Enchantment,
    CardType::Instant,
    CardType::Land,
    CardType::Sorcery,
];

const ONE_SPELL: &str = "an instant or sorcery needs one spell ability";

pub(crate) fn lower(input: &CardInput, names: &mut Names) -> Result<CardDef, Unsupported> {
    let name = input.faces.first().map_or("", |f| f.name.as_str());
    let unsupported = |reason: String| Unsupported {
        name: name.to_owned(),
        reason,
    };
    let [face] = input.faces.as_slice() else {
        return Err(unsupported(
            "only single-face cards (multi-face layouts come after the switch)".into(),
        ));
    };
    if input.layout != Layout::Normal {
        return Err(unsupported(
            "only single-face cards (multi-face layouts come after the switch)".into(),
        ));
    }
    let ty = &face.type_line;
    if let Some(t) = ty.card_types.iter().find(|t| !RUNNABLE.contains(t)) {
        return Err(unsupported(format!(
            "card type {} (plan E4)",
            t.word().to_lowercase()
        )));
    }
    let is_land = ty.has_type(CardType::Land);
    let is_creature = ty.has_type(CardType::Creature);
    let is_spell = ty.has_type(CardType::Instant) || ty.has_type(CardType::Sorcery);
    let cost = match (&face.mana_cost, is_land) {
        (Some(c), false) => Some(mana_shape(c).map_err(unsupported)?),
        _ => None,
    };
    if is_creature && (face.power.is_none() || face.toughness.is_none()) {
        return Err(unsupported(
            "creature needs a fixed power and toughness (plan E4)".into(),
        ));
    }
    // Keywords on any card type, as in the old engine (Q55).
    let mut keywords = Keywords::default();
    let mut protection = Vec::new();
    let mut kicker = None;
    let mut enchant = None;
    for (i, ability) in face.abilities.iter().enumerate() {
        let Ability::Keyword(k) = ability else {
            continue;
        };
        match (keyword_bit(k), k) {
            (Some(bit), _) => keywords = keywords.with(bit),
            // CR 702.16a: protection from a quality, kept as its filter.
            (None, Keyword::Protection(f)) => {
                protection.push(protection_filter(i, f, names).map_err(unsupported)?);
            }
            // CR 702.124a: partner does nothing in a game (decided 10 of
            // plan E4f); "partner with" is refused.
            (None, Keyword::Partner) => {}
            // CR 702.33a: only the first kicker is used, as in the old engine.
            (None, Keyword::Kicker(parts)) => {
                if kicker.is_none() {
                    kicker = Some(lower_cost(i, parts, names).map_err(unsupported)?);
                }
            }
            // CR 702.24a, CR 702.21a, CR 702.6a: abilities the keyword
            // makes, after the printed ones.
            (None, Keyword::CumulativeUpkeep(_) | Keyword::Ward(_) | Keyword::Equip(_)) => {}
            // CR 702.5a: what an Aura can enchant; the first, as with kicker.
            (None, Keyword::Enchant(k @ ir::TargetKind::Object(_))) => {
                if enchant.is_none() {
                    enchant = Some(enchant_kind(i, k, names).map_err(unsupported)?);
                }
            }
            (None, k) => {
                return Err(unsupported(format!(
                    "ability {i}: keyword {} (plan {})",
                    words(k),
                    Plan::E4
                )));
            }
        }
    }
    let mut mana_abilities = Vec::new();
    let mut activated = Vec::new();
    let mut triggered = Vec::new();
    let mut statics = Vec::new();
    let mut layers = Vec::new();
    let mut replacements = Vec::new();
    let mut spell = None;
    let mut search_exile = None;
    let mut granted = Vec::new();
    let mut opening_hand = Vec::new();
    // L1: where the abilities keywords make start: after the printed
    // abilities and the mana abilities a land's basic land types give it
    // (CR 305.6).
    let mut next = face.abilities.len();
    if is_land {
        next += face.type_line.basic_land_types().count();
    }
    // The abilities copy effects grant follow those (the old engine's hidden
    // abilities, `card.rs` 437-442).
    let granted_base = next
        + face
            .abilities
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Ability::Keyword(
                        Keyword::CumulativeUpkeep(_) | Keyword::Equip(_) | Keyword::Ward(_)
                    )
                )
            })
            .count();
    for (i, ability) in face.abilities.iter().enumerate() {
        let refuse =
            |what: &str, plan: Plan| Err(unsupported(format!("ability {i}: {what} (plan {plan})")));
        match ability {
            Ability::Keyword(_) => {}
            Ability::Activated(a) => {
                // Only a permanent has an ability it can activate.
                if is_spell {
                    return refuse("an activated ability on an instant or sorcery", Plan::E4);
                }
                // CR 302.6: a creature's {T} or {Q} ability is refused while
                // it is summoning sick; the engine judges that when asked
                // (`Game::tap_sick`), the definition needs nothing for it.
                if is_mana_ability(a) {
                    // CR 605.1a: it runs without the stack (J12).
                    mana_abilities.push(mana_ability_def(i, a, names).map_err(unsupported)?);
                } else {
                    activated.push(activated_def(i, a, names).map_err(unsupported)?);
                }
            }
            Ability::Spell(s) => {
                if !is_spell {
                    return Err(unsupported(format!(
                        "ability {i}: only instants and sorceries have a spell ability"
                    )));
                }
                if spell.is_some() {
                    return Err(unsupported(ONE_SPELL.into()));
                }
                spell = Some(spell_def(i, s, names).map_err(unsupported)?);
            }
            // CR 603.1 (E4b decided 4): numbered by its place, as the old
            // engine numbers it (L1).
            Ability::Triggered(t) => {
                triggered.push(triggered_def(i, t, names).map_err(unsupported)?);
            }
            // CR 604.1, CR 614.1 (E4c decided 4): numbered by their place.
            Ability::Static(s) => match static_def(i, s, names).map_err(unsupported)? {
                StaticLowered::Rule(r) => statics.push(r),
                // CR 613 (E4d decided 7).
                StaticLowered::Layer(l) => layers.push(l),
            },
            Ability::Replacement(r) => {
                // The old engine numbers every exception ability, a token
                // copy's keywords too (`card.rs` 1025-1045).
                let first = granted_base + exception_abilities(&face.abilities[..i]);
                match replacement_def(i, r, is_land, &face.abilities, first, &mut granted, names)
                    .map_err(unsupported)?
                {
                    ReplacementLowered::Replacement(r) => replacements.push(*r),
                    // Decided 7: one name for what the face's searches find.
                    ReplacementLowered::SearchExile(name) => {
                        if search_exile.replace(name).is_some() {
                            return refuse("replacing what a search finds twice", Plan::E4);
                        }
                    }
                }
            }
            Ability::Escape(e) => {
                return refuse(&format!("escape {:?} as an ability", e.function), Plan::E4);
            }
            // CR 103.6 (decided 8 of plan E4g): the old engine reads a
            // card's first; a second is refused rather than left out.
            Ability::OpeningHand(o) => {
                if !opening_hand.is_empty() {
                    return refuse("a second opening-hand action", Plan::E4);
                }
                opening_hand.push(opening_hand_def(i, o, names).map_err(unsupported)?);
            }
            Ability::AsEnters { .. } => return refuse("\"as this enters, choose\"", Plan::E4),
        }
    }
    // L1: the triggered abilities keywords make are numbered as the old
    // engine numbers them (`card.rs` 386-436): from `next` come storm's,
    // cumulative upkeep's, equip's and ward's, each kind in printed order
    // (storm is plan E4's).
    let keyword_slot = |i: usize, next: usize| {
        u16::try_from(next)
            .map(AbilitySlot::Keyword)
            .map_err(|_| unsupported(format!("ability {i}: too many abilities")))
    };
    let keywords_with = |want: fn(&Keyword) -> bool| {
        face.abilities
            .iter()
            .enumerate()
            .filter_map(move |(i, a)| match a {
                Ability::Keyword(k) if want(k) => Some((i, k)),
                _ => None,
            })
    };
    for (i, k) in keywords_with(|k| matches!(k, Keyword::CumulativeUpkeep(_))) {
        let Keyword::CumulativeUpkeep(cost) = k else {
            continue;
        };
        let (ability, cond) =
            cumulative_upkeep(cost).map_err(|why| unsupported(format!("ability {i}: {why}")))?;
        let mut t = triggered_def(i, &ability, names).map_err(unsupported)?;
        t.slot = keyword_slot(i, next)?;
        t.cond = cond;
        triggered.push(t);
        next += 1;
    }
    // CR 702.6a, N12: equip, an activated ability.
    for (i, k) in keywords_with(|k| matches!(k, Keyword::Equip(_))) {
        let Keyword::Equip(cost) = k else {
            continue;
        };
        let mut equip = equip_def(i, cost, names).map_err(unsupported)?;
        equip.slot = keyword_slot(i, next)?;
        activated.push(equip);
        next += 1;
    }
    for (i, k) in keywords_with(|k| matches!(k, Keyword::Ward(_))) {
        let Keyword::Ward(cost) = k else {
            continue;
        };
        let mut t = triggered_def(i, &ward(cost), names).map_err(unsupported)?;
        t.slot = keyword_slot(i, next)?;
        triggered.push(t);
        next += 1;
    }
    if is_spell && spell.is_none() {
        return Err(unsupported(ONE_SPELL.into()));
    }
    if let Some(kicker) = kicker {
        match &mut spell {
            Some(s) => s.kicker = Some(kicker),
            // A permanent spell's kicker needs its cost on the card face.
            None => {
                return Err(unsupported(
                    "keyword kicker on a permanent (plan E4)".into(),
                ));
            }
        }
    }
    // CR 305.6: each basic land type carries its own mana ability.
    for (_, color) in face.type_line.basic_land_types() {
        let t = ManaType::of_color(color);
        mana_abilities.push(basic_land_mana(
            AbilitySlot::Engine(EngineAbility::BasicLandMana(t)),
            t,
        ));
    }
    let types = face
        .type_line
        .card_types
        .iter()
        .fold(0, |m, t| m | type_bit(*t));
    let supertypes = face
        .type_line
        .supertypes
        .iter()
        .fold(0, |m, t| m | supertype_bit(*t));
    let mut subtypes: Vec<u32> = face
        .type_line
        .subtypes
        .iter()
        .map(|s| names.subtype(s.as_str()))
        .collect();
    subtypes.sort_unstable();
    subtypes.dedup();
    // Decided 7: the tokens any of its effects creates, once each.
    let mut creates = Vec::new();
    let effects = spell
        .iter()
        .map(|s| &s.effect)
        .chain(activated.iter().map(|a| &a.effect))
        .chain(mana_abilities.iter().map(|m| &m.effect))
        .chain(triggered.iter().map(|t| &t.effect))
        .chain(replacements.iter().filter_map(|r| r.kind.effect()))
        .chain(granted.iter().map(|t| &t.effect))
        .chain(opening_hand.iter().map(|o| &o.effect));
    for effect in effects {
        effect.tokens_created(names, &mut creates);
    }
    creates.sort_unstable();
    creates.dedup();
    Ok(CardDef {
        layout: input.layout,
        token: false,
        creates,
        color_identity: input.color_identity.union(face.colors).union(
            face.mana_cost
                .as_ref()
                .map_or(Colors::COLORLESS, ManaCost::colors),
        ),
        faces: vec![FaceDef {
            name: names.name(&face.name),
            mana_cost: face.mana_cost.clone(),
            types,
            supertypes,
            subtypes,
            colors: face.colors,
            power: face.power,
            toughness: face.toughness,
            loyalty: face.loyalty,
            mana_abilities,
            cost,
            keywords,
            protection,
            spell,
            activated,
            triggered,
            statics,
            replacements,
            layers,
            enchant,
            search_exile,
            granted,
            opening_hand,
        }],
    })
}

/// The number of abilities the copy effects of `abilities` grant (CR 707.9a),
/// as the old engine collects them (`card.rs` 1025-1045).
fn exception_abilities(abilities: &[Ability]) -> usize {
    let mut n = 0;
    for a in abilities {
        let root = match a {
            Ability::Spell(s) => &s.effect,
            Ability::Activated(x) => &x.effect,
            Ability::Triggered(t) => &t.effect,
            Ability::Replacement(r) => &r.instead,
            _ => continue,
        };
        root.walk(&mut |e| {
            if let Effect::EnterAsCopy { except, .. } | Effect::CreateTokenCopy { except, .. } = e {
                n += except.abilities.len();
            }
        });
    }
    n
}

/// CR 702.21a, L10: ward's triggered ability, as the old engine makes it
/// (`card.rs` 1145-1165): "Whenever this permanent becomes the target of a
/// spell or ability an opponent controls, counter that spell or ability
/// unless that player pays [cost]."
fn ward(cost: &[ir::CostPart]) -> ir::TriggeredAbility {
    ir::TriggeredAbility {
        trigger: ir::Trigger::BecomesTarget {
            by: ir::PlayerRel::Opponent,
            what: ir::ObjectFilter {
                this: true,
                ..ir::ObjectFilter::default()
            },
        },
        condition: None,
        targets: Vec::new(),
        effect: ir::Effect::Unless {
            payer: ir::PlayerRef::Triggering,
            cost: cost.to_vec(),
            effect: Box::new(ir::Effect::Counter(ir::ObjectSet::One(
                ir::ObjectRef::Triggering,
            ))),
        },
        resolves_anyway: false,
    }
}

/// CR 702.24a, decided 15, L10: cumulative upkeep's triggered ability, as
/// the old engine makes it (`card.rs` 1170-1210): "At the beginning of your
/// upkeep, put an age counter on this permanent. Then you may pay [cost]
/// for each age counter on it. If you don't, sacrifice it." The old engine
/// leaves out the intervening "if this permanent is on the battlefield"
/// (L14 (9b)), which is the condition returned with it (CR 603.4).
fn cumulative_upkeep(
    cost: &[ir::CostPart],
) -> Result<(ir::TriggeredAbility, Option<Cond>), String> {
    let age = ir::CounterKind::Age;
    let per_counter = ir::Quantity::Expr(ir::QuantityExpr::CountersOn {
        what: ir::ObjectRef::This,
        counter: age,
    });
    let cost = cost
        .iter()
        .map(|p| match p {
            ir::CostPart::Mana(m) => Ok(ir::CostPart::ManaRepeated {
                mana: m.clone(),
                times: per_counter.clone(),
            }),
            _ => Err(format!(
                "cumulative upkeep with a non-mana cost (plan {})",
                Plan::E4
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let this = || ir::ObjectSet::One(ir::ObjectRef::This);
    let ability = ir::TriggeredAbility {
        trigger: ir::Trigger::BeginningOf {
            step: ir::StepName::Upkeep,
            whose: ir::PlayerRel::You,
        },
        condition: None,
        targets: Vec::new(),
        effect: ir::Effect::Seq(vec![
            ir::Effect::PutCounters {
                what: this(),
                counter: age,
                amount: ir::Quantity::Fixed(1),
            },
            ir::Effect::Unless {
                payer: ir::PlayerRef::You,
                cost,
                effect: Box::new(ir::Effect::Sacrifice {
                    who: ir::PlayerRef::You,
                    what: this(),
                }),
            },
        ]),
        resolves_anyway: false,
    };
    Ok((ability, Some(Cond::OnBattlefield(ObjRef::This))))
}

/// A basic land type's "{T}: Add {X}" (CR 305.6): cost {T}, effect one
/// mana of the type.
pub(super) fn basic_land_mana(slot: AbilitySlot, t: ManaType) -> ManaAbilityDef {
    let mut bag: ManaBag = [0; 6];
    bag[t.index()] = 1;
    ManaAbilityDef {
        slot,
        bags: smallvec![bag],
        tap_only: true,
        cost: CostShape {
            mana: ManaShape::new(),
            mana_times: None,
            parts: smallvec![Part::Tap],
        },
        effect: Eff::AddMana {
            to: None,
            bags: smallvec![bag],
        },
        zone: AbilityZone::Battlefield,
        condition: None,
        restriction: None,
    }
}

/// Whether `a` is a mana ability (CR 605.1a): no target, and it could add
/// mana; the old engine's `is_mana_ability`.
fn is_mana_ability(a: &ActivatedAbility) -> bool {
    a.targets.is_empty() && could_add_mana(&a.effect)
}

fn could_add_mana(e: &Effect) -> bool {
    match e {
        Effect::AddMana { .. } => true,
        Effect::Seq(v) => v.iter().any(could_add_mana),
        Effect::May(x) => could_add_mana(x),
        Effect::If {
            then, otherwise, ..
        } => could_add_mana(then) || otherwise.as_deref().is_some_and(could_add_mana),
        _ => false,
    }
}

/// The `Keywords` bit of a keyword the engine runs (CR 702); `None` for
/// the ones with a value (kicker, protection) or that a later plan brings.
pub(super) fn keyword_bit(k: &Keyword) -> Option<Keywords> {
    Some(match k {
        Keyword::Deathtouch => Keywords::DEATHTOUCH,
        Keyword::Defender => Keywords::DEFENDER,
        Keyword::DoubleStrike => Keywords::DOUBLE_STRIKE,
        Keyword::FirstStrike => Keywords::FIRST_STRIKE,
        Keyword::Flash => Keywords::FLASH,
        Keyword::Flying => Keywords::FLYING,
        Keyword::Haste => Keywords::HASTE,
        Keyword::Hexproof => Keywords::HEXPROOF,
        Keyword::Indestructible => Keywords::INDESTRUCTIBLE,
        Keyword::Lifelink => Keywords::LIFELINK,
        Keyword::Menace => Keywords::MENACE,
        Keyword::Reach => Keywords::REACH,
        Keyword::Shroud => Keywords::SHROUD,
        Keyword::SplitSecond => Keywords::SPLIT_SECOND,
        Keyword::Trample => Keywords::TRAMPLE,
        Keyword::Vigilance => Keywords::VIGILANCE,
        _ => return None,
    })
}

/// The words of a value's variant name, from its `Debug` form
/// (`CounterAndExile(..)` → "counter and exile"), for refusals.
pub(super) fn words(value: &impl fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{value:?}")
        .chars()
        .take_while(char::is_ascii_alphanumeric)
    {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The symbols of `cost`, or why they can't be paid yet (snow, plan E4).
pub(super) fn mana_shape(cost: &ManaCost) -> Result<ManaShape, String> {
    cost.symbols()
        .iter()
        .map(|s| {
            ManaSym::parse(s).ok_or_else(|| match s {
                // CR 107.4h
                ManaSymbol::Snow => format!("mana cost {cost}: snow symbols (plan E4)"),
                _ => format!("mana cost {cost}: non-tournament symbols"),
            })
        })
        .collect()
}

/// What remains to pay of `cost` (CR 202.1a) when it has no open symbol or X,
/// or why it can't be paid yet: an effect's cost with them is plan E4.
pub(super) fn cost_req(cost: &ManaCost) -> Result<CostReq, String> {
    let shape = mana_shape(cost)?;
    let why = |what: &str| Err(format!("mana cost {cost}: {what}"));
    for s in &shape {
        match s {
            ManaSym::Generic(_) | ManaSym::Colored(_) | ManaSym::Colorless => {}
            // CR 107.3
            ManaSym::X => return why("X (plan E4)"),
            // CR 107.4e
            ManaSym::Hybrid(..) | ManaSym::TwoHybrid(_) | ManaSym::ColorlessHybrid(_) => {
                return why("hybrid symbols (plan E4)");
            }
            // CR 107.4f
            ManaSym::Phyrexian(_) | ManaSym::HybridPhyrexian(..) => {
                return why("Phyrexian symbols (plan E4)");
            }
        }
    }
    Ok(requirement(&shape, 0, &[]).0)
}

#[cfg(test)]
mod tests {
    use mettle_cards::ir::{self, Ability, Keyword};
    use mettle_types::{CardType, Color, Colors, Supertype};
    use smallvec::SmallVec;

    use crate::ZoneId;
    use crate::card::effect::{
        Cond, Dest, DiscardSel, DynMana, Eff, ManaCount, ObjRef, ObjSet, PlayerSel, Qty, Recipient,
    };
    use crate::card::filter::{Filter, Rel, TargetKind, TargetSpec};
    use crate::card::lower_effect::lower_cost;
    use crate::card::{
        AbilityRef, AbilitySlot, AbilityZone, CardInput, CardPool, Keywords, Names, Replacement,
        RuleStatic, SpellDef, StaticKinds, StepName, TriggerKinds, TriggerWhen, TriggeredDef,
        supertype_bit, type_bit,
    };
    use crate::cost::{CostPart as Part, CostShape, ManaShape, ManaSym, requirement};
    use crate::ids::{DefId, PlayerId};
    use crate::procs::escapes::{DOOMSDAY, TAINTED_PACT};
    use crate::state::PlayerRule;
    use crate::testing::{
        BLAST, BOLT, INSIGHT, MOUNTAIN, MURDER, PLAINS, RENEWAL, STUDY, WALL, card, damage_any,
        def, def_a, def_b, def_e4b, def_e4d, def_e4e, def_e4g, e3, e3b, e4a, e4b, e4d, e4e,
        e4e_with, e4g, extra, extra_def, gain_life, keyword, land, luck_land, main_phase_in, put,
        spells, synthetic, synthetic_cards, synthetic_input, synthetic_mana, tap_for,
    };

    fn spell_of(name: &str) -> SpellDef {
        e3().get(def(name))
            .front()
            .spell
            .clone()
            .unwrap_or_else(|| panic!("{name} has no spell"))
    }

    fn reason(input: CardInput) -> String {
        CardPool::from_inputs(&[input])
            .err()
            .map(|e| e.reason)
            .unwrap_or_else(|| panic!("it lowered"))
    }

    #[test] // decided 9 to 11 of plan E4f
    fn the_commander_cards_lower() {
        let names = [
            "Test Commander",
            "Test Titan",
            "Test Partner Red",
            "Test Partner Blue",
            "Test Tower",
            "Test Guardianship",
        ];
        let pool = CardPool::from_inputs(&names.map(synthetic)).unwrap_or_else(|e| panic!("{e}"));
        // CR 702.124a: partner does nothing in a game; haste is a keyword.
        for name in ["Test Partner Red", "Test Partner Blue"] {
            let id = pool.by_name(name).unwrap_or_else(|| panic!("no {name}"));
            assert_eq!(pool.get(id).front().keywords, Keywords::HASTE);
        }
        // CR 903.4: the Tower's mana is worked out from the identity.
        let tower = pool
            .by_name("Test Tower")
            .unwrap_or_else(|| panic!("no tower"));
        let [m] = pool.get(tower).front().mana_abilities.as_slice() else {
            panic!("Test Tower has one mana ability");
        };
        assert_eq!(
            m.effect,
            Eff::AddManaDynamic {
                to: None,
                spec: DynMana::CommanderIdentity
            }
        );
        assert!(m.bags.is_empty() && m.tap_only && m.is_dynamic());
        // CR 903.3d
        let guard = pool
            .by_name("Test Guardianship")
            .unwrap_or_else(|| panic!("no guardianship"));
        let spell = pool.get(guard).front().spell.clone();
        let spell = spell.unwrap_or_else(|| panic!("no spell"));
        let [alt] = spell.alternatives.as_slice() else {
            panic!("alternatives: {:?}", spell.alternatives);
        };
        assert_eq!(alt.condition, Some(Cond::ControlCommander));
    }

    #[test] // decided 2 and 6 of plan E4g, CR 106.7, CR 607.2a
    fn the_e4g_mana_cards_lower() {
        let pool = e4g();
        let names = [
            "Test Orchard",
            "Test Cradle",
            "Test Chrome",
            "Test Amber",
            "Test Carpet",
        ];
        for (i, name) in names.iter().enumerate() {
            let id = DefId(142 + u32::try_from(i).unwrap_or_else(|e| panic!("{e}")));
            assert_eq!(pool.card_name(id), *name);
            assert_eq!(def_e4g(name), id);
        }
        assert_eq!(pool.card_name(DefId(141)), "Test Guardianship");
        assert!(pool.get(DefId(156)).is_token());
        // The one mana ability of each, Test Chrome's ability 1: {T} only,
        // its outcomes the game's to work out.
        let mana = |name: &str| {
            let face = pool.get(def_e4g(name)).front();
            let [m] = face.mana_abilities.as_slice() else {
                panic!("{name}: {:?}", face.mana_abilities);
            };
            assert!(m.tap_only && m.is_dynamic() && m.bags.is_empty(), "{name}");
            m.clone()
        };
        for name in ["Test Orchard", "Test Cradle", "Test Amber"] {
            assert_eq!(mana(name).slot, AbilitySlot::Printed(0), "{name}");
        }
        let chrome = mana("Test Chrome");
        assert_eq!(chrome.slot, AbilitySlot::Printed(1));
        let imprinted = pool
            .remember_name("imprinted")
            .unwrap_or_else(|| panic!("nothing remembers \"imprinted\""));
        assert_eq!(
            chrome.effect,
            Eff::AddManaDynamic {
                to: None,
                spec: DynMana::ColorOf(ObjRef::Remembered(imprinted))
            }
        );
        let Eff::AddManaDynamic {
            spec: DynMana::Times { per, .. },
            ..
        } = mana("Test Cradle").effect
        else {
            panic!("Test Cradle adds no mana times a count");
        };
        assert_eq!(per, [0, 0, 0, 0, 1, 0]);
        // S11: the Carpet's trigger adds as much as a count of P1's target.
        let carpet = pool.get(def_e4g("Test Carpet")).front();
        assert!(carpet.mana_abilities.is_empty());
        let [t] = carpet.triggered.as_slice() else {
            panic!("{:?}", carpet.triggered);
        };
        assert_eq!(t.cond, Some(Cond::UnusedThisTurn));
        let Eff::May(add) = &t.effect else {
            panic!("{:?}", t.effect);
        };
        let Eff::AddManaX {
            kind: ManaCount::AnyOneColor,
            amount: Qty::CountOf { filter, controller },
            ..
        } = &**add
        else {
            panic!("{add:?}");
        };
        assert_eq!(*controller, PlayerSel::Target(0));
        assert_eq!((filter.controller, filter.subtypes.len()), (None, 1));
    }

    #[test] // decided 2 and 7 of plan E4g, CR 106.6, CR 605.1a
    fn the_restricted_mana_card_lowers() {
        let pool = e4g();
        assert_eq!(pool.card_name(DefId(152)), "Test Burrower");
        assert_eq!(def_e4g("Test Burrower"), DefId(152));
        let face = pool.get(DefId(152)).front();
        let [plain, marked] = face.mana_abilities.as_slice() else {
            panic!("{:?}", face.mana_abilities);
        };
        // {T}: Add {C}: a payment source, with no restriction.
        assert!(plain.tap_only && plain.restriction.is_none());
        // The second: any color, spent only on legendary spells, which it
        // makes uncounterable; never a payment source.
        assert_eq!(marked.slot, AbilitySlot::Printed(1));
        assert!(!marked.tap_only && !marked.is_dynamic());
        assert_eq!(marked.bags.len(), 5);
        let Some(r) = &marked.restriction else {
            panic!("no restriction");
        };
        assert_eq!(
            r.spells,
            Filter {
                supertypes: supertype_bit(Supertype::Legendary),
                ..Filter::default()
            }
        );
        assert!(r.uncounterable);
        // The mana the effect adds carries no restriction of its own.
        assert!(matches!(marked.effect, Eff::AddMana { .. }));
    }

    #[test] // CR 106.6, decided 7 of plan E4g: only a mana ability's whole effect
    fn restricted_mana_lowers_only_as_a_mana_abilitys_whole_effect() {
        let restricted = |uncounterable| ir::Effect::AddMana {
            mana: ir::ManaSpec::AnyColor(ir::Quantity::Fixed(1)),
            spend_only_on: Some(ir::ObjectFilter::default()),
            uncounterable,
            to: None,
        };
        // Inside a sequence of a mana ability.
        let mut nested = synthetic_mana("Test Burrower");
        let Some(Ability::Activated(a)) = nested.faces[0].abilities.get_mut(1) else {
            panic!("Test Burrower's second ability is not activated");
        };
        a.effect = ir::Effect::Seq(vec![restricted(false)]);
        assert_eq!(reason(nested), "ability 1: restricted mana (plan E4)");
        // An uncounterable rider without a restriction.
        let mut rider = synthetic_mana("Test Burrower");
        let Some(Ability::Activated(a)) = rider.faces[0].abilities.get_mut(1) else {
            panic!("Test Burrower's second ability is not activated");
        };
        a.effect = ir::Effect::AddMana {
            mana: ir::ManaSpec::AnyColor(ir::Quantity::Fixed(1)),
            spend_only_on: None,
            uncounterable: true,
            to: None,
        };
        assert_eq!(reason(rider), "ability 1: restricted mana (plan E4)");
        // An activated ability that isn't a mana ability (it targets).
        let mut targeted = synthetic_mana("Test Burrower");
        let Some(Ability::Activated(a)) = targeted.faces[0].abilities.get_mut(1) else {
            panic!("Test Burrower's second ability is not activated");
        };
        a.targets = vec![ir::TargetSpec {
            what: ir::TargetKind::Player(ir::PlayerRel::Any),
            up_to: None,
        }];
        a.effect = restricted(true);
        assert_eq!(reason(targeted), "ability 1: restricted mana (plan E4)");
    }

    #[test] // CR 103.6, decided 2 and 8 of plan E4g
    fn the_opening_hand_card_lowers() {
        let pool = e4g();
        assert_eq!(pool.card_name(DefId(153)), "Test Caverns");
        assert_eq!(def_e4g("Test Caverns"), DefId(153));
        let face = pool.get(DefId(153)).front();
        let [action] = face.opening_hand.as_slice() else {
            panic!("{:?}", face.opening_hand);
        };
        assert_eq!(action.slot, AbilitySlot::Printed(0));
        assert!(action.not_starting_player);
        // It moves itself, puts a luck counter on itself, then exiles one
        // card its controller chooses from their hand.
        let Eff::Seq(steps) = &action.effect else {
            panic!("{:?}", action.effect);
        };
        let [
            Eff::Move {
                what: ObjSet::One(ObjRef::This),
                to: Dest::Battlefield,
            },
            Eff::PutCounters {
                what: ObjSet::One(ObjRef::This),
                counter,
                amount: Qty::Fixed(1),
            },
            Eff::Exile {
                what: ObjSet::ChosenFrom { count: 1, .. },
                face_down: false,
                remember: None,
            },
        ] = &steps[..]
        else {
            panic!("{steps:?}");
        };
        assert_eq!(counter.name(), "luck");
        // Its mana ability is ability 1, whose mana a luck counter picks.
        let [m] = face.mana_abilities.as_slice() else {
            panic!("{:?}", face.mana_abilities);
        };
        assert_eq!(m.slot, AbilitySlot::Printed(1));
        assert!(m.tap_only && m.is_dynamic());
        // A second action from an opening hand is refused.
        let mut twice = synthetic_mana("Test Caverns");
        let first = twice.faces[0].abilities[0].clone();
        twice.faces[0].abilities.push(first);
        assert_eq!(
            reason(twice),
            "ability 2: a second opening-hand action (plan E4)"
        );
    }

    #[test] // decided 6 of plan E4g: a condition picks the mana (CR 106.7)
    fn a_conditional_mana_land_lowers() {
        let pool =
            CardPool::from_inputs(&[luck_land("Test Luck Land")]).unwrap_or_else(|e| panic!("{e}"));
        let face = pool.get(DefId(0)).front();
        let [m] = face.mana_abilities.as_slice() else {
            panic!("{:?}", face.mana_abilities);
        };
        assert!(m.tap_only && m.is_dynamic() && m.bags.is_empty());
        assert!(matches!(m.effect, Eff::If { .. }), "{:?}", m.effect);
    }

    #[test] // CR 614.1c, decided 11 of plan E4f
    fn battlefield_tapped_lowers() {
        let input = card(
            "Test Fetcher",
            "{G}",
            "Sorcery",
            None,
            vec![Ability::Spell(ir::SpellAbility {
                targets: Vec::new(),
                effect: ir::Effect::Move {
                    what: ir::ObjectSet::One(ir::ObjectRef::This),
                    to: ir::Destination::BattlefieldTapped,
                    under_owners: false,
                },
                alternative_costs: Vec::new(),
                additional_costs: Vec::new(),
                per_extra_target: Vec::new(),
                cost_reduction: None,
            })],
        );
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        let spell = pool.get(DefId(0)).front().spell.clone();
        let effect = spell.unwrap_or_else(|| panic!("no spell")).effect;
        assert!(
            matches!(
                effect,
                Eff::Move {
                    to: Dest::BattlefieldTapped,
                    ..
                }
            ),
            "{effect:?}"
        );
    }

    fn creature_filter() -> Filter {
        Filter {
            types: type_bit(CardType::Creature),
            ..Filter::default()
        }
    }

    #[test]
    fn the_e2_cards_lower() {
        let pool = spells();
        assert_eq!(pool.len(), 13);
        let face = |d| &pool.get(d).faces()[0];
        assert_eq!(face(WALL).spell, None);
        assert!(face(WALL).keywords.has(Keywords::DEFENDER));
        assert_eq!((face(WALL).power, face(WALL).toughness), (Some(0), Some(4)));
        let spell = |d| {
            face(d)
                .spell
                .clone()
                .unwrap_or_else(|| panic!("{d:?} has no spell"))
        };
        let bolt = spell(BOLT);
        assert_eq!(bolt.targets[0].kind, TargetKind::Any);
        assert_eq!(
            bolt.effect,
            Eff::DealDamage {
                to: Recipient::Target(0),
                amount: Qty::Fixed(3)
            }
        );
        let murder = spell(MURDER);
        assert_eq!(
            murder.targets[0].kind,
            TargetKind::Object(creature_filter())
        );
        assert_eq!(murder.effect, Eff::Destroy(ObjSet::One(ObjRef::Target(0))));
        let study = spell(STUDY);
        assert!(study.targets.is_empty());
        assert_eq!(
            study.effect,
            Eff::Draw {
                who: PlayerSel::You,
                amount: Qty::Fixed(3)
            }
        );
        assert_eq!(
            spell(INSIGHT).effect,
            Eff::Draw {
                who: PlayerSel::You,
                amount: Qty::Fixed(2)
            }
        );
        assert_eq!(
            spell(RENEWAL).effect,
            Eff::GainLife {
                who: PlayerSel::You,
                amount: Qty::Fixed(4)
            }
        );
        let req = |d| {
            face(d)
                .cost
                .as_ref()
                .map(|m| requirement(m, 0, &[]).0)
                .unwrap_or_else(|| panic!("{d:?} has no cost"))
        };
        assert_eq!(req(BLAST).total(), 3);
        assert_eq!(req(RENEWAL).colored, [1, 0, 0, 0, 0]);
    }

    /// The front face of `name` in the E4e pool.
    fn e4e_face(name: &str) -> crate::card::FaceDef {
        e4e().get(def_e4e(name)).front().clone()
    }

    /// The number of the remembered name `name` in the E4e pool.
    fn remembered(name: &str) -> u8 {
        e4e()
            .remember_name(name)
            .unwrap_or_else(|| panic!("nothing remembers {name:?}"))
    }

    #[test] // plan E4e decided 2
    fn the_e4e_cards_lower() {
        // 136 inputs, then the five tokens.
        assert_eq!(e4e().len(), 141);
        for (i, name) in [
            "Test Sentinel",
            "Test Scepter",
            "Test Mimic",
            "Test Overseer",
            "Test Shelter",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(def_e4e(name), DefId(131 + i as u32), "{name}");
        }

        // CR 603.2: the first spell each turn.
        let sentinel = e4e_face("Test Sentinel");
        assert!(matches!(
            sentinel.triggered.as_slice(),
            [TriggeredDef {
                when: TriggerWhen::Cast {
                    by: Rel::Opponent,
                    first_each_turn: true,
                    ..
                },
                ..
            }]
        ));

        // CR 607.2a, CR 707.12, CR 608.2g
        let (i, c) = (remembered("imprinted"), remembered("copy"));
        let scepter = e4e_face("Test Scepter");
        let Some(Eff::May(exile)) = scepter.triggered.first().map(|t| &t.effect) else {
            panic!("{:?}", scepter.triggered);
        };
        assert!(
            matches!(&**exile, Eff::Exile { remember: Some(n), face_down: false, .. } if *n == i),
            "{exile:?}"
        );
        let Some(Eff::May(activated)) = scepter.activated.first().map(|a| &a.effect) else {
            panic!("{:?}", scepter.activated);
        };
        let Eff::Seq(steps) = &**activated else {
            panic!("{activated:?}");
        };
        assert_eq!(
            steps.as_ref(),
            [
                Eff::CopyCard {
                    what: ObjSet::One(ObjRef::Remembered(i)),
                    remember: c
                },
                Eff::May(Box::new(Eff::Cast(ObjSet::One(ObjRef::Remembered(c))))),
            ]
        );

        // CR 707.5, CR 707.9
        let mimic = e4e_face("Test Mimic");
        let [r] = mimic.replacements() else {
            panic!("{:?}", mimic.replacements());
        };
        let Replacement::EnterInstead(Eff::EnterAsCopy { of, except }) = &r.kind else {
            panic!("{r:?}");
        };
        assert_eq!(*of, creature_filter());
        let illusion = e4e()
            .subtype_id("Illusion")
            .unwrap_or_else(|| panic!("no Illusion"));
        assert_eq!(except.subtypes.as_slice(), [illusion]);
        // The old engine's hidden index: after the one printed ability.
        assert_eq!(except.granted.as_slice(), [AbilitySlot::Granted(1)]);
        assert_eq!(AbilitySlot::Granted(1).number(), 2);
        let [granted] = mimic.granted() else {
            panic!("{:?}", mimic.granted());
        };
        assert_eq!(granted.slot, AbilitySlot::Granted(1));
        assert!(matches!(granted.when, TriggerWhen::BecomesTarget { .. }));
        assert!(mimic.triggered.is_empty());
        let at = |slot| AbilityRef {
            card: def_e4e("Test Mimic"),
            face: 0,
            slot,
        };
        assert_eq!(
            e4e().triggered_ability(at(AbilitySlot::Granted(1))),
            Some(granted)
        );
        assert_eq!(e4e().triggered_ability(at(AbilitySlot::Printed(0))), None);
        // A game with the card detects its granted trigger (decided 5).
        assert!(
            e4e()
                .get(def_e4e("Test Mimic"))
                .trigger_kinds()
                .has(TriggerKinds::BECOMES_TARGET)
        );

        // CR 723.2, CR 607.2a, CR 702.8a
        let overseer = e4e_face("Test Overseer");
        let rules: Vec<_> = overseer.statics().iter().map(|s| s.rule.clone()).collect();
        assert_eq!(
            rules,
            [
                RuleStatic::ControlSearches,
                RuleStatic::PlayExiled { any_color: true }
            ]
        );
        assert!(overseer.replacements().is_empty());
        assert_eq!(overseer.search_exile(), Some(remembered("found")));
        assert!(overseer.keywords.has(Keywords::FLASH));

        // CR 611.2a, CR 702.26
        let shelter = e4e_face("Test Shelter");
        let Some(Eff::Seq(steps)) = shelter.spell.map(|s| s.effect) else {
            panic!("Test Shelter is a sequence");
        };
        let rule = |rule| Eff::PlayerRule {
            who: PlayerSel::You,
            rule,
            until_end_of_turn: false,
        };
        assert_eq!(
            steps.as_ref(),
            [
                rule(PlayerRule::LifeCantChange),
                rule(PlayerRule::ProtectionFromEverything),
                Eff::PhaseOut(ObjSet::All(Filter {
                    controller: Some(Rel::You),
                    ..Filter::default()
                })),
                Eff::Exile {
                    what: ObjSet::One(ObjRef::This),
                    face_down: false,
                    remember: None
                },
            ]
        );
    }

    #[test] // CR 202.3: a mana value limit on what is chosen, judged by `matches`
    fn a_chosen_from_set_takes_a_mana_value_limit() {
        let face = e4e_face("Test Scepter");
        let Some(Eff::May(exile)) = face.triggered.first().map(|t| &t.effect) else {
            panic!("{:?}", face.triggered);
        };
        let Eff::Exile {
            what: ObjSet::ChosenFrom { filter, .. },
            ..
        } = &**exile
        else {
            panic!("{exile:?}");
        };
        assert_eq!(filter.max_mana_value, Some(2));
        let mut g = main_phase_in(e4e(), 2, vec![PLAINS; 10]);
        let p = PlayerId(0);
        let scepter = put(&mut g, def_e4e("Test Scepter"), p, ZoneId::Hand(p));
        let fits = |max| {
            let f = Filter {
                max_mana_value: Some(max),
                ..Filter::default()
            };
            g.matches(&f, scepter, p, None)
        };
        // Its cost is {2}.
        assert!(fits(2) && !fits(1));
    }

    #[test] // decided 5: one table of names, numbered as they first appear
    fn remember_names_are_shared_by_a_cards_abilities() {
        let (i, c) = (remembered("imprinted"), remembered("copy"));
        assert_eq!((i, c, remembered("found")), (0, 1, 2));
        assert_eq!(e4e().remember_name("nothing"), None);
        let scepter = e4e_face("Test Scepter");
        let Some(Eff::May(exile)) = scepter.triggered.first().map(|t| &t.effect) else {
            panic!("{:?}", scepter.triggered);
        };
        assert!(matches!(&**exile, Eff::Exile { remember: Some(n), .. } if *n == i));
        let Some(Eff::May(activated)) = scepter.activated.first().map(|a| &a.effect) else {
            panic!("{:?}", scepter.activated);
        };
        assert!(matches!(
            activated.child(0),
            Some(Eff::CopyCard {
                what: ObjSet::One(ObjRef::Remembered(n)),
                remember
            }) if *n == i && *remember == c
        ));
    }

    #[test] // decided 3, decided 7
    fn static_kinds_of_the_e4e_cards() {
        assert_eq!(
            e4e().get(def_e4e("Test Overseer")).static_kinds(),
            StaticKinds::SEARCH_CONTROL.with(StaticKinds::PLAY_EXILED)
        );
        let pool = e4e_with(
            "- name: Test Ward Stone\n  cost: \"{1}\"\n  types: Artifact\n  abilities:\n    - static: { effect: { player_rule: { who: you, rule: protection_from_everything } } }\n",
        );
        let stone = pool.get(DefId(136));
        assert_eq!(stone.static_kinds(), StaticKinds::PLAYER_RULES);
        assert_eq!(
            stone.front().statics()[0].rule,
            RuleStatic::Player {
                who: Rel::You,
                rule: PlayerRule::ProtectionFromEverything
            }
        );
    }

    #[test] // decided 2
    fn every_e3_card_lowers() {
        let pool = e3();
        assert_eq!(pool.len(), 44);
        assert_eq!(pool.card_name(DefId(12)), "Test Renewal");
        assert_eq!(pool.card_name(DefId(13)), "Test Tutor");
        assert_eq!(pool.card_name(DefId(41)), "Test Tuck");
        assert_eq!(pool.card_name(DefId(42)), "Parity Doomsday");
        assert_eq!(pool.card_name(DefId(43)), "Parity Pact");
        // Decided 13: the procedure's name is looked up as the card lowers.
        assert_eq!(spell_of("Parity Pact").effect, Eff::Escape(TAINTED_PACT));
        assert!(matches!(
            &spell_of("Parity Doomsday").effect,
            Eff::Seq(s) if s.first() == Some(&Eff::Escape(DOOMSDAY))
        ));
        // CR 110.4: permanents without a spell ability (CR 113.3a).
        for (name, t) in [
            ("Test Enchantment", CardType::Enchantment),
            ("Test Blade", CardType::Artifact),
        ] {
            let face = pool.get(def(name)).front();
            assert_eq!(face.spell, None, "{name}");
            assert!(face.has_type(t), "{name}");
        }
    }

    #[test] // design §5.3: no strings at run time
    fn lowering_compiles_strings_away() {
        let Eff::Seq(seeker) = spell_of("Test Land Seeker").effect else {
            panic!("Test Land Seeker is a sequence");
        };
        let Eff::Search { filter, .. } = &seeker[0] else {
            panic!("Test Land Seeker searches first: {:?}", seeker[0]);
        };
        assert_eq!(
            *filter,
            Filter {
                types: type_bit(CardType::Land),
                supertypes: supertype_bit(Supertype::Basic),
                ..Filter::default()
            }
        );
        let Eff::Seq(consult) = spell_of("Test Consult").effect else {
            panic!("Test Consult is a sequence");
        };
        assert_eq!(consult[0], Eff::ChooseName { store: 0 });
        let Eff::RevealUntil { filter, .. } = &consult[2] else {
            panic!("Test Consult reveals last: {:?}", consult[2]);
        };
        assert_eq!(
            *filter,
            Filter {
                named: Some(0),
                ..Filter::default()
            }
        );
        let Eff::Unless { cost, .. } = spell_of("Test Tax").effect else {
            panic!("Test Tax is an unless");
        };
        assert_eq!(
            cost,
            CostShape {
                mana: ManaShape::from_slice(&[ManaSym::Generic(2)]),
                mana_times: None,
                parts: SmallVec::new(),
            }
        );
        let bags = |name: &str| match spell_of(name).effect {
            Eff::AddMana { to: None, bags } => bags.to_vec(),
            other => panic!("{name} adds mana: {other:?}"),
        };
        assert_eq!(bags("Test Ritual"), [[0, 0, 3, 0, 0, 0]]);
        assert_eq!(
            bags("Test Prism"),
            [
                [1, 0, 0, 0, 0, 0],
                [0, 1, 0, 0, 0, 0],
                [0, 0, 1, 0, 0, 0],
                [0, 0, 0, 1, 0, 0],
                [0, 0, 0, 0, 1, 0]
            ]
        );
        assert_eq!(
            spell_of("Test Pierce").targets[0].kind,
            TargetKind::Spell(Filter {
                not_types: type_bit(CardType::Creature),
                ..Filter::default()
            })
        );
    }

    #[test] // decided 3: the old engine's `effects.rs` child numbering
    fn child_numbering_follows_the_old_engine() {
        let bargain = spell_of("Test Bargain").effect;
        assert!(matches!(bargain, Eff::IfDoes { .. }), "{bargain:?}");
        assert!(matches!(bargain.child(0), Some(Eff::Discard { .. })));
        assert!(matches!(bargain.child(1), Some(Eff::Draw { .. })));
        assert_eq!(bargain.child(2), None);
        let ascension = spell_of("Test Ascension").effect;
        assert!(matches!(ascension, Eff::If { .. }), "{ascension:?}");
        assert_eq!(ascension.child(0), Some(&Eff::WinGame(PlayerSel::You)));
        let command = spell_of("Test Command").effect;
        assert!(matches!(
            command.child(1),
            Some(Eff::Draw {
                who: PlayerSel::Target(1),
                ..
            })
        ));
    }

    #[test] // CR 700.2a, CR 601.2c: only the chosen modes' targets
    fn mode_masks_name_the_slots_each_mode_uses() {
        assert_eq!(
            spell_of("Test Command").mode_masks.as_slice(),
            [0b01, 0b10, 0]
        );
        assert_eq!(spell_of("Test Charm").mode_masks.as_slice(), [0b1, 0]);
        assert!(spell_of("Test Bolt").mode_masks.is_empty());
    }

    #[test] // decided 3
    fn unsupported_ir_names_the_plan_that_brings_it() {
        // Plan E4: what is left. The shapes E4d runs (a pump, a copy of a
        // spell, an anthem) lower; these still don't.
        let made_up = |ability| card("Test Made Up", "{1}", "Enchantment", None, vec![ability]);
        let granted = ir::StaticEffect::Grant {
            affected: ir::ObjectFilter::default(),
            keyword: Keyword::Flying,
        };
        let grant = reason(made_up(Ability::Static(ir::StaticAbility {
            effect: granted,
            condition: None,
        })));
        assert_eq!(grant, "ability 0: static ability grant (plan E4)");
        let spell = |effect| {
            card(
                "Test Made Up",
                "{1}",
                "Sorcery",
                None,
                vec![Ability::Spell(ir::SpellAbility {
                    targets: Vec::new(),
                    effect,
                    alternative_costs: Vec::new(),
                    additional_costs: Vec::new(),
                    per_extra_target: Vec::new(),
                    cost_reduction: None,
                })],
            )
        };
        let exchange = spell(ir::Effect::ExchangeControl {
            a: ir::ObjectRef::This,
            b: ir::ObjectRef::This,
            otherwise: None,
        });
        assert_eq!(
            reason(exchange),
            "ability 0: effect exchange control (plan E4)"
        );
        let storm = spell(ir::Effect::CopySpell {
            what: ir::ObjectSet::One(ir::ObjectRef::This),
            new_targets: false,
            count: Some(ir::Quantity::Fixed(2)),
            controller: None,
        });
        let storm = reason(storm);
        assert!(
            storm.ends_with("(plan E4)") && storm.contains("count"),
            "{storm}"
        );
    }

    #[test] // CR 702.6a, L1: equip numbers after the printed abilities
    fn equip_numbers_after_the_printed_abilities() {
        let pool = e4d();
        let sword = pool.get(def_e4d("Test Sword")).front();
        let [equip] = sword.activated.as_slice() else {
            panic!(
                "Test Sword has {} activated abilities",
                sword.activated.len()
            );
        };
        // The bonus and the keyword are printed abilities 0 and 1; equip
        // follows them, shown as "ability 3".
        assert_eq!(equip.slot, AbilitySlot::Keyword(2));
        assert_eq!(equip.slot.number(), 3);
        // Ward comes after equip (storm, cumulative upkeep, equip, ward).
        let warded = card(
            "Test Warded Sword",
            "{1}",
            "Artifact — Equipment",
            None,
            vec![
                keyword(Keyword::Equip(vec![ir::CostPart::Mana("{2}".into())])),
                keyword(Keyword::Ward(vec![ir::CostPart::Mana("{1}".into())])),
            ],
        );
        let pool = CardPool::from_inputs(&[warded]).unwrap_or_else(|e| panic!("{e}"));
        let face = pool.get(DefId(0)).front();
        assert_eq!(face.activated[0].slot, AbilitySlot::Keyword(2));
        assert_eq!(face.triggered[0].slot, AbilitySlot::Keyword(3));
    }

    #[test] // CR 702.6a: the old engine's equip has one cost
    fn an_equip_with_two_costs_is_refused() {
        let two = vec![
            ir::CostPart::Mana("{1}".into()),
            ir::CostPart::PayLife(ir::Quantity::Fixed(1)),
        ];
        let input = card(
            "Test Greedy Sword",
            "{1}",
            "Artifact — Equipment",
            None,
            vec![keyword(Keyword::Equip(two))],
        );
        assert_eq!(
            reason(input),
            "ability 0: equip with other than one cost part (plan E4)"
        );
    }

    #[test] // J12: the cost, the outcomes and tap_only of each mana ability
    fn mana_abilities_lower_with_their_costs() {
        let pool = e3b();
        let mana = |name: &str| pool.get(def_b(name)).front().mana_abilities().to_vec();
        let cost = |mana: &[ManaSym], parts: &[Part]| CostShape {
            mana: ManaShape::from_slice(mana),
            mana_times: None,
            parts: parts.iter().cloned().collect(),
        };
        for name in ["Test Rock", "Test Tomb"] {
            let [m] = mana(name).try_into().unwrap_or_else(|_| panic!("{name}"));
            assert!(m.tap_only, "{name}");
            assert_eq!(m.bags.as_slice(), [[0, 0, 0, 0, 0, 2]], "{name}");
            assert_eq!(m.cost, cost(&[], &[Part::Tap]), "{name}");
            assert_eq!(m.slot, AbilitySlot::Printed(0), "{name}");
        }
        let [rock] = mana("Test Rock").try_into().unwrap_or_else(|_| panic!());
        assert_eq!(
            rock.effect,
            Eff::AddMana {
                to: None,
                bags: SmallVec::from_slice(&[[0, 0, 0, 0, 0, 2]])
            }
        );
        // Tomb's damage is part of its effect, and still no choice.
        let [tomb] = mana("Test Tomb").try_into().unwrap_or_else(|_| panic!());
        let Eff::Seq(steps) = &tomb.effect else {
            panic!("{:?}", tomb.effect);
        };
        assert!(matches!(steps[1], Eff::DealDamage { .. }));
        let five = [
            [1, 0, 0, 0, 0, 0],
            [0, 1, 0, 0, 0, 0],
            [0, 0, 1, 0, 0, 0],
            [0, 0, 0, 1, 0, 0],
            [0, 0, 0, 0, 1, 0],
        ];
        for (name, parts) in [
            (
                "Test Petal",
                vec![Part::Tap, Part::Sacrifice(ObjSet::One(ObjRef::This))],
            ),
            (
                "Test Confluence",
                vec![Part::Tap, Part::PayLife(Qty::Fixed(1))],
            ),
        ] {
            let [m] = mana(name).try_into().unwrap_or_else(|_| panic!("{name}"));
            assert!(!m.tap_only, "{name}");
            assert_eq!(m.bags.as_slice(), five, "{name}");
            assert_eq!(m.cost, cost(&[], &parts), "{name}");
        }
        let [signet] = mana("Test Signet").try_into().unwrap_or_else(|_| panic!());
        assert!(!signet.tap_only);
        assert_eq!(signet.bags.as_slice(), [[1, 1, 0, 0, 0, 0]]);
        assert_eq!(signet.cost, cost(&[ManaSym::Generic(1)], &[Part::Tap]));
        // CR 305.6: a basic land type's mana ability.
        let [mountain] = pool
            .get(MOUNTAIN)
            .front()
            .mana_abilities()
            .to_vec()
            .try_into()
            .unwrap_or_else(|_| panic!());
        assert!(mountain.tap_only);
        assert_eq!(mountain.cost, cost(&[], &[Part::Tap]));
        assert_eq!(mountain.bags.as_slice(), [[0, 0, 0, 1, 0, 0]]);
    }

    #[test] // decided 1: plan E3b is done; what is left is plan E4's
    fn no_refusal_names_plan_e3b() {
        let mut refused = 0;
        // Every synthetic card lowers since plan E4f's Task 2, so a card
        // that doesn't is made here.
        let partner = keyword(Keyword::PartnerWith("Test Twin".into()));
        let made = land("Test Refused", "Land", vec![partner]);
        for input in synthetic_cards().iter().map(synthetic_input).chain([made]) {
            let Err(e) = CardPool::from_inputs(&[input]) else {
                continue;
            };
            refused += 1;
            assert!(
                e.reason.ends_with("(plan E4)") || !e.reason.contains("(plan "),
                "{}: {}",
                e.name,
                e.reason
            );
        }
        assert_eq!(refused, 1, "only the made-up card is refused");
    }

    #[test] // J12, Task 3 review: X and open symbols in a payment frame are plan E4's
    fn costs_with_open_symbols_are_refused_for_plan_e4() {
        let mana_ability = |cost: &str| {
            let mut ability = tap_for("{C}");
            if let Ability::Activated(a) = &mut ability {
                a.cost = vec![ir::CostPart::Mana(cost.into()), ir::CostPart::Tap];
            }
            reason(land("Test Gate", "Land", vec![ability]))
        };
        for cost in ["{X}", "{W/U}", "{W/P}"] {
            assert_eq!(
                mana_ability(cost),
                "ability 0: a mana ability's cost with X, hybrid or Phyrexian symbols (plan E4)",
                "{cost}"
            );
        }
        let unless = |cost: &str| {
            let effect = ir::Effect::Unless {
                payer: ir::PlayerRef::You,
                cost: vec![ir::CostPart::Mana(cost.into())],
                effect: Box::new(ir::Effect::GainLife {
                    who: ir::PlayerRef::You,
                    amount: ir::Quantity::Fixed(1),
                }),
            };
            let ability = Ability::Spell(ir::SpellAbility {
                targets: Vec::new(),
                effect,
                alternative_costs: Vec::new(),
                additional_costs: Vec::new(),
                per_extra_target: Vec::new(),
                cost_reduction: None,
            });
            reason(card(
                "Test Tax Collector",
                "{U}",
                "Instant",
                None,
                vec![ability],
            ))
        };
        assert_eq!(unless("{X}"), "ability 0: mana cost {X}: X (plan E4)");
        assert_eq!(
            unless("{W/U}"),
            "ability 0: mana cost {W/U}: hybrid symbols (plan E4)"
        );
        assert_eq!(
            unless("{W/P}"),
            "ability 0: mana cost {W/P}: Phyrexian symbols (plan E4)"
        );
    }

    /// The lowered cost of ability `i` of the synthetic card `name`.
    fn lowered_cost(name: &str, i: usize) -> crate::cost::CostShape {
        let input = synthetic(name);
        let Some(Ability::Activated(a)) = input.faces[0].abilities.get(i) else {
            panic!("{name} has no activated ability {i}");
        };
        lower_cost(i, &a.cost, &mut Names::default()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test] // J6, decided 3
    fn costs_lower_to_parts_in_printed_order() {
        let fetch = lowered_cost("Test Fetch", 0);
        assert!(fetch.mana.is_empty());
        assert_eq!(
            fetch.parts.as_slice(),
            [
                Part::Tap,
                Part::PayLife(Qty::Fixed(1)),
                Part::Sacrifice(ObjSet::One(ObjRef::This))
            ]
        );
        let signet = lowered_cost("Test Signet", 0);
        assert_eq!(signet.mana.as_slice(), [ManaSym::Generic(1)]);
        assert_eq!(signet.parts.as_slice(), [Part::Tap]);
        // Mana symbols gather in front of the other parts (J6).
        let ir_parts = [
            ir::CostPart::Tap,
            ir::CostPart::Mana("{1}".into()),
            ir::CostPart::Untap,
            ir::CostPart::Mana("{W/U}{X}".into()),
            ir::CostPart::ExileFromGraveyard {
                count: 2,
                other: true,
            },
        ];
        let shape =
            lower_cost(0, &ir_parts, &mut Names::default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(shape.mana.len(), 3);
        assert_eq!(
            shape.parts.as_slice(),
            [
                Part::Tap,
                Part::Untap,
                Part::ExileFromGraveyard {
                    count: 2,
                    other: true
                }
            ]
        );
    }

    #[test] // J2, J3, J6, CR 118.9, CR 702.33a
    fn will_offering_and_kicker_bolt_lower() {
        let pool = CardPool::from_inputs(&[
            synthetic("Test Will"),
            synthetic("Test Offering"),
            synthetic("Test Kicker Bolt"),
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        let spell = |d: u32| {
            pool.get(DefId(d))
                .front()
                .spell
                .clone()
                .unwrap_or_else(|| panic!("no spell"))
        };
        // The kicker cost is {2}.
        let bolt = spell(2);
        assert_eq!(
            bolt.kicker,
            Some(CostShape {
                mana: ManaShape::from_slice(&[ManaSym::Generic(2)]),
                mana_times: None,
                parts: SmallVec::new(),
            })
        );
        assert!(matches!(
            bolt.effect,
            Eff::If {
                cond: Cond::Kicked,
                ..
            }
        ));
        // The alternative cost pays 1 life and exiles a blue card from hand.
        let will = spell(0);
        let [alt] = will.alternatives.as_slice() else {
            panic!("alternatives: {:?}", will.alternatives);
        };
        assert_eq!(alt.condition, None);
        assert!(alt.cost.mana.is_empty());
        assert_eq!(
            alt.cost.parts.as_slice(),
            [
                Part::PayLife(Qty::Fixed(1)),
                Part::ExileFromHand(Filter {
                    color: Some(Colors::single(Color::Blue)),
                    ..Filter::default()
                })
            ]
        );
        // The additional cost sacrifices a creature.
        let offering = spell(1);
        assert_eq!(offering.additional.parts.len(), 1);
        assert!(matches!(
            offering.additional.parts[0],
            Part::Sacrifice(ObjSet::ChosenFrom { count: 1, .. })
        ));
        assert!(offering.alternatives.is_empty() && offering.kicker.is_none());
    }

    #[test] // decided 1: what only E4's cards use
    fn cost_parts_for_e4_name_plan_e4() {
        let refused = |part: ir::CostPart| {
            lower_cost(0, &[part], &mut Names::default())
                .err()
                .unwrap_or_else(|| panic!("it lowered"))
        };
        for (part, what) in [
            (ir::CostPart::Loyalty(-3), "a loyalty cost"),
            (
                ir::CostPart::ManaRepeated {
                    mana: "{1}".into(),
                    times: ir::Quantity::Fixed(2),
                },
                "a repeated mana cost",
            ),
            (
                ir::CostPart::Exile {
                    what: ir::ObjectFilter::default(),
                    remember: "exiled".into(),
                },
                "exiling a permanent as a cost",
            ),
        ] {
            assert_eq!(refused(part), format!("ability 0: {what} (plan E4)"));
        }
        // Snow is plan E4 in a cost's mana too (CR 107.4h).
        assert_eq!(
            refused(ir::CostPart::Mana("{S}".into())),
            "ability 0: mana cost {S}: snow symbols (plan E4)"
        );
    }

    /// A one-spell card; `f` shapes its spell ability.
    fn spell_with(f: impl FnOnce(&mut ir::SpellAbility)) -> CardInput {
        let mut s = ir::SpellAbility {
            targets: Vec::new(),
            effect: ir::Effect::Draw {
                who: ir::PlayerRef::You,
                amount: ir::Quantity::Fixed(1),
            },
            alternative_costs: Vec::new(),
            additional_costs: Vec::new(),
            per_extra_target: Vec::new(),
            cost_reduction: None,
        };
        f(&mut s);
        card(
            "Test Moved",
            "{U}",
            "Sorcery",
            None,
            vec![Ability::Spell(s)],
        )
    }

    #[test] // J4, CR 107.3
    fn x_counts_and_x_mana_lower() {
        use crate::card::effect::ManaCount;
        let x = || ir::Quantity::Expr(ir::QuantityExpr::X);
        let lowered = |effect| {
            let pool = CardPool::from_inputs(&[spell_with(|s| s.effect = effect)])
                .unwrap_or_else(|e| panic!("{e}"));
            pool.get(DefId(0))
                .front()
                .spell
                .clone()
                .unwrap_or_else(|| panic!("no spell"))
                .effect
        };
        // "Draw X cards."
        let draw = lowered(ir::Effect::Draw {
            who: ir::PlayerRef::You,
            amount: x(),
        });
        assert!(matches!(draw, Eff::Draw { amount: Qty::X, .. }));
        // "Add X mana": of any one color, of any colors, colorless.
        for (spec, want) in [
            (ir::ManaSpec::AnyOneColor(x()), ManaCount::AnyOneColor),
            (ir::ManaSpec::AnyColor(x()), ManaCount::AnyColor),
            (ir::ManaSpec::Colorless(x()), ManaCount::Colorless),
        ] {
            let add = lowered(ir::Effect::AddMana {
                mana: spec,
                spend_only_on: None,
                uncounterable: false,
                to: None,
            });
            assert!(
                matches!(&add, Eff::AddManaX { to: None, kind, amount: Qty::X } if *kind == want),
                "{add:?}"
            );
        }
        // A count of X that is a number of cards to find is not E3b's.
        let search = spell_with(|s| {
            s.effect = ir::Effect::Search {
                who: ir::PlayerRef::You,
                filter: ir::ObjectFilter::default(),
                count: x(),
                to: ir::Destination::Hand,
                reveal: false,
                max_mana_value: None,
                graveyard: false,
                rest_to: None,
                remember: None,
                up_to: false,
                different_names: false,
                split: None,
            };
        });
        assert_eq!(reason(search), "ability 0: a count that varies (plan E4)");
    }

    #[test] // J8, CR 601.2c
    fn up_to_targets_lower_and_up_to_zero_is_invalid() {
        let slot = |up_to| {
            spell_with(|s| {
                s.targets = vec![ir::TargetSpec {
                    what: ir::TargetKind::Any,
                    up_to,
                }];
            })
        };
        let pool = CardPool::from_inputs(&[slot(Some(2))]).unwrap_or_else(|e| panic!("{e}"));
        let ups: Vec<_> = pool
            .get(DefId(0))
            .front()
            .spell
            .iter()
            .flat_map(|s| s.targets.iter().map(|t| t.up_to))
            .collect();
        assert_eq!(ups, [Some(2)]);
        // `support.rs:196-200`: invalid, so no plan is named.
        assert_eq!(
            reason(slot(Some(0))),
            "ability 0: target slot 0 allows zero targets"
        );
    }

    #[test] // decided 1: the plans' split
    fn moved_refusals_name_plan_e4() {
        let draw = || ir::Effect::Draw {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(1),
        };
        let cost = || vec![ir::CostPart::Mana("{2}".into())];
        for (k, word) in [
            (Keyword::Flashback(cost()), "flashback"),
            (Keyword::Dash(cost()), "dash"),
            (Keyword::Convoke, "convoke"),
        ] {
            let input = card(
                "Test Keyworded",
                "{1}{R}",
                "Instant",
                None,
                vec![keyword(k), damage_any(1)],
            );
            assert_eq!(
                reason(input),
                format!("ability 0: keyword {word} (plan E4)")
            );
        }
        let strive = spell_with(|s| s.per_extra_target = cost());
        assert_eq!(
            reason(strive),
            "ability 0: a cost for each target beyond the first (plan E4)"
        );
        let reduced = spell_with(|s| s.cost_reduction = Some(ir::Quantity::Fixed(1)));
        assert_eq!(reason(reduced), "ability 0: cost reduction (plan E4)");
        let overload = spell_with(|s| {
            s.alternative_costs = vec![ir::AltCost {
                cost: cost(),
                condition: None,
                effect: Some(draw()),
            }];
        });
        assert_eq!(reason(overload), "ability 0: overload (plan E4)");
        let restricted = spell_with(|s| {
            s.effect = ir::Effect::AddMana {
                mana: ir::ManaSpec::Fixed("{C}".into()),
                spend_only_on: Some(ir::ObjectFilter::default()),
                uncounterable: false,
                to: None,
            };
        });
        assert_eq!(reason(restricted), "ability 0: restricted mana (plan E4)");
        let at_an_ability = spell_with(|s| {
            s.targets = vec![ir::TargetSpec {
                what: ir::TargetKind::Ability,
                up_to: None,
            }];
        });
        assert_eq!(
            reason(at_an_ability),
            "ability 0: a target ability on the stack (plan E4)"
        );
    }

    #[test] // decided 3, H11
    fn taking_cards_to_the_top_of_the_library_waits_for_plan_e4() {
        let look = |to| {
            Ability::Spell(ir::SpellAbility {
                targets: Vec::new(),
                effect: ir::Effect::LookAtTop {
                    who: ir::PlayerRef::You,
                    count: ir::Quantity::Fixed(3),
                    take: Some(ir::TakeSpec {
                        filter: ir::ObjectFilter::default(),
                        up_to: 1,
                        to,
                    }),
                    rest: ir::RestOrder::BottomRandom,
                },
                alternative_costs: Vec::new(),
                additional_costs: Vec::new(),
                per_extra_target: Vec::new(),
                cost_reduction: None,
            })
        };
        let looking = |to| card("Test Look", "{U}", "Sorcery", None, vec![look(to)]);
        assert_eq!(
            reason(looking(ir::Destination::TopOfLibrary)),
            "ability 0: taking cards to the top of the library (plan E4)"
        );
        assert!(CardPool::from_inputs(&[looking(ir::Destination::Hand)]).is_ok());
    }

    #[test] // Q55
    fn card_level_rejections_are_named() {
        let mut two_faces = card(
            "Test Twin Face",
            "{1}",
            "Instant",
            None,
            vec![damage_any(1)],
        );
        two_faces.faces.push(two_faces.faces[0].clone());
        assert_eq!(
            reason(two_faces),
            "only single-face cards (multi-face layouts come after the switch)"
        );
        assert_eq!(
            reason(card(
                "Test Walker",
                "{2}{W}",
                "Legendary Planeswalker — Tester",
                None,
                vec![]
            )),
            "card type planeswalker (plan E4)"
        );
        assert_eq!(
            reason(card("Test Blob", "{1}", "Creature — Blob", None, vec![])),
            "creature needs a fixed power and toughness (plan E4)"
        );
        for abilities in [vec![], vec![damage_any(1), damage_any(2)]] {
            assert_eq!(
                reason(card("Test Dud", "{1}", "Instant", None, abilities)),
                "an instant or sorcery needs one spell ability"
            );
        }
        // Defender on any card type, as in the old engine.
        let defender = || keyword(Keyword::Defender);
        let lowered = CardPool::from_inputs(&[
            land("Test Gate", "Land", vec![defender()]),
            card(
                "Test Golem",
                "{3}",
                "Artifact Creature — Golem",
                Some((2, 2)),
                vec![defender()],
            ),
            card(
                "Test Shield",
                "{W}",
                "Instant",
                None,
                vec![defender(), gain_life(1)],
            ),
        ]);
        assert!(lowered.is_ok(), "{lowered:?}");
    }

    #[test] // decided 13
    fn an_unknown_escape_is_unsupported() {
        let procedure = |function: &str| {
            let escape = Ability::Spell(ir::SpellAbility {
                targets: Vec::new(),
                effect: ir::Effect::Escape(ir::Escape {
                    function: function.to_owned(),
                    text: "a card-specific procedure".to_owned(),
                }),
                alternative_costs: Vec::new(),
                additional_costs: Vec::new(),
                per_extra_target: Vec::new(),
                cost_reduction: None,
            });
            card("Test Procedure", "{B}", "Sorcery", None, vec![escape])
        };
        // The old engine's other escapes need triggers (plan E4).
        for name in ["suspend_haste", "suspend_upkeep", "sylvan_library"] {
            assert_eq!(
                reason(procedure(name)),
                format!("ability 0: escape {name} (plan E4)")
            );
        }
        assert_eq!(
            reason(procedure("nope")),
            "ability 0: escape nope (not registered)"
        );
    }

    #[test] // CR 115.1: a target the spell doesn't declare
    fn a_target_reference_needs_its_slot() {
        let draw = Ability::Spell(ir::SpellAbility {
            targets: Vec::new(),
            effect: ir::Effect::Draw {
                who: ir::PlayerRef::Target(0),
                amount: ir::Quantity::Fixed(1),
            },
            alternative_costs: Vec::new(),
            additional_costs: Vec::new(),
            per_extra_target: Vec::new(),
            cost_reduction: None,
        });
        assert_eq!(
            reason(card("Test Lost", "{U}", "Sorcery", None, vec![draw])),
            "ability 0: refers to target slot 0 but declares 0 target slot(s)"
        );
    }

    /// The lowered activated abilities of the `extra` pool's card `name`.
    fn activated_of(name: &str) -> Vec<crate::card::ActivatedDef> {
        extra().get(extra_def(name)).front().activated.clone()
    }

    #[test] // J10, decided 12, CR 602.5b, CR 602.5d, CR 702.61a
    fn totem_and_fetch_lower_their_activated_abilities() {
        let totem = activated_of("Test Totem");
        let [draw, gain] = totem.as_slice() else {
            panic!("Test Totem has {} activated abilities", totem.len());
        };
        assert_eq!(draw.slot, AbilitySlot::Printed(0));
        assert_eq!(gain.slot, AbilitySlot::Printed(1));
        // Only as a sorcery (CR 602.5d); once each turn (CR 602.5b).
        assert_eq!((draw.sorcery, draw.once_per_turn), (true, false));
        assert_eq!((gain.sorcery, gain.once_per_turn), (false, true));
        assert_eq!(draw.cost.mana.as_slice(), [ManaSym::Generic(2)]);
        assert_eq!(gain.cost.mana.as_slice(), [ManaSym::Generic(1)]);
        assert!(draw.cost.parts.is_empty() && draw.targets.is_empty() && draw.condition.is_none());
        assert_eq!(
            draw.effect,
            Eff::Draw {
                who: PlayerSel::You,
                amount: Qty::Fixed(1)
            }
        );
        let fetch = activated_of("Test Fetch");
        let [search] = fetch.as_slice() else {
            panic!("Test Fetch has {} activated abilities", fetch.len());
        };
        assert_eq!(search.slot, AbilitySlot::Printed(0));
        assert_eq!(
            search.cost.parts.as_slice(),
            [
                Part::Tap,
                Part::PayLife(Qty::Fixed(1)),
                Part::Sacrifice(ObjSet::One(ObjRef::This))
            ]
        );
        assert!(!search.sorcery && !search.once_per_turn);
        assert!(
            extra()
                .get(extra_def("Test Split Second"))
                .front()
                .keywords
                .has(Keywords::SPLIT_SECOND)
        );
    }

    /// Why `name`'s first ability, an activated one, changed by `change`,
    /// is refused.
    fn first_activated_refused(name: &str, change: &dyn Fn(&mut ir::ActivatedAbility)) -> String {
        let mut input = synthetic(name);
        let Some(Ability::Activated(a)) = input.faces[0].abilities.get_mut(0) else {
            panic!("{name}'s first ability is not activated");
        };
        change(a);
        reason(input)
    }

    #[test] // decided 3 to 5 of plan E4g, CR 113.6b, CR 113.6m, CR 602.5, CR 602.5e
    fn the_hand_and_condition_cards_lower() {
        let pool = e4g();
        let names = [
            "Test Channel Grove",
            "Test Channel Shoal",
            "Test Spirit Guide",
            "Test Metal Mox",
            "Test Lens",
        ];
        for (i, name) in names.iter().enumerate() {
            let id = DefId(147 + u32::try_from(i).unwrap_or_else(|e| panic!("{e}")));
            assert_eq!(pool.card_name(id), *name);
            assert_eq!(def_e4g(name), id);
        }
        let face = |name: &str| pool.get(def_e4g(name)).front();
        // The channel lands: {T} for mana on the battlefield, and ability 1,
        // which works from a hand and costs less for each legendary
        // creature its controller controls (CR 601.2f via CR 602.2b).
        for (name, mana) in [
            ("Test Channel Grove", "{1}{G}"),
            ("Test Channel Shoal", "{3}{U}"),
        ] {
            let land = face(name);
            let [m] = land.mana_abilities.as_slice() else {
                panic!("{name}: {:?}", land.mana_abilities);
            };
            assert!(m.tap_only && m.zone == AbilityZone::Battlefield, "{name}");
            assert!(m.condition.is_none(), "{name}");
            let [channel] = land.activated.as_slice() else {
                panic!("{name}: {:?}", land.activated);
            };
            assert_eq!(channel.slot, AbilitySlot::Printed(1), "{name}");
            assert_eq!(channel.zone, AbilityZone::Hand, "{name}");
            let Some(Qty::Count(legendary)) = &channel.reduction else {
                panic!("{name}: {:?}", channel.reduction);
            };
            assert_eq!(
                (legendary.types, legendary.supertypes, legendary.controller),
                (
                    type_bit(CardType::Creature),
                    supertype_bit(Supertype::Legendary),
                    Some(Rel::You)
                ),
                "{name}"
            );
            let shape = lower_cost(
                1,
                &[ir::CostPart::Mana(mana.to_owned())],
                &mut Names::default(),
            )
            .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(channel.cost.mana, shape.mana, "{name}");
            let [Part::Discard(DiscardSel::Chosen { count, filter })] =
                channel.cost.parts.as_slice()
            else {
                panic!("{name}: {:?}", channel.cost.parts);
            };
            assert_eq!(*count, Qty::Fixed(1), "{name}");
            assert!(filter.this, "{name}");
            assert_eq!(channel.targets.len(), 1, "{name}");
        }
        // Test Spirit Guide: a mana ability that works from a hand, its cost
        // exiling the card itself; not {T} only, so no payment taps it.
        let guide = face("Test Spirit Guide");
        assert!(guide.activated.is_empty());
        let [m] = guide.mana_abilities.as_slice() else {
            panic!("{:?}", guide.mana_abilities);
        };
        assert_eq!((m.zone, m.tap_only), (AbilityZone::Hand, false));
        let [Part::ExileFromHand(f)] = m.cost.parts.as_slice() else {
            panic!("{:?}", m.cost.parts);
        };
        assert!(f.this);
        assert_eq!(m.bags.len(), 1);
        // Test Metal Mox: {T} only, with its condition (CR 602.5).
        let mox = face("Test Metal Mox");
        let [m] = mox.mana_abilities.as_slice() else {
            panic!("{:?}", mox.mana_abilities);
        };
        assert!(m.tap_only && m.zone == AbilityZone::Battlefield);
        assert!(
            matches!(
                m.condition,
                Some(Cond::AtLeast(Qty::Count(_), Qty::Fixed(3)))
            ),
            "{:?}",
            m.condition
        );
        assert_eq!(m.bags.len(), 5);
        // Test Lens: "only as an instant" limits nothing (CR 602.5e); its
        // cost discards the hand and sacrifices it, so it is not {T} only.
        let lens = face("Test Lens");
        let [m] = lens.mana_abilities.as_slice() else {
            panic!("{:?}", lens.mana_abilities);
        };
        assert_eq!((m.zone, m.tap_only), (AbilityZone::Battlefield, false));
        assert!(m.condition.is_none());
        assert!(
            matches!(
                m.cost.parts.as_slice(),
                [Part::Discard(DiscardSel::Hand), Part::Sacrifice(_)]
            ),
            "{:?}",
            m.cost.parts
        );
        assert_eq!(m.bags.len(), 5);
        for name in names {
            let from_hand = name.contains("Channel") || name == "Test Spirit Guide";
            assert_eq!(
                pool.get(def_e4g(name)).has_hand_abilities(),
                from_hand,
                "{name}"
            );
        }
    }

    #[test] // decided 5 of plan E4g: CR 602.5b, CR 602.5d are plan E4's
    fn once_per_turn_and_sorcery_mana_abilities_are_still_refused() {
        let limit = "ability 0: a mana ability with a limit on when it is activated (plan E4)";
        let once = first_activated_refused("Test Rock", &|a| a.once_per_turn = true);
        assert_eq!(once, limit);
        let sorcery = first_activated_refused("Test Rock", &|a| a.timing = ir::Timing::Sorcery);
        assert_eq!(sorcery, limit);
        // A mana ability's cost reduction is too.
        let reduced = first_activated_refused("Test Rock", &|a| {
            a.cost_reduction = Some(ir::Quantity::Fixed(1));
        });
        assert_eq!(reduced, "ability 0: cost reduction (plan E4)");
        // "Only as an instant" lowers (CR 602.5e).
        let mut input = synthetic("Test Rock");
        let Some(Ability::Activated(a)) = input.faces[0].abilities.get_mut(0) else {
            panic!("Test Rock's first ability is not activated");
        };
        a.timing = ir::Timing::Instant;
        CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test] // CR 113.6b, CR 113.6m: only the hand is plan E4g's (decided 3)
    fn graveyard_abilities_are_still_refused() {
        let outside = "ability 0: an ability that works outside the battlefield (plan E4)";
        let graveyard = first_activated_refused("Test Totem", &|a| {
            a.zone = Some(ir::ZoneName::Graveyard);
        });
        assert_eq!(graveyard, outside);
        let mana =
            first_activated_refused("Test Rock", &|a| a.zone = Some(ir::ZoneName::Graveyard));
        assert_eq!(
            mana,
            "ability 0: a mana ability that works outside the battlefield (plan E4)"
        );
        // A hand ability and a cost reduction lower now (decided 3 and 4).
        let mut input = synthetic("Test Totem");
        let Some(Ability::Activated(a)) = input.faces[0].abilities.get_mut(0) else {
            panic!("Test Totem's first ability is not activated");
        };
        a.zone = Some(ir::ZoneName::Hand);
        a.cost_reduction = Some(ir::Quantity::Fixed(1));
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        let totem = &pool.get(DefId(0)).front().activated[0];
        assert_eq!(totem.zone, AbilityZone::Hand);
        assert_eq!(totem.reduction, Some(Qty::Fixed(1)));
    }

    #[test] // decided 5, K6: the 15 combat keywords and flash, shroud, hexproof are bits
    fn creature_keywords_lower() {
        let pool = e4a();
        let keywords = |name: &str| pool.get(def_a(name)).front().keywords;
        for (name, bits) in [
            ("Test Wall", vec![Keywords::DEFENDER]),
            ("Test Bird", vec![Keywords::FLYING]),
            ("Test Archer", vec![Keywords::REACH]),
            ("Test Knight", vec![Keywords::FIRST_STRIKE]),
            ("Test Duelist", vec![Keywords::DOUBLE_STRIKE]),
            ("Test Assassin", vec![Keywords::DEATHTOUCH]),
            ("Test Vampire", vec![Keywords::LIFELINK]),
            ("Test Rhino", vec![Keywords::TRAMPLE]),
            ("Test Sentry", vec![Keywords::VIGILANCE]),
            ("Test Raider", vec![Keywords::HASTE]),
            ("Test Brute", vec![Keywords::MENACE]),
            ("Test Drake", vec![Keywords::FLYING, Keywords::FIRST_STRIKE]),
            ("Test Flash Bear", vec![Keywords::FLASH]),
            ("Test Hexproof Bear", vec![Keywords::HEXPROOF]),
            ("Test Shroud Bear", vec![Keywords::SHROUD]),
            ("Test Guardian", vec![Keywords::INDESTRUCTIBLE]),
            ("Test Bear", vec![]),
        ] {
            let want = bits.iter().fold(Keywords::default(), |k, b| k.with(*b));
            assert_eq!(keywords(name), want, "{name}");
        }
        // CR 702.16a: protection is the filter, not a bit.
        let paladin = pool.get(def_a("Test Paladin")).front();
        assert_eq!(paladin.keywords, Keywords::default());
        assert_eq!(
            paladin.protection,
            [Filter {
                color: Some(Colors::single(Color::Red)),
                ..Filter::default()
            }]
        );
        assert!(pool.get(def_a("Test Bear")).front().protection.is_empty());
    }

    #[test] // CR 302.6: a creature's {T} abilities lower; summoning sickness is the engine's
    fn creature_tap_abilities_lower() {
        let pool = e4a();
        let face = |name: &str| pool.get(def_a(name)).front();
        assert_eq!(face("Test Elf").mana_abilities().len(), 1);
        assert_eq!(face("Test Prism Bird").mana_abilities().len(), 1);
        assert!(face("Test Prism Bird").keywords.has(Keywords::FLYING));
        let pinger = face("Test Pinger");
        assert_eq!(pinger.activated.len(), 1);
        assert!(pinger.activated[0].cost.taps_source());
        assert!(pinger.mana_abilities().is_empty());
    }

    #[test] // CR 122.1, CR 118.1: counter effects and costs lower to parsed values
    fn counter_effects_and_costs_lower() {
        use crate::counters::CounterKind;
        let pool = e4a();
        let face = |name: &str| pool.get(def_a(name)).front();
        let put = |name: &str| {
            face(name)
                .spell
                .as_ref()
                .unwrap_or_else(|| panic!("{name} has no spell"))
                .effect
                .clone()
        };
        assert_eq!(
            put("Test Growth Counter"),
            Eff::PutCounters {
                what: ObjSet::One(ObjRef::Target(0)),
                counter: CounterKind::PLUS_ONE,
                amount: Qty::Fixed(2)
            }
        );
        assert_eq!(
            put("Test Wither"),
            Eff::PutCounters {
                what: ObjSet::One(ObjRef::Target(0)),
                counter: CounterKind::MINUS_ONE,
                amount: Qty::Fixed(2)
            }
        );
        let battery = face("Test Battery");
        assert_eq!(battery.activated.len(), 2);
        assert_eq!(
            battery.activated[0].effect,
            Eff::PutCounters {
                what: ObjSet::One(ObjRef::This),
                counter: CounterKind::CHARGE,
                amount: Qty::Fixed(1)
            }
        );
        assert_eq!(
            battery.activated[1].cost.parts.as_slice(),
            [Part::RemoveCounters {
                counter: CounterKind::CHARGE,
                amount: 1
            }]
        );
    }

    #[test] // CR 609.3: "remove N counters" is an effect too
    fn remove_counters_effect_lowers() {
        use crate::counters::CounterKind;
        let mut input = synthetic("Test Growth Counter");
        let Some(Ability::Spell(s)) = input.faces[0].abilities.get_mut(0) else {
            panic!("no spell");
        };
        s.effect = ir::Effect::RemoveCounters {
            what: ir::ObjectSet::One(ir::ObjectRef::Target(0)),
            counter: ir::CounterKind::Charge,
            amount: ir::Quantity::Fixed(3),
        };
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        let effect = pool.get(DefId(0)).front().spell.clone().map(|s| s.effect);
        assert_eq!(
            effect,
            Some(Eff::RemoveCounters {
                what: ObjSet::One(ObjRef::Target(0)),
                counter: CounterKind::CHARGE,
                amount: Qty::Fixed(3)
            })
        );
    }

    #[test] // decided 5: what a later plan brings is still refused, named plan E4
    fn keywords_for_later_plans_still_name_plan_e4() {
        for (k, word) in [
            (Keyword::PartnerWith("Test Twin".into()), "partner with"),
            // CR 702.5a: only an object can be enchanted so far.
            (
                Keyword::Enchant(ir::TargetKind::Player(ir::PlayerRel::Any)),
                "enchant",
            ),
            (Keyword::CantBeBlocked, "cant be blocked"),
            (
                Keyword::HexproofFrom(Colors::single(Color::Red)),
                "hexproof from",
            ),
        ] {
            let input = card(
                "Test Keyworded",
                "{1}",
                "Creature — Bear",
                Some((1, 1)),
                vec![keyword(k)],
            );
            assert_eq!(
                reason(input),
                format!("ability 0: keyword {word} (plan E4)")
            );
        }
    }

    /// The one triggered ability of the E4b pool's card `name`.
    fn trigger_of(name: &str) -> TriggeredDef {
        let triggered = e4b().get(def_e4b(name)).front().triggered.clone();
        let [t] = triggered
            .try_into()
            .unwrap_or_else(|t: Vec<_>| panic!("{name} has {} triggered abilities", t.len()));
        t
    }

    fn this() -> Filter {
        Filter {
            this: true,
            ..Filter::default()
        }
    }

    fn opponent() -> TargetSpec {
        TargetSpec {
            kind: TargetKind::Player(Rel::Opponent),
            up_to: None,
        }
    }

    #[test] // decided 4, L1, CR 603.1, CR 603.4
    fn triggered_abilities_lower_with_their_slots() {
        let herald = trigger_of("Test Herald");
        assert_eq!(herald.slot, AbilitySlot::Printed(0));
        assert_eq!(herald.when, TriggerWhen::Enters(this()));
        assert_eq!(herald.targets, [opponent()]);
        assert_eq!(
            herald.effect,
            Eff::LoseLife {
                who: PlayerSel::Target(0),
                amount: Qty::Fixed(2)
            }
        );
        assert!(herald.cond.is_none() && !herald.resolves_anyway);
        // Only as a triggered ability.
        let face = e4b().get(def_e4b("Test Herald")).front().clone();
        assert!(face.activated.is_empty() && face.mana_abilities.is_empty());
        assert_eq!(face.spell, None);
        let mourner = trigger_of("Test Mourner");
        assert_eq!(
            mourner.when,
            TriggerWhen::Dies(Filter {
                other: true,
                ..creature_filter()
            })
        );
        let tactician = trigger_of("Test Tactician");
        assert_eq!(
            tactician.when,
            TriggerWhen::BeginningOf {
                step: StepName::Upkeep,
                whose: Rel::You
            }
        );
        let mine = Filter {
            controller: Some(Rel::You),
            ..creature_filter()
        };
        assert_eq!(
            tactician.cond,
            Some(Cond::AtLeast(Qty::Count(mine), Qty::Fixed(2)))
        );
        assert_eq!(
            trigger_of("Test Archer Lord").when,
            TriggerWhen::Draws {
                by: Rel::Opponent,
                except_first_in_draw_step: true
            }
        );
        let bond = trigger_of("Test Bond");
        assert_eq!(bond.when, TriggerWhen::GainsLife(Rel::You));
        assert_eq!(bond.targets, [opponent()]);
        assert_eq!(
            bond.effect,
            Eff::LoseLife {
                who: PlayerSel::Target(0),
                amount: Qty::TriggeringAmount
            }
        );
        // The others of the pool.
        let watcher = trigger_of("Test Watcher");
        assert_eq!(
            watcher.when,
            TriggerWhen::Cast {
                by: Rel::Opponent,
                spell: Filter::default(),
                first_each_turn: false
            }
        );
        assert!(matches!(watcher.effect, Eff::May(_)));
        assert_eq!(
            trigger_of("Test Leech").effect,
            Eff::LoseLife {
                who: PlayerSel::Triggering,
                amount: Qty::Fixed(1)
            }
        );
        let breaker = trigger_of("Test Breaker");
        assert_eq!(breaker.when, TriggerWhen::Enters(this()));
        assert_eq!(
            breaker.targets[0].kind,
            TargetKind::Object(Filter {
                types: type_bit(CardType::Artifact),
                ..Filter::default()
            })
        );
        assert_eq!(trigger_of("Test Martyr").when, TriggerWhen::Dies(this()));
        assert!(matches!(
            trigger_of("Test Mirror").effect,
            Eff::ForEachPlayer {
                players: Rel::Opponent,
                ..
            }
        ));
        let blood = trigger_of("Test Blood");
        assert_eq!(blood.when, TriggerWhen::LosesLife(Rel::Opponent));
        assert_eq!(
            blood.effect,
            Eff::GainLife {
                who: PlayerSel::You,
                amount: Qty::TriggeringAmount
            }
        );
    }

    #[test] // CR 702.21a, CR 605.1b, CR 106.12a, decided 13, decided 14, L1, L9, L10
    fn ward_and_triggered_mana_abilities_lower() {
        // Test Warden: ward {2} makes the old engine's ability 1 (L1).
        let warden = trigger_of("Test Warden");
        assert_eq!(warden.slot, AbilitySlot::Keyword(1));
        assert_eq!(
            warden.when,
            TriggerWhen::BecomesTarget {
                by: Rel::Opponent,
                what: this()
            }
        );
        assert!(warden.targets.is_empty() && warden.cond.is_none());
        let two = CostShape {
            mana: [ManaSym::Generic(2)].into_iter().collect::<ManaShape>(),
            mana_times: None,
            parts: SmallVec::new(),
        };
        assert_eq!(
            warden.effect,
            Eff::Unless {
                payer: PlayerSel::Triggering,
                cost: two,
                effect: Box::new(Eff::Counter(ObjSet::One(ObjRef::Triggering))),
            }
        );
        let face = e4b().get(def_e4b("Test Warden")).front().clone();
        assert!(face.activated.is_empty() && face.mana_abilities.is_empty());
        // Test Bonder: one mana of a type the nonland permanent produced.
        let bonder = trigger_of("Test Bonder");
        assert_eq!(bonder.slot, AbilitySlot::Printed(0));
        assert_eq!(
            bonder.when,
            TriggerWhen::TapsForMana {
                by: Rel::You,
                what: Filter {
                    not_types: type_bit(CardType::Land),
                    ..Filter::default()
                }
            }
        );
        assert_eq!(bonder.effect, Eff::AddManaProduced { to: None });
        // Each ward comes after the printed abilities, in order (L1).
        let ward = |n: &str| keyword(Keyword::Ward(vec![ir::CostPart::Mana(n.into())]));
        let input = card(
            "Test Warded",
            "{1}",
            "Creature — Bear",
            Some((1, 1)),
            vec![ward("{1}"), keyword(Keyword::Flying), ward("{2}")],
        );
        let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
        let slots: Vec<AbilitySlot> = pool
            .get(DefId(0))
            .front()
            .triggered
            .iter()
            .map(|t| t.slot)
            .collect();
        assert_eq!(slots, [AbilitySlot::Keyword(3), AbilitySlot::Keyword(4)]);
        // A land's basic land types make abilities before the wards, as
        // in the old engine (CR 305.6).
        let land_ward = land("Test Warded Forest", "Land — Forest", vec![ward("{1}")]);
        let pool = CardPool::from_inputs(&[land_ward]).unwrap_or_else(|e| panic!("{e}"));
        let slots: Vec<AbilitySlot> = pool
            .get(DefId(0))
            .front()
            .triggered
            .iter()
            .map(|t| t.slot)
            .collect();
        assert_eq!(slots, [AbilitySlot::Keyword(2)]);
    }

    #[test] // L1, E4b final review: keyword triggers number as printed abilities + order
    fn keyword_triggers_number_after_the_printed_abilities() {
        let mana = |n: &str| vec![ir::CostPart::Mana(n.into())];
        let ward = || keyword(Keyword::Ward(mana("{1}")));
        let upkeep = || keyword(Keyword::CumulativeUpkeep(mana("{1}")));
        let slots = |abilities: Vec<Ability>| -> Vec<AbilitySlot> {
            let input = card(
                "Test Numbered",
                "{1}",
                "Creature — Bear",
                Some((1, 1)),
                abilities,
            );
            let pool = CardPool::from_inputs(&[input]).unwrap_or_else(|e| panic!("{e}"));
            pool.get(DefId(0))
                .front()
                .triggered
                .iter()
                .map(|t| t.slot)
                .collect()
        };
        // One printed ability: the trigger is the second.
        assert_eq!(slots(vec![ward()]), [AbilitySlot::Keyword(1)]);
        // Four printed abilities, the ward the last: the fifth.
        let flyer = || keyword(Keyword::Flying);
        assert_eq!(
            slots(vec![flyer(), keyword(Keyword::Haste), flyer(), ward()]),
            [AbilitySlot::Keyword(4)]
        );
        // Cumulative upkeep's trigger before ward's, each after the three
        // printed abilities.
        assert_eq!(
            slots(vec![ward(), flyer(), upkeep()]),
            [AbilitySlot::Keyword(3), AbilitySlot::Keyword(4)]
        );
        // A printed triggered ability keeps its own place.
        let herald = triggered(ir::Trigger::Enters(ir_this()), draw_one());
        let mixed = slots(vec![flyer(), Ability::Triggered(herald), ward(), upkeep()]);
        assert_eq!(
            mixed,
            [
                AbilitySlot::Printed(1),
                AbilitySlot::Keyword(4),
                AbilitySlot::Keyword(5)
            ]
        );
    }

    #[test] // CR 701.6a, decided 14: a target spell, or the triggering spell or ability
    fn counter_lowers_a_target_or_the_triggering_spell_or_ability() {
        let counter = |set| ir::Effect::Counter(set);
        let enters = || ir::Trigger::Enters(ir_this());
        let triggering = triggered(
            enters(),
            counter(ir::ObjectSet::One(ir::ObjectRef::Triggering)),
        );
        let pool =
            CardPool::from_inputs(&[trigger_card(triggering)]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            pool.get(DefId(0)).front().triggered[0].effect,
            Eff::Counter(ObjSet::One(ObjRef::Triggering))
        );
        let this = triggered(enters(), counter(ir::ObjectSet::One(ir::ObjectRef::This)));
        assert_eq!(
            reason(trigger_card(this)),
            "ability 0: countering anything but a target spell or the triggering spell or \
             ability (plan E4)"
        );
    }

    #[test] // CR 702.24a, CR 603.4, CR 701.47a, decided 15, decided 16, L1, L10, L14 (9b)
    fn cumulative_upkeep_and_amass_lower() {
        use crate::counters::CounterKind;
        let age = CounterKind::of_ir(ir::CounterKind::Age);
        // Test Hoarder: cumulative upkeep {1} makes the old engine's
        // ability 1 (L1), with the intervening "if" the old engine leaves out.
        let hoarder = trigger_of("Test Hoarder");
        assert_eq!(hoarder.slot, AbilitySlot::Keyword(1));
        assert_eq!(
            hoarder.when,
            TriggerWhen::BeginningOf {
                step: StepName::Upkeep,
                whose: Rel::You
            }
        );
        assert_eq!(hoarder.cond, Some(Cond::OnBattlefield(ObjRef::This)));
        assert!(hoarder.targets.is_empty());
        let per_counter = CostShape {
            mana: [ManaSym::Generic(1)].into_iter().collect::<ManaShape>(),
            mana_times: Some(Qty::CountersOn(ObjRef::This, age)),
            parts: SmallVec::new(),
        };
        let this = || ObjSet::One(ObjRef::This);
        assert_eq!(
            hoarder.effect,
            Eff::Seq(Box::new([
                Eff::PutCounters {
                    what: this(),
                    counter: age,
                    amount: Qty::Fixed(1),
                },
                Eff::Unless {
                    payer: PlayerSel::You,
                    cost: per_counter,
                    effect: Box::new(Eff::Sacrifice {
                        who: PlayerSel::You,
                        what: this(),
                    }),
                },
            ]))
        );
        // Cumulative upkeep's ability comes before ward's (L1), whatever
        // their printed order.
        let mana = |n: &str| vec![ir::CostPart::Mana(n.into())];
        let both = card(
            "Test Aging Warden",
            "{1}",
            "Creature — Bear",
            Some((1, 1)),
            vec![
                keyword(Keyword::Ward(mana("{2}"))),
                keyword(Keyword::CumulativeUpkeep(mana("{1}"))),
            ],
        );
        let pool = CardPool::from_inputs(&[both]).unwrap_or_else(|e| panic!("{e}"));
        let made: Vec<(AbilitySlot, TriggerWhen)> = pool
            .get(DefId(0))
            .front()
            .triggered
            .iter()
            .map(|t| (t.slot, t.when.clone()))
            .collect();
        assert_eq!(made.len(), 2);
        assert_eq!(made[0].0, AbilitySlot::Keyword(2));
        assert!(matches!(made[0].1, TriggerWhen::BeginningOf { .. }));
        assert_eq!(made[1].0, AbilitySlot::Keyword(3));
        assert!(matches!(made[1].1, TriggerWhen::BecomesTarget { .. }));
        // A cost that is not mana alone is plan E4's.
        let life = card(
            "Test Aging Bear",
            "{1}",
            "Creature — Bear",
            Some((1, 1)),
            vec![keyword(Keyword::CumulativeUpkeep(vec![
                ir::CostPart::PayLife(ir::Quantity::Fixed(1)),
            ]))],
        );
        assert_eq!(
            reason(life),
            "ability 0: cumulative upkeep with a non-mana cost (plan E4)"
        );
        // Test Muster: amass Zombies 2.
        let muster = e4b()
            .get(def_e4b("Test Muster"))
            .front()
            .spell
            .clone()
            .unwrap_or_else(|| panic!("no spell"));
        let Eff::Amass { subtype, count } = muster.effect else {
            panic!("{:?}", muster.effect);
        };
        assert_eq!(count, Qty::Fixed(2));
        let pool = e4b();
        let (_, token) = pool
            .army(subtype)
            .unwrap_or_else(|| panic!("no Army token"));
        assert_eq!(pool.card_name(token), "Zombie Army Token");
        assert_eq!(pool.get(def_e4b("Test Muster")).creates(), [token]);
    }

    /// A made-up enchantment with one triggered ability.
    fn trigger_card(t: ir::TriggeredAbility) -> CardInput {
        card(
            "Test Trigger",
            "{1}",
            "Enchantment",
            None,
            vec![Ability::Triggered(t)],
        )
    }

    /// "[trigger], [effect]" with no condition and no target.
    fn triggered(trigger: ir::Trigger, effect: ir::Effect) -> ir::TriggeredAbility {
        ir::TriggeredAbility {
            trigger,
            condition: None,
            targets: Vec::new(),
            effect,
            resolves_anyway: false,
        }
    }

    fn draw_one() -> ir::Effect {
        ir::Effect::Draw {
            who: ir::PlayerRef::You,
            amount: ir::Quantity::Fixed(1),
        }
    }

    fn ir_this() -> ir::ObjectFilter {
        ir::ObjectFilter {
            this: true,
            ..ir::ObjectFilter::default()
        }
    }

    #[test] // decided 4, CR 702.40a, CR 107.3m
    fn unsupported_trigger_kinds_name_the_plan() {
        let any = ir::PlayerRel::Any;
        let cast = |spell, first_each_turn, second_each_turn| ir::Trigger::Cast {
            by: any,
            spell,
            first_each_turn,
            second_each_turn,
        };
        let creature = ir::ObjectFilter {
            types: vec!["creature".into()],
            ..ir::ObjectFilter::default()
        };
        for (trigger, what) in [
            (
                ir::Trigger::LeavesBattlefield(ir_this()),
                "trigger leaves the battlefield",
            ),
            (ir::Trigger::Discards { by: any }, "trigger discards"),
            (ir::Trigger::Attacks(ir_this()), "trigger attacks"),
            // Decided 9 of plan E4g: "this" alone.
            (
                ir::Trigger::BecomesTapped(creature.clone()),
                "trigger another permanent becomes tapped",
            ),
            (ir::Trigger::Searches { by: any }, "trigger searches"),
            (
                ir::Trigger::DealsCombatDamageToPlayer(ir_this()),
                "trigger deals combat damage to a player",
            ),
            (
                ir::Trigger::Activates { by: any },
                "trigger activates an ability",
            ),
            (
                ir::Trigger::AnyOf(vec![ir::Trigger::Enters(ir_this())]),
                "trigger on any of several events",
            ),
            // CR 702.40a: storm's "when you cast this spell".
            (
                cast(ir_this(), false, false),
                "trigger on casting this spell",
            ),
            (
                cast(creature, true, true),
                "trigger on the second spell each turn",
            ),
            (
                ir::Trigger::Draws {
                    by: any,
                    except_first_in_draw_step: false,
                    second_each_turn: true,
                },
                "trigger on the second card drawn each turn",
            ),
        ] {
            assert_eq!(
                reason(trigger_card(triggered(trigger, draw_one()))),
                format!("ability 0: {what} (plan E4)")
            );
        }
        let enters = || ir::Trigger::Enters(ir_this());
        // Modes (L14 (10)).
        let modal = ir::Effect::Modal {
            min: 1,
            max: 1,
            modes: vec![draw_one(), draw_one()],
        };
        assert_eq!(
            reason(trigger_card(triggered(enters(), modal))),
            "ability 0: a modal triggered ability (plan E4)"
        );
        // CR 107.3m: X in a triggered ability (L14 (8)).
        let x = || ir::Quantity::Expr(ir::QuantityExpr::X);
        let draw_x = ir::Effect::Draw {
            who: ir::PlayerRef::You,
            amount: x(),
        };
        let add_x = ir::Effect::AddMana {
            mana: ir::ManaSpec::Colorless(x()),
            spend_only_on: None,
            uncounterable: false,
            to: None,
        };
        for effect in [draw_x, add_x] {
            assert_eq!(
                reason(trigger_card(triggered(enters(), effect))),
                "ability 0: X in a triggered ability (plan E4)"
            );
        }
    }

    #[test] // decided 10, L14 (19): the old engine passes no source for a target
    fn this_and_other_are_refused_in_target_filters() {
        let other = ir::ObjectFilter {
            other: true,
            ..ir::ObjectFilter::default()
        };
        let mut aimed = triggered(
            ir::Trigger::Enters(ir_this()),
            ir::Effect::Destroy(ir::ObjectSet::One(ir::ObjectRef::Target(0))),
        );
        aimed.targets = vec![ir::TargetSpec {
            what: ir::TargetKind::Object(other.clone()),
            up_to: None,
        }];
        assert_eq!(
            reason(trigger_card(aimed)),
            "ability 0: filter other in a target (plan E4)"
        );
        let at_this = spell_with(|s| {
            s.targets = vec![ir::TargetSpec {
                what: ir::TargetKind::Spell(ir_this()),
                up_to: None,
            }];
        });
        assert_eq!(
            reason(at_this),
            "ability 0: filter this in a target (plan E4)"
        );
        // Nor anywhere else but a trigger's filters and object sets.
        let counted = spell_with(|s| {
            s.effect = ir::Effect::Draw {
                who: ir::PlayerRef::You,
                amount: ir::Quantity::Expr(ir::QuantityExpr::Count(other.clone())),
            };
        });
        assert_eq!(reason(counted), "ability 0: filter other (plan E4)");
    }

    #[test] // decided 1, decided 10: "each other creature" is an object set
    fn this_and_other_lower_in_object_sets() {
        let other_creatures = ir::ObjectFilter {
            other: true,
            types: vec!["creature".into()],
            ..ir::ObjectFilter::default()
        };
        let wrath = spell_with(|s| {
            s.effect = ir::Effect::Destroy(ir::ObjectSet::All(other_creatures));
        });
        let pool = CardPool::from_inputs(&[wrath]).unwrap_or_else(|e| panic!("{e}"));
        let effect = pool.get(DefId(0)).front().spell.clone().map(|s| s.effect);
        assert_eq!(
            effect,
            Some(Eff::Destroy(ObjSet::All(Filter {
                other: true,
                ..creature_filter()
            })))
        );
    }

    #[test] // decided 6, L3: a departed object is judged on what `def_matches` reads
    fn dies_filters_take_only_what_the_old_engine_checks() {
        let dies = |f: ir::ObjectFilter| trigger_card(triggered(ir::Trigger::Dies(f), draw_one()));
        let creature = || ir::ObjectFilter {
            types: vec!["creature".into()],
            ..ir::ObjectFilter::default()
        };
        assert_eq!(
            reason(dies(ir::ObjectFilter {
                max_mana_value: Some(2),
                ..creature()
            })),
            "ability 0: filter max_mana_value in a dies trigger (plan E4)"
        );
        assert_eq!(
            reason(dies(ir::ObjectFilter {
                owner: ir::PlayerRel::You,
                ..creature()
            })),
            "ability 0: filter owner in a dies trigger (plan E4)"
        );
        // Types, subtypes, supertypes, color, controller and "other" lower.
        let read = ir::ObjectFilter {
            other: true,
            subtypes: vec!["Zombie".into()],
            supertypes: vec!["legendary".into()],
            color: Some("B".into()),
            controller: ir::PlayerRel::You,
            ..creature()
        };
        let pool = CardPool::from_inputs(&[dies(read)]).unwrap_or_else(|e| panic!("{e}"));
        let [t] = pool.get(DefId(0)).front().triggered.as_slice() else {
            panic!("one triggered ability");
        };
        let TriggerWhen::Dies(f) = &t.when else {
            panic!("{:?}", t.when);
        };
        assert!(f.other && f.subtypes.len() == 1 && f.controller == Some(Rel::You));
    }

    #[test] // the old engine reads "this" alone in these three (its triggers.rs)
    fn this_with_other_fields_is_refused_where_the_old_engine_reads_this_alone() {
        let this_and = |f: ir::ObjectFilter| ir::ObjectFilter { this: true, ..f };
        let creature = ir::ObjectFilter {
            types: vec!["creature".into()],
            ..ir::ObjectFilter::default()
        };
        let mine = ir::ObjectFilter {
            controller: ir::PlayerRel::You,
            ..ir::ObjectFilter::default()
        };
        let refused = "ability 0: trigger filter this with other fields (plan E4)";
        for trigger in [
            ir::Trigger::Enters(this_and(creature.clone())),
            ir::Trigger::Dies(this_and(mine)),
            ir::Trigger::BecomesTarget {
                by: ir::PlayerRel::Opponent,
                what: this_and(creature.clone()),
            },
        ] {
            assert_eq!(
                reason(trigger_card(triggered(trigger, draw_one()))),
                refused
            );
        }
        // "This" alone still lowers: Test Herald's "when this enters".
        assert_eq!(trigger_of("Test Herald").when, TriggerWhen::Enters(this()));
        let pool = CardPool::from_inputs(&[trigger_card(triggered(
            ir::Trigger::Enters(ir_this()),
            draw_one(),
        ))])
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pool.get(DefId(0)).front().triggered.len(), 1);
        // A tapped-for-mana filter is judged whole by the old engine, as
        // `Game::matches` judges it.
        let land = ir::ObjectFilter {
            types: vec!["land".into()],
            ..ir::ObjectFilter::default()
        };
        let taps = ir::Trigger::TapsForMana {
            by: ir::PlayerRel::You,
            what: this_and(land),
        };
        let pool = CardPool::from_inputs(&[trigger_card(triggered(taps, draw_one()))])
            .unwrap_or_else(|e| panic!("{e}"));
        let [t] = pool.get(DefId(0)).front().triggered.as_slice() else {
            panic!("one triggered ability");
        };
        let TriggerWhen::TapsForMana { what, .. } = &t.when else {
            panic!("{:?}", t.when);
        };
        assert!(what.this && what.types == type_bit(CardType::Land));
    }

    #[test] // the old `support.rs` refuses them outside a triggered ability
    fn triggering_references_outside_a_trigger_are_invalid() {
        let outside = "ability 0: a reference to a trigger event outside a triggered ability";
        let amount = spell_with(|s| {
            s.effect = ir::Effect::GainLife {
                who: ir::PlayerRef::You,
                amount: ir::Quantity::Expr(ir::QuantityExpr::TriggeringAmount),
            };
        });
        assert_eq!(reason(amount), outside);
        let player = spell_with(|s| {
            s.effect = ir::Effect::Draw {
                who: ir::PlayerRef::Triggering,
                amount: ir::Quantity::Fixed(1),
            };
        });
        assert_eq!(reason(player), outside);
        let mut totem = synthetic("Test Totem");
        let Some(Ability::Activated(a)) = totem.faces[0].abilities.get_mut(0) else {
            panic!("Test Totem's first ability is activated");
        };
        a.effect = ir::Effect::Destroy(ir::ObjectSet::One(ir::ObjectRef::Triggering));
        assert_eq!(reason(totem), outside);
        let mana = spell_with(|s| {
            s.effect = ir::Effect::AddMana {
                mana: ir::ManaSpec::TypeProducedByTrigger,
                spend_only_on: None,
                uncounterable: false,
                to: None,
            };
        });
        assert_eq!(reason(mana), outside);
    }

    #[test] // CR 603.7a, CR 104.3e, CR 202.3e, decided 4, decided 17, L14 (8), L14 (15)
    fn delayed_triggers_losing_mana_values_and_unused_lower() {
        use crate::card::effect::ManaCount;
        let spell = |name: &str| {
            e4b()
                .get(def_e4b(name))
                .front()
                .spell
                .clone()
                .unwrap_or_else(|| panic!("{name} has no spell"))
                .effect
        };
        let upkeep = TriggerWhen::BeginningOf {
            step: StepName::Upkeep,
            whose: Rel::You,
        };
        // Test Pact: draw a card; at your next upkeep, pay {1} or lose.
        let Eff::Seq(pact) = spell("Test Pact") else {
            panic!("Test Pact's effect is no sequence");
        };
        let [Eff::Draw { .. }, Eff::Delayed { when, effect }] = &*pact else {
            panic!("{pact:?}");
        };
        assert_eq!(*when, upkeep);
        assert!(
            matches!(&**effect, Eff::Unless { payer: PlayerSel::You, effect, .. }
                if **effect == Eff::LoseGame(PlayerSel::You)),
            "{effect:?}"
        );
        // Test Drain: counter target spell; at your next main phase, add
        // {C} for each of its mana value. The target is the Drain's.
        let Eff::Seq(drain) = spell("Test Drain") else {
            panic!("Test Drain's effect is no sequence");
        };
        let [Eff::Counter(_), Eff::Delayed { when, effect }] = &*drain else {
            panic!("{drain:?}");
        };
        assert_eq!(
            *when,
            TriggerWhen::BeginningOf {
                step: StepName::Main,
                whose: Rel::You,
            }
        );
        assert_eq!(
            **effect,
            Eff::AddManaX {
                to: None,
                kind: ManaCount::Colorless,
                amount: Qty::ManaValueOf(ObjRef::Target(0)),
            }
        );
        // Parity Bloom: "if you haven't added mana with this ability this turn".
        let bloom = e4b().get(def_e4b("Parity Bloom")).front().triggered.clone();
        assert_eq!(bloom[0].cond, Some(Cond::UnusedThisTurn));
        let delayed = |at: ir::Trigger, effect: ir::Effect| {
            spell_with(|s| {
                s.effect = ir::Effect::Delayed {
                    at,
                    effect: Box::new(effect),
                };
            })
        };
        let at_upkeep = || ir::Trigger::BeginningOf {
            step: ir::StepName::Upkeep,
            whose: ir::PlayerRel::You,
        };
        let draw = |who, amount| ir::Effect::Draw { who, amount };
        let one = || ir::Quantity::Fixed(1);
        // Its effect sees what triggered it.
        CardPool::from_inputs(&[delayed(at_upkeep(), draw(ir::PlayerRef::Triggering, one()))])
            .unwrap_or_else(|e| panic!("{e}"));
        // Decided 4: a kind of trigger plan E4 adds.
        assert_eq!(
            reason(delayed(
                ir::Trigger::Attacks(ir_this()),
                draw(ir::PlayerRef::You, one())
            )),
            "ability 0: trigger attacks (plan E4)"
        );
        // L14 (15): it has no target slot of its own.
        assert_eq!(
            reason(delayed(at_upkeep(), draw(ir::PlayerRef::Target(0), one()))),
            "ability 0: refers to target slot 0 but declares 0 target slot(s)"
        );
        // L14 (8): X in it, as in any triggered ability.
        assert_eq!(
            reason(delayed(
                at_upkeep(),
                draw(ir::PlayerRef::You, ir::Quantity::Expr(ir::QuantityExpr::X))
            )),
            "ability 0: X in a triggered ability (plan E4)"
        );
    }

    #[test] // Q55 (CF3): a target mask has 32 bits
    fn a_target_slot_beyond_31_is_invalid() {
        let slots = |n: usize| {
            vec![
                ir::TargetSpec {
                    what: ir::TargetKind::Any,
                    up_to: None,
                };
                n
            ]
        };
        let deal = |slot: u8| ir::Effect::DealDamage {
            to: ir::Recipient::Target(slot),
            amount: ir::Quantity::Fixed(1),
        };
        let many = spell_with(|s| {
            s.targets = slots(33);
            s.effect = deal(0);
        });
        assert_eq!(reason(many), "ability 0: more than 32 target slots");
        let mut many = triggered(ir::Trigger::Enters(ir_this()), deal(0));
        many.targets = slots(33);
        assert_eq!(
            reason(trigger_card(many)),
            "ability 0: more than 32 target slots"
        );
        let beyond = "ability 0: refers to target slot 32 (slots run from 0 to 31)";
        let far = spell_with(|s| {
            s.targets = slots(32);
            s.effect = deal(32);
        });
        assert_eq!(reason(far), beyond);
        let far_player = spell_with(|s| {
            s.targets = slots(32);
            s.effect = ir::Effect::Draw {
                who: ir::PlayerRef::Target(32),
                amount: ir::Quantity::Fixed(1),
            };
        });
        assert_eq!(reason(far_player), beyond);
        // Slot 31 is the last one.
        let last = spell_with(|s| {
            s.targets = slots(32);
            s.effect = deal(31);
        });
        assert!(CardPool::from_inputs(&[last]).is_ok());
    }

    #[test] // L1
    fn ability_slot_numbers_follow_the_old_engine() {
        assert_eq!(AbilitySlot::Printed(0).number(), 1);
        assert_eq!(AbilitySlot::Keyword(1).number(), 2);
        let land = AbilitySlot::Engine(crate::card::EngineAbility::BasicLandMana(
            crate::card::ManaType::Green,
        ));
        assert_eq!(land.number(), 0);
    }
}
