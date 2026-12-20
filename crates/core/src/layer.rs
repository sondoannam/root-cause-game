//! The layers of the call stack, one per depth.

/// One layer of the call stack. Each depth is one layer, from the Frontend at
/// depth 1 down to the Root Cause at depth 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer {
    /// Depth 1: plain rooms and corridors, to learn the game.
    Frontend,
    /// Depth 2: a grid of rooms built from templates.
    ApiGateway,
    /// Depth 3: many small rooms.
    Services,
    /// Depth 4: long lanes joined by shafts.
    MessageQueue,
    /// Depth 5: caverns with rectangular tables cut into them.
    Database,
    /// Depth 6: winding tunnels.
    Kernel,
    /// Depth 7: ruins where almost every floor burns.
    Legacy,
    /// Depth 8: the arena at the bottom.
    RootCause,
}

impl Layer {
    /// Every layer, top first.
    pub const ALL: [Layer; 8] = [
        Layer::Frontend,
        Layer::ApiGateway,
        Layer::Services,
        Layer::MessageQueue,
        Layer::Database,
        Layer::Kernel,
        Layer::Legacy,
        Layer::RootCause,
    ];

    /// The layer at `depth` (1 is the Frontend); depths past the last are the
    /// Root Cause, and 0 counts as the Frontend.
    pub fn at_depth(depth: u32) -> Self {
        let i = usize::try_from(depth.saturating_sub(1)).unwrap_or(usize::MAX);
        Self::ALL[i.min(Self::ALL.len() - 1)]
    }

    /// The depth this layer is at.
    pub fn depth(self) -> u32 {
        let i = Self::ALL.iter().position(|l| *l == self).unwrap_or(0);
        u32::try_from(i).unwrap_or(0) + 1
    }

    /// The layer's name, as the player reads it.
    pub const fn name(self) -> &'static str {
        match self {
            Layer::Frontend => "Frontend",
            Layer::ApiGateway => "API Gateway",
            Layer::Services => "Services",
            Layer::MessageQueue => "Message Queue",
            Layer::Database => "Database",
            Layer::Kernel => "Kernel",
            Layer::Legacy => "Legacy",
            Layer::RootCause => "Root Cause",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths_and_layers_line_up() {
        for (i, layer) in Layer::ALL.iter().enumerate() {
            let depth = u32::try_from(i).unwrap() + 1;
            assert_eq!(Layer::at_depth(depth), *layer);
            assert_eq!(layer.depth(), depth);
        }
        assert_eq!(Layer::at_depth(0), Layer::Frontend);
        assert_eq!(Layer::at_depth(99), Layer::RootCause);
    }
}
