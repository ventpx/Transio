//! Wire entry point for the Swift behavior replay.
#[path = "layout.rs"]
mod layout;
use layout::{GrowthStage, streaming_viewport};

pub fn viewport(
    content: f64,
    available: f64,
    screen: f64,
    maximum: f64,
    raw: i64,
) -> Result<Vec<f64>, String> {
    let stage = match raw {
        0 => GrowthStage::Initial,
        1 => GrowthStage::First,
        2 => GrowthStage::Second,
        _ => return Ok(Vec::new()),
    };
    let (height, next) = streaming_viewport(content, available, screen, maximum, stage);
    Ok(vec![height, next as i32 as f64])
}
