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
    Grants, activated_def, enchant_kind, equip_def, lower_cost, mana_ability_def, opening_hand_def,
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
        // The old engine numbers every exception ability, a token copy's
        // keywords too (`card.rs` 1025-1045): this ability's copy effects
        // grant theirs from `first` on (decided 12 of plan E4h).
        let first = granted_base + exception_abilities(&face.abilities[..i]);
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
                    let grants = Grants::new(first, &mut granted);
                    activated.push(activated_def(i, a, grants, names).map_err(unsupported)?);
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
                let grants = Grants::new(first, &mut granted);
                spell = Some(spell_def(i, s, grants, names).map_err(unsupported)?);
            }
            // CR 603.1 (E4b decided 4): numbered by its place, as the old
            // engine numbers it (L1).
            Ability::Triggered(t) => {
                let grants = Some(Grants::new(first, &mut granted));
                triggered.push(triggered_def(i, t, grants, names).map_err(unsupported)?);
            }
            // CR 604.1, CR 614.1 (E4c decided 4): numbered by their place.
            Ability::Static(s) => match static_def(i, s, names).map_err(unsupported)? {
                StaticLowered::Rule(r) => statics.push(r),
                // CR 613 (E4d decided 7).
                StaticLowered::Layer(l) => layers.push(l),
            },
            Ability::Replacement(r) => {
                let grants = Grants::new(first, &mut granted);
                match replacement_def(i, r, is_land, &face.abilities, grants, names)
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
        let mut t = triggered_def(i, &ability, None, names).map_err(unsupported)?;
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
        let mut t = triggered_def(i, &ward(cost), None, names).map_err(unsupported)?;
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
