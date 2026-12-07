//! What a command hands back: its result, renderings for humans, and stderr warnings.

use serde::Serialize;
use serde_json::Value;

/// A rendering of a result for `--output text`.
pub trait RenderText {
    fn render_text(&self) -> String;
}

/// A rendering of a result for `--output csv`: a header row, then one row per itinerary.
pub trait RenderCsv {
    fn render_csv(&self) -> String;
}

/// A successful command's outcome. The result goes to stdout; warnings go to stderr.
#[derive(Debug)]
pub struct Response {
    pub result: Value,
    pub text: String,
    /// The CSV rendering, for the commands whose registry entry offers `--output csv`.
    pub csv: Option<String>,
    /// Diagnostics for stderr, such as searches of a scan that failed.
    pub warnings: Vec<String>,
}

impl Response {
    /// # Panics
    ///
    /// When `result` fails to serialize, which the derived `Serialize` of this crate's result
    /// types never does.
    pub fn new<T: Serialize + RenderText>(result: &T) -> Response {
        Response {
            result: serde_json::to_value(result).expect("command results serialize to JSON"),
            text: result.render_text(),
            csv: None,
            warnings: Vec::new(),
        }
    }

    /// A response that `--output csv` can also render.
    pub fn with_rows<T: Serialize + RenderText + RenderCsv>(result: &T) -> Response {
        Response { csv: Some(result.render_csv()), ..Response::new(result) }
    }

    #[must_use]
    pub fn warn(mut self, warning: impl Into<String>) -> Response {
        self.warnings.push(warning.into());
        self
    }
}
