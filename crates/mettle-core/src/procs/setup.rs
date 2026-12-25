//! Game setup (CR 103).

use std::sync::Arc;

use crate::card::CardPool;
use crate::events::Event;
use crate::game::Game;
use crate::ids::PlayerId;
use crate::options::{GameSetup, SetupError};
use crate::rng::GameRng;
use crate::state::{GameState, Place, ZoneId};

impl Game {
    /// Checks the setup, picks the first player and builds the libraries.
    /// The random stream is used as the old engine does: the first-player
    /// choice, then each seat's deck shuffled in seat order; objects are
    /// created in shuffled order (the top of a library is its last element).
    /// Pushes no tasks.
    pub(crate) fn setup(pool: Arc<CardPool>, setup: &GameSetup) -> Result<Game, SetupError> {
        let n = setup.decks.len();
        if n < 2 {
            return Err(SetupError::TooFewPlayers(n));
        }
        if n > 8 {
            return Err(SetupError::TooManyPlayers(n));
        }
        for lists in [&setup.decks, &setup.commanders] {
            for (seat, cards) in lists.iter().enumerate() {
                if let Some(def) = cards.iter().find(|d| d.0 as usize >= pool.len()) {
                    return Err(SetupError::UnknownDef { seat, def: *def });
                }
            }
        }
        // CR 903.3, CR 702.124: one commander, or two with partner.
        for (seat, commanders) in setup.commanders.iter().enumerate() {
            if commanders.len() > 2 {
                return Err(SetupError::TooManyCommanders {
                    seat,
                    count: commanders.len(),
                });
            }
        }
        let mut rng = GameRng::new(setup.seed);
        let starting = match setup.first_player {
            Some(p) if usize::from(p.0) < n => p,
            Some(p) => return Err(SetupError::BadFirstPlayer(p)),
            // CR 103.1: a random method chooses who plays first.
            None => PlayerId(u8::try_from(rng.index(n)).unwrap_or(0)),
        };
        // CR 103.3: each deck is shuffled to become a library.
        let shuffled: Vec<_> = setup
            .decks
            .iter()
            .map(|deck| {
                let mut cards = deck.clone();
                rng.shuffle(&mut cards);
                cards
            })
            .collect();

        let mut state = GameState::new(setup.rules.clone(), n, rng);
        state.turn_mut().set_starting(starting);
        let mut game = Game::from_parts(
            state,
            pool,
            &setup.decks,
            &setup.commanders,
            setup.options.clone(),
        );
        // CR 903.6: each commander starts the game in the command zone, made
        // before the libraries in seat order, as in the old engine. No
        // random draw is taken.
        for (seat, defs) in setup.commanders.iter().enumerate().take(n) {
            let owner = PlayerId(u8::try_from(seat).unwrap_or(0));
            for def in defs {
                let id = game.create_object(*def, owner, ZoneId::Command, Place::Top);
                game.state_mut().commanders_mut().add(owner, *def, id, n);
            }
        }
        for (seat, cards) in shuffled.iter().enumerate() {
            let owner = PlayerId(u8::try_from(seat).unwrap_or(0));
            for def in cards {
                // Nobody knows a library card or its place (CR 401.2).
                game.create_object(*def, owner, ZoneId::Library(owner), Place::Top);
            }
        }
        game.log(Event::GameStarted {
            starting_player: starting,
        });
        Ok(game)
    }

    /// CR 103.5: each player in the game draws their starting hand, one card
    /// at a time, in turn order from the starting player.
    pub(crate) fn opening_hands(&mut self) {
        let size = self.state().rules().starting_hand_size;
        for p in self.turn_order_from(self.state().turn().starting_player()) {
            for _ in 0..size {
                self.draw(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DefId, PlayerSet};
    use crate::state::{GameObject, Knowledge};
    use crate::testing::{
        COMMANDER, PARTNER_BLUE, PARTNER_RED, commander_pool, commander_setup, lands, mixed, setup,
    };

    const P1: PlayerId = PlayerId(0);
    const P2: PlayerId = PlayerId(1);
    const P3: PlayerId = PlayerId(2);

    fn cards_in(g: &Game, z: ZoneId) -> Vec<DefId> {
        g.state()
            .zone(z)
            .iter()
            .filter_map(|id| g.state().object(*id).map(GameObject::card))
            .collect()
    }

    fn knowledge(g: &Game, id: crate::ids::ObjectId) -> Knowledge {
        g.state()
            .object(id)
            .map(GameObject::knowledge)
            .unwrap_or_default()
    }

    fn err(decks: Vec<Vec<DefId>>, first: Option<PlayerId>) -> SetupError {
        match Game::setup(lands(), &setup(decks, first)) {
            Ok(_) => panic!("setup should fail"),
            Err(e) => e,
        }
    }

    #[test] // F1 steps 1 and 2
    fn setup_draws_the_first_player_then_shuffles_each_seat_in_order() {
        let decks = vec![mixed(12), mixed(9)];
        let g = Game::setup(lands(), &setup(decks.clone(), None)).unwrap_or_else(|e| panic!("{e}"));
        let mut rng = GameRng::new(7);
        let first = rng.index(2);
        let (mut d0, mut d1) = (decks[0].clone(), decks[1].clone());
        rng.shuffle(&mut d0);
        rng.shuffle(&mut d1);
        assert_eq!(
            g.state().turn().starting_player(),
            PlayerId(u8::try_from(first).unwrap_or(9))
        );
        assert_eq!(cards_in(&g, ZoneId::Library(P1)), d0);
        assert_eq!(cards_in(&g, ZoneId::Library(P2)), d1);
        assert!(
            g.state()
                .zone(ZoneId::Library(P1))
                .iter()
                .all(|id| knowledge(&g, *id) == Knowledge::default())
        );
        assert_eq!(
            g.state()
                .object(g.state().zone(ZoneId::Library(P1))[0])
                .map(GameObject::owner),
            Some(P1)
        );
    }

    #[test]
    fn fixed_first_player_takes_no_random_draw() {
        let decks = vec![mixed(12), mixed(9)];
        let g =
            Game::setup(lands(), &setup(decks.clone(), Some(P2))).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(g.state().turn().starting_player(), P2);
        let mut rng = GameRng::new(7);
        let (mut d0, mut d1) = (decks[0].clone(), decks[1].clone());
        rng.shuffle(&mut d0);
        rng.shuffle(&mut d1);
        assert_eq!(cards_in(&g, ZoneId::Library(P1)), d0);
        assert_eq!(cards_in(&g, ZoneId::Library(P2)), d1);
        // No first-player draw: the stream stands where the two shuffles left it.
        let mut g = g;
        assert_eq!(g.state_mut().procedure_mut().rng_mut().draws(), rng.draws());
    }

    fn commander_game(s: &GameSetup) -> Game {
        Game::setup(commander_pool(), s).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test] // CR 903.6
    fn setup_puts_commanders_in_the_command_zone_first() {
        let s = commander_setup();
        let g = commander_game(&s);
        let zone = g.state().zone(ZoneId::Command);
        assert_eq!(
            cards_in(&g, ZoneId::Command),
            [COMMANDER, PARTNER_RED, PARTNER_BLUE]
        );
        assert_eq!(
            zone.iter().map(|id| id.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        for (id, owner) in zone.iter().zip([P1, P3, P3]) {
            let o = g.state().object(*id).unwrap_or_else(|| panic!("no {id}"));
            assert_eq!((o.owner(), o.controller()), (owner, owner));
            assert_eq!(knowledge(&g, *id).identity, PlayerSet::all(3));
        }
        // No random draw: the libraries are those of the same game without
        // commanders.
        let mut without = s.clone();
        without.commanders = Vec::new();
        let without = commander_game(&without);
        for p in [P1, P2, P3] {
            assert_eq!(
                cards_in(&g, ZoneId::Library(p)),
                cards_in(&without, ZoneId::Library(p))
            );
        }
        assert_eq!(
            g.state().turn().starting_player(),
            without.state().turn().starting_player()
        );
        let table = g.state().commanders();
        assert_eq!(table.list().len(), 3);
        for (c, id) in table.list().iter().zip(zone) {
            assert_eq!(c.object(), Some(*id));
            assert!(table.is_commander(*id));
            assert_eq!(c.casts(), 0);
            assert_eq!([P1, P2, P3].map(|p| c.damage_to(p)), [0, 0, 0]);
        }
        assert!(without.state().commanders().list().is_empty());
    }

    #[test] // CR 903.3, CR 702.124
    fn more_than_two_commanders_is_refused() {
        let mut s = commander_setup();
        s.commanders = vec![Vec::new(), vec![COMMANDER, PARTNER_RED, PARTNER_BLUE]];
        assert_eq!(
            Game::setup(commander_pool(), &s).err(),
            Some(SetupError::TooManyCommanders { seat: 1, count: 3 })
        );
    }

    #[test]
    fn an_unknown_commander_is_refused() {
        let mut s = commander_setup();
        s.commanders = vec![Vec::new(), Vec::new(), vec![DefId(99)]];
        assert_eq!(
            Game::setup(commander_pool(), &s).err(),
            Some(SetupError::UnknownDef {
                seat: 2,
                def: DefId(99)
            })
        );
    }

    #[test] // F2
    fn setup_errors() {
        assert_eq!(err(vec![mixed(5)], None), SetupError::TooFewPlayers(1));
        assert_eq!(err(vec![mixed(5); 9], None), SetupError::TooManyPlayers(9));
        assert_eq!(
            err(vec![mixed(5), vec![DefId(99)]], None),
            SetupError::UnknownDef {
                seat: 1,
                def: DefId(99)
            }
        );
        assert_eq!(
            err(vec![mixed(5), mixed(5)], Some(PlayerId(5))),
            SetupError::BadFirstPlayer(PlayerId(5))
        );
    }

    #[test]
    fn setup_logs_game_started() {
        let g = Game::setup(lands(), &setup(vec![mixed(3), mixed(3)], Some(P1)))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            g.events(),
            &[Event::GameStarted {
                starting_player: P1
            }]
        );
    }
}
