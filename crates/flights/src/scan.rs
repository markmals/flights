//! `flights scan`: SerpAPI has no date-range search, so a scan sends one search per outbound
//! date, trip length, and open-jaw orientation in a window, then filters and ranks what they
//! found locally.

pub mod plan;
pub mod rank;
pub mod report;
pub mod run;
pub mod window;

use schemars::JsonSchema;
use serde::Serialize;

use crate::itinerary::Itinerary;

/// One itinerary a scan found, with the trip it was found for.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanHit {
    pub outbound_date: String,
    /// Null for a one-way scan.
    pub return_date: Option<String>,
    /// Nights between the outbound and return dates; null for a one-way scan.
    pub nights: Option<u32>,
    /// Which city the trip flies into and out of: `in DUB / out SNN`, `RT DUB`, or the
    /// destination of a straight trip.
    pub orientation: String,
    pub itinerary: Itinerary,
}
