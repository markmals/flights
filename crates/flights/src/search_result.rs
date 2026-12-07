//! The result of one Google Flights search, read from a SerpAPI response: shared by
//! `flights search` and `flights archive get`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::NAME;
use crate::failure::Failure;
use crate::itinerary::{self, Itinerary};
use crate::render;
use crate::response::{RenderCsv, RenderText};

/// Where a search stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SearchStatus {
    /// Nothing was sent; the result shows the request a real run sends.
    DryRun,
    /// SerpAPI accepted the search and has not finished it; read it later with
    /// `flights archive get <searchId>`.
    Pending,
    /// SerpAPI finished the search. No itineraries means Google found none; `notice` says so.
    Completed,
    /// SerpAPI could not finish the search; `notice` says why. Only an archived search reports
    /// this: a failing `flights search` exits with an error instead.
    Failed,
}

/// One search and what it found.
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub status: SearchStatus,
    /// SerpAPI's ID for the search: `flights archive get <searchId>` reads it again, free, for
    /// 31 days. Null for a dry run.
    pub search_id: Option<String>,
    /// The SerpAPI parameters of the search, never the API key.
    pub request: BTreeMap<String, String>,
    /// Google's best flights first, then the others.
    pub itineraries: Vec<Itinerary>,
    /// Google's price insight as SerpAPI returns it: `lowest_price`, `price_level`,
    /// `typical_price_range`, `price_history`.
    pub price_insights: Option<Value>,
    /// The booking options of a search with --booking-token, as SerpAPI returns them.
    pub booking_options: Option<Value>,
    /// What SerpAPI reported instead of results, such as no flights for the query, or why the
    /// search failed.
    pub notice: Option<String>,
    /// The page itself, for a search with --serp-output html or md.
    pub body: Option<String>,
    /// SerpAPI's response as returned, with --raw.
    pub response: Option<Value>,
    /// What a dry run cannot promise about the real one.
    pub caveats: Vec<String>,
}

impl SearchResult {
    /// The result of a dry run: the request, and what it cannot promise.
    pub fn dry_run(request: BTreeMap<String, String>, caveats: Vec<String>) -> SearchResult {
        SearchResult { caveats, ..SearchResult::empty(SearchStatus::DryRun, request) }
    }

    /// A search whose answer is a page rather than JSON.
    pub fn page(request: BTreeMap<String, String>, body: String) -> SearchResult {
        SearchResult { body: Some(body), ..SearchResult::empty(SearchStatus::Completed, request) }
    }

    fn empty(status: SearchStatus, request: BTreeMap<String, String>) -> SearchResult {
        SearchResult {
            status,
            search_id: None,
            request,
            itineraries: Vec::new(),
            price_insights: None,
            booking_options: None,
            notice: None,
            body: None,
            response: None,
            caveats: Vec::new(),
        }
    }

    /// Reads a SerpAPI Google Flights response. `request` is the search's parameters; `None`
    /// takes them from the response's `search_parameters`. `raw` keeps the response whole.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the response holds itineraries this version cannot read.
    pub fn from_response(
        mut response: Value,
        request: Option<BTreeMap<String, String>>,
        raw: bool,
    ) -> Result<SearchResult, Failure> {
        let metadata = &response["search_metadata"];
        let status = match metadata["status"].as_str() {
            Some("Queued" | "Processing") => SearchStatus::Pending,
            Some("Error") => SearchStatus::Failed,
            _ => SearchStatus::Completed,
        };
        let search_id = metadata["id"].as_str().map(str::to_string);
        let itineraries = itinerary::read(&response)?;
        let request = request.unwrap_or_else(|| parameters(&response["search_parameters"]));
        let notice = response["error"].as_str().map(str::to_string);
        let (price_insights, booking_options) = if raw {
            (response.get("price_insights").cloned(), response.get("booking_options").cloned())
        } else {
            (
                response.get_mut("price_insights").map(Value::take),
                response.get_mut("booking_options").map(Value::take),
            )
        };
        let response = raw.then_some(response);
        Ok(SearchResult {
            status,
            search_id,
            request,
            itineraries,
            price_insights,
            booking_options,
            notice,
            body: None,
            response,
            caveats: Vec::new(),
        })
    }

    fn currency(&self) -> &str {
        self.request.get("currency").map_or("USD", String::as_str)
    }
}

/// `search_parameters` as strings, without the engine every search shares.
fn parameters(value: &Value) -> BTreeMap<String, String> {
    let Some(fields) = value.as_object() else {
        return BTreeMap::new();
    };
    fields
        .iter()
        .filter(|(name, _)| name.as_str() != "engine")
        .map(|(name, value)| {
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_string);
            (name.clone(), value)
        })
        .collect()
}

impl RenderText for SearchResult {
    fn render_text(&self) -> String {
        match self.status {
            SearchStatus::DryRun => {
                let mut text = String::from("Dry run: nothing was sent. The search would send\n");
                for (name, value) in &self.request {
                    text.push_str(&format!("  {name}={value}\n"));
                }
                for caveat in &self.caveats {
                    text.push_str(&format!("Note: {caveat}\n"));
                }
                text
            }
            SearchStatus::Pending => format!(
                "SerpAPI accepted search {id} and has not finished it.\nRead it later: {NAME} \
                 archive get {id}\n",
                id = self.search_id.as_deref().unwrap_or("?")
            ),
            SearchStatus::Failed => {
                format!(
                    "The search failed: {}\n",
                    self.notice.as_deref().unwrap_or("no reason given")
                )
            }
            SearchStatus::Completed => match &self.body {
                Some(body) => body.clone(),
                None => self.itinerary_table(),
            },
        }
    }
}

impl SearchResult {
    fn itinerary_table(&self) -> String {
        if self.itineraries.is_empty() {
            return match &self.notice {
                Some(notice) => format!("No flights found: {notice}\n"),
                None => "No flights found.\n".to_string(),
            };
        }
        let currency = self.currency();
        let mut lines: Vec<String> = Vec::new();
        if let Some(insights) = &self.price_insights {
            let lowest = render::price(insights["lowest_price"].as_f64(), currency);
            let level = insights["price_level"]
                .as_str()
                .map(|level| format!(" ({level})"))
                .unwrap_or_default();
            let typical = match (
                insights["typical_price_range"][0].as_f64(),
                insights["typical_price_range"][1].as_f64(),
            ) {
                (Some(low), Some(high)) => format!(
                    ", typical {}–{}",
                    render::price(Some(low), currency),
                    render::price(Some(high), currency)
                ),
                _ => String::new(),
            };
            lines.push(format!("Price insight: lowest {lowest}{level}{typical}"));
            lines.push(String::new());
        }
        let mut section = None;
        for itinerary in &self.itineraries {
            if section != Some(itinerary.best) {
                lines.push(if itinerary.best { "Best:" } else { "Other:" }.to_string());
                section = Some(itinerary.best);
            }
            lines.push(format!("  {}", render::itinerary_line(itinerary, currency)));
        }
        lines.push(String::new());
        lines.push(format!("{} itineraries.", self.itineraries.len()));
        lines.join("\n")
    }
}

impl RenderCsv for SearchResult {
    fn render_csv(&self) -> String {
        let mut header = vec!["best"];
        header.extend_from_slice(render::ITINERARY_COLUMNS);
        let mut rows = vec![render::csv_row(&header)];
        for itinerary in &self.itineraries {
            let mut cells = vec![itinerary.best.to_string()];
            cells.extend(render::itinerary_cells(itinerary));
            rows.push(render::csv_row(&cells));
        }
        rows.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn response(status: &str) -> Value {
        json!({
            "search_metadata": { "id": "abc123", "status": status },
            "search_parameters": { "engine": "google_flights", "departure_id": "AUS", "adults": 1 },
            "best_flights": [{ "price": 742, "flights": [] }],
            "other_flights": [{ "price": 999, "flights": [] }],
            "price_insights": { "lowest_price": 742, "price_level": "low", "typical_price_range": [700, 1200] }
        })
    }

    #[test]
    fn the_status_follows_serpapis_search_metadata() {
        for (serpapi, status) in [
            ("Success", SearchStatus::Completed),
            ("Queued", SearchStatus::Pending),
            ("Processing", SearchStatus::Pending),
            ("Error", SearchStatus::Failed),
        ] {
            let result = SearchResult::from_response(response(serpapi), None, false).unwrap();
            assert_eq!(result.status, status, "{serpapi}");
        }
    }

    #[test]
    fn reads_the_request_from_the_response_without_the_engine() {
        let result = SearchResult::from_response(response("Success"), None, false).unwrap();
        assert_eq!(result.search_id.as_deref(), Some("abc123"));
        let expected: BTreeMap<String, String> =
            [("adults", "1"), ("departure_id", "AUS")].map(|(k, v)| (k.into(), v.into())).into();
        assert_eq!(result.request, expected);
    }

    #[test]
    fn no_flights_is_a_completed_search_with_a_notice() {
        let response = json!({
            "search_metadata": { "id": "x", "status": "Success" },
            "error": "Google Flights hasn't returned any results for this query."
        });
        let result = SearchResult::from_response(response, None, false).unwrap();
        assert_eq!(result.status, SearchStatus::Completed);
        assert!(result.itineraries.is_empty());
        assert!(result.render_text().starts_with("No flights found: Google Flights"));
    }

    #[test]
    fn the_table_shows_the_insight_sections_and_count() {
        let result = SearchResult::from_response(response("Success"), None, false).unwrap();
        let table = result.render_text();
        assert!(table.contains("Price insight: lowest $742 (low), typical $700–$1,200"), "{table}");
        assert!(table.contains("Best:") && table.contains("Other:"), "{table}");
        assert!(table.ends_with("2 itineraries."), "{table}");
    }

    #[test]
    fn raw_keeps_the_whole_response() {
        let kept = SearchResult::from_response(response("Success"), None, true).unwrap();
        assert_eq!(kept.response.unwrap()["search_metadata"]["id"], "abc123");
        assert!(kept.price_insights.is_some());
        let dropped = SearchResult::from_response(response("Success"), None, false).unwrap();
        assert!(dropped.response.is_none() && dropped.price_insights.is_some());
    }
}
