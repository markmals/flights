//! Sends a scan's searches, a few at a time. A search that fails is recorded and skipped; a
//! failure no later search can escape, a refused key or an account out of searches, stops the
//! searches not yet sent.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::dates;
use crate::failure::{ErrorCode, Failure};
use crate::itinerary;
use crate::scan::ScanHit;
use crate::scan::plan::PlannedSearch;
use crate::search_result::{SearchResult, SearchStatus};
use crate::serpapi::{Client, Reply};

/// What sending a plan came to.
pub struct Outcome {
    /// Every itinerary found, in plan order.
    pub hits: Vec<ScanHit>,
    /// The searches that failed, by their position in the plan, in plan order.
    pub failures: Vec<(usize, Failure)>,
    /// Searches sent, failed ones included.
    pub sent: usize,
    /// Searches never sent because an earlier failure stopped the scan.
    pub not_run: usize,
}

/// One search's position in the plan, and the itineraries it found or why it failed.
type Answer = (usize, Result<Vec<itinerary::Itinerary>, Failure>);

/// Sends every search of `plan`, `concurrency` at a time; `progress` hears how many are done.
pub fn run(
    client: &Client,
    plan: &[PlannedSearch],
    concurrency: usize,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Outcome {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let stopped = AtomicBool::new(false);
    let answers: Mutex<Vec<Answer>> = Mutex::new(Vec::with_capacity(plan.len()));
    let worker = || {
        loop {
            if stopped.load(Ordering::SeqCst) {
                return;
            }
            let index = next.fetch_add(1, Ordering::SeqCst);
            let Some(search) = plan.get(index) else {
                return;
            };
            let answer = itineraries(client, search);
            if let Err(failure) = &answer
                && matches!(
                    failure.code,
                    ErrorCode::Unauthenticated | ErrorCode::PreconditionFailed
                )
            {
                stopped.store(true, Ordering::SeqCst);
            }
            answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((index, answer));
            progress(done.fetch_add(1, Ordering::SeqCst) + 1, plan.len());
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..concurrency.clamp(1, plan.len().max(1)) {
            scope.spawn(worker);
        }
    });

    let mut answers = answers.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    answers.sort_by_key(|(index, _)| *index);
    let sent = answers.len();
    let mut outcome =
        Outcome { hits: Vec::new(), failures: Vec::new(), sent, not_run: plan.len() - sent };
    for (index, answer) in answers {
        let search = &plan[index];
        match answer {
            Ok(itineraries) => {
                outcome.hits.extend(itineraries.into_iter().map(|itinerary| ScanHit {
                    outbound_date: dates::format(search.outbound_date),
                    return_date: search.return_date.map(dates::format),
                    nights: search.nights,
                    orientation: search.orientation.clone(),
                    itinerary,
                }))
            }
            Err(failure) => outcome.failures.push((index, failure)),
        }
    }
    outcome
}

/// The itineraries one search found. No flights for a date is an empty list, not a failure.
fn itineraries(
    client: &Client,
    search: &PlannedSearch,
) -> Result<Vec<itinerary::Itinerary>, Failure> {
    let Reply::Json(response) = client.search(&search.query)? else {
        return Err(Failure::internal("SerpAPI answered a scan's JSON search with a page"));
    };
    let result = SearchResult::from_response(response, None, false)?;
    if result.status == SearchStatus::Failed {
        return Err(Failure::unavailable(
            result.notice.unwrap_or_else(|| "SerpAPI could not finish the search".to_string()),
        ));
    }
    Ok(result.itineraries)
}
