//! Viewport geometry from the original query window's streaming result layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GrowthStage {
    #[default]
    Initial,
    First,
    Second,
}

/// Return the available height and next stage for an anchored, unpinned streaming query.
pub fn streaming_viewport(
    content: f64,
    available: f64,
    screen: f64,
    maximum: f64,
    stage: GrowthStage,
) -> (f64, GrowthStage) {
    const TOLERANCE: f64 = 0.5;
    if content - available >= TOLERANCE && stage != GrowthStage::Second {
        let limit = screen.min(maximum);
        let first = (screen * 0.4).min(limit);
        let (height, next) = if stage == GrowthStage::Initial && first - available >= TOLERANCE {
            (first, GrowthStage::First)
        } else {
            ((screen * 0.7).min(limit), GrowthStage::Second)
        };
        if height - available >= TOLERANCE {
            return (height, next);
        }
    }
    (available, stage)
}
