//! What `flights scan` reports: its plan, what it found, and what failed, for JSON, people,
//! and spreadsheets.

use schemars::JsonSchema;
use serde::Serialize;

use crate::dates;
use crate::failure::{ErrorCode, Failure};
use crate::render;
use crate::response::{RenderCsv, RenderText};
use crate::scan::ScanHit;
use crate::scan::plan::{PlannedSearch, Scan};

/// Where a scan stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ScanStatus {
    /// Nothing was sent; `plan.trips` lists every search the real scan sends.
    DryRun,
    /// Every planned search was sent and answered.
    Completed,
    /// Some searches failed or were not sent; `failures` and `notRun` say which, and the
    /// itineraries are from the rest.
    Partial,
}

/// A scan: its plan, and what it found.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub status: ScanStatus,
    pub plan: PlanSummary,
    /// The currency of every price: --currency, else USD.
    pub currency: String,
    /// Searches sent, failed ones included; each cost at most one credit.
    pub sent: usize,
    /// Itineraries that passed the filters, before --top and --per-date.
    pub matches: usize,
    /// The itineraries kept, best first.
    pub items: Vec<ScanHit>,
    pub failures: Vec<ScanFailure>,
    /// Searches not sent because a refused key or an empty account stopped the scan.
    pub not_run: usize,
    /// What a dry run cannot promise about the real one.
    pub caveats: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    /// Searches in the plan; the real scan costs at most this many credits.
    pub searches: usize,
    pub max_credits: u64,
    /// Outbound dates in the window, after --dow.
    pub outbound_dates: usize,
    pub by_orientation: Vec<OrientationCount>,
    /// Every planned search, for a dry run; null otherwise.
    pub trips: Option<Vec<PlannedTrip>>,
}

#[derive(Serialize, JsonSchema)]
pub struct OrientationCount {
    pub orientation: String,
    pub searches: usize,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlannedTrip {
    pub outbound_date: String,
    pub return_date: Option<String>,
    pub nights: Option<u32>,
    pub orientation: String,
}

/// A search of the scan that failed.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanFailure {
    pub outbound_date: String,
    pub return_date: Option<String>,
    pub orientation: String,
    pub code: ErrorCode,
    pub message: String,
}

impl ScanFailure {
    pub fn new(search: &PlannedSearch, failure: Failure) -> ScanFailure {
        ScanFailure {
            outbound_date: dates::format(search.outbound_date),
            return_date: search.return_date.map(dates::format),
            orientation: search.orientation.clone(),
            code: failure.code,
            message: failure.message,
        }
    }
}

impl PlanSummary {
    /// The plan in numbers; with `trips`, every planned search too.
    pub fn new(
        scan: &Scan,
        searches: &[PlannedSearch],
        max_credits: u64,
        trips: bool,
    ) -> PlanSummary {
        let mut by_orientation: Vec<OrientationCount> = Vec::new();
        for search in searches {
            match by_orientation.iter_mut().find(|count| count.orientation == search.orientation) {
                Some(count) => count.searches += 1,
                None => by_orientation.push(OrientationCount {
                    orientation: search.orientation.clone(),
                    searches: 1,
                }),
            }
        }
        PlanSummary {
            searches: searches.len(),
            max_credits,
            outbound_dates: scan.window.outbound_dates(&scan.weekdays).len(),
            by_orientation,
            trips: trips.then(|| {
                searches
                    .iter()
                    .map(|search| PlannedTrip {
                        outbound_date: dates::format(search.outbound_date),
                        return_date: search.return_date.map(dates::format),
                        nights: search.nights,
                        orientation: search.orientation.clone(),
                    })
                    .collect()
            }),
        }
    }
}

impl ScanResult {
    /// A scan that found nothing yet.
    pub fn new(status: ScanStatus, plan: PlanSummary, currency: String) -> ScanResult {
        ScanResult {
            status,
            plan,
            currency,
            sent: 0,
            matches: 0,
            items: Vec::new(),
            failures: Vec::new(),
            not_run: 0,
            caveats: Vec::new(),
        }
    }

    fn plan_text(&self) -> String {
        let mut text = format!(
            "Plan: {} searches over {} outbound dates, at most {} credits (cached repeats are \
             free).\nBudget: --max-credits {}.\nBy orientation:\n",
            self.plan.searches, self.plan.outbound_dates, self.plan.searches, self.plan.max_credits
        );
        for count in &self.plan.by_orientation {
            text.push_str(&format!("  {:<22} {}\n", count.orientation, count.searches));
        }
        text
    }
}

impl RenderText for ScanResult {
    fn render_text(&self) -> String {
        if self.status == ScanStatus::DryRun {
            return self.plan_text();
        }
        let mut lines = Vec::new();
        if self.items.is_empty() {
            lines.push("No matching flights found across the scanned window.".to_string());
        } else {
            lines.push(format!(
                "{:<11} {:<11} {:<20} PRICE / DETAILS",
                "DEPART", "RETURN", "ORIENTATION"
            ));
            for hit in &self.items {
                lines.push(format!(
                    "{:<11} {:<11} {:<20} {}",
                    hit.outbound_date,
                    hit.return_date.as_deref().unwrap_or("—"),
                    hit.orientation,
                    render::itinerary_line(&hit.itinerary, &self.currency)
                ));
            }
        }
        lines.push(String::new());
        lines.push(format!(
            "{} of {} matches shown, from {} searches.",
            self.items.len(),
            self.matches,
            self.sent
        ));
        if self.status == ScanStatus::Partial {
            lines.push(format!(
                "{} searches failed and {} were not sent.",
                self.failures.len(),
                self.not_run
            ));
        }
        lines.join("\n")
    }
}

impl RenderCsv for ScanResult {
    fn render_csv(&self) -> String {
        let mut header = vec!["outbound_date", "return_date", "nights", "orientation"];
        header.extend_from_slice(render::ITINERARY_COLUMNS);
        let mut rows = vec![render::csv_row(&header)];
        for hit in &self.items {
            let mut cells = vec![
                hit.outbound_date.clone(),
                hit.return_date.clone().unwrap_or_default(),
                hit.nights.map(|nights| nights.to_string()).unwrap_or_default(),
                hit.orientation.clone(),
            ];
            cells.extend(render::itinerary_cells(&hit.itinerary));
            rows.push(render::csv_row(&cells));
        }
        rows.join("\n")
    }
}
