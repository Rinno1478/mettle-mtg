//! The stack (CR 405). Always empty in E1.

use crate::ids::{ObjectId, PlayerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StackItem {
    pub(crate) object: ObjectId,
    pub(crate) controller: PlayerId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Stack {
    items: Vec<StackItem>,
}

impl Stack {
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
