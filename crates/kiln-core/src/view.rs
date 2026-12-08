//! What one player sees of the game. E1 starts minimal: who the viewer is,
//! and the pending decision when the viewer makes it.

use crate::decision::PendingDecision;
use crate::game::Game;
use crate::ids::PlayerId;

/// A player's borrowed window on a game.
#[derive(Debug, Clone, Copy)]
pub struct PlayerView<'g> {
    game: &'g Game,
    me: PlayerId,
}

impl<'g> PlayerView<'g> {
    pub fn me(&self) -> PlayerId {
        self.me
    }

    /// The pending decision, only when this player makes it.
    pub fn pending(&self) -> Option<&'g PendingDecision> {
        let game = self.game;
        game.pending().filter(|_| game.decider() == Some(self.me))
    }
}

impl Game {
    /// The view for `me`.
    pub fn view(&self, me: PlayerId) -> PlayerView<'_> {
        PlayerView { game: self, me }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;
    use crate::ids::PlayerId;
    use crate::testing::{lands, mixed, setup};

    #[test]
    fn only_the_decider_sees_the_decision() {
        let g = Game::new(lands(), &setup(vec![mixed(20); 2], Some(PlayerId(1))))
            .unwrap_or_else(|e| panic!("{e}"));
        let decider = g.decider().unwrap_or_else(|| panic!("over"));
        assert_eq!(decider, PlayerId(1));
        assert_eq!(g.view(decider).me(), decider);
        assert_eq!(g.view(decider).pending(), g.pending());
        assert!(g.view(PlayerId(0)).pending().is_none());
    }
}
