//! The structured error every failing command reports on stderr.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

/// A stable error code. Codes, exit statuses, and retryability are part of the CLI contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// Input is missing, malformed, or inconsistent, or SerpAPI rejected it.
    InvalidArgument,
    /// No SerpAPI key is set, or SerpAPI refused it.
    Unauthenticated,
    /// A named command, document, or archived search does not exist.
    NotFound,
    /// The SerpAPI account has no searches left.
    PreconditionFailed,
    /// SerpAPI is unreachable, throttled, or failing; retrying can succeed.
    Unavailable,
    /// A defect in `flights` itself, or a stdout that cannot take the result.
    Internal,
}

impl ErrorCode {
    /// Every code, in the order the reference lists them.
    pub const ALL: [ErrorCode; 6] = [
        ErrorCode::InvalidArgument,
        ErrorCode::Unauthenticated,
        ErrorCode::NotFound,
        ErrorCode::PreconditionFailed,
        ErrorCode::Unavailable,
        ErrorCode::Internal,
    ];

    /// The code as it appears in the error JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidArgument => "INVALID_ARGUMENT",
            ErrorCode::Unauthenticated => "UNAUTHENTICATED",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::PreconditionFailed => "PRECONDITION_FAILED",
            ErrorCode::Unavailable => "UNAVAILABLE",
            ErrorCode::Internal => "INTERNAL",
        }
    }

    /// The process exit status the code sets. Success is always 0.
    pub fn exit_status(self) -> u8 {
        match self {
            ErrorCode::InvalidArgument => 2,
            ErrorCode::Unauthenticated | ErrorCode::NotFound | ErrorCode::PreconditionFailed => 3,
            ErrorCode::Unavailable => 5,
            ErrorCode::Internal => 70,
        }
    }

    /// Whether running the same command again, unchanged, can succeed.
    pub fn retryable(self) -> bool {
        matches!(self, ErrorCode::Unavailable)
    }

    /// One sentence for the reference and `schema`.
    pub fn meaning(self) -> &'static str {
        match self {
            ErrorCode::InvalidArgument => {
                "Input is missing, malformed, or inconsistent, or SerpAPI rejected it; `details` \
                 names the argument and what it accepts. A rejected request costs no credit."
            }
            ErrorCode::Unauthenticated => {
                "SERPAPI_API_KEY is not set, or SerpAPI refused the key it holds."
            }
            ErrorCode::NotFound => {
                "A named command or document does not exist, or SerpAPI's archive holds no \
                 search with that ID (archived searches expire after 31 days)."
            }
            ErrorCode::PreconditionFailed => {
                "The SerpAPI account has no searches left this month; `flights account show` \
                 reports the plan and its renewal date."
            }
            ErrorCode::Unavailable => {
                "SerpAPI is unreachable, throttled past its hourly limit, or failing, even after \
                 retries; run the same command again later."
            }
            ErrorCode::Internal => {
                "A defect in flights itself, such as a SerpAPI response it cannot read, or a \
                 stdout that cannot take the result; `message` says which."
            }
        }
    }
}

/// A failed operation: what the agent needs to decide whether and how to recover.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: ErrorCode,
    pub message: String,
    /// Boxed so `Result<_, Failure>` stays small on the success path.
    pub details: Box<Value>,
    pub suggestions: Vec<String>,
}

impl Failure {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Failure {
        Failure {
            code,
            message: message.into(),
            details: Box::new(json!({})),
            suggestions: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_details(mut self, details: Value) -> Failure {
        self.details = Box::new(details);
        self
    }

    #[must_use]
    pub fn suggest(mut self, suggestion: impl Into<String>) -> Failure {
        self.suggestions.push(suggestion.into());
        self
    }

    pub fn invalid_argument(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::InvalidArgument, message)
    }

    pub fn unauthenticated(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::Unauthenticated, message)
    }

    pub fn not_found(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::NotFound, message)
    }

    pub fn precondition(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::PreconditionFailed, message)
    }

    pub fn unavailable(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::Unavailable, message)
    }

    pub fn internal(message: impl Into<String>) -> Failure {
        Failure::new(ErrorCode::Internal, message)
    }

    /// The document written to stderr; [`ErrorDocument`] is its schema.
    pub fn to_json(&self) -> Value {
        json!({
            "error": {
                "code": self.code.as_str(),
                "message": self.message,
                "retryable": self.code.retryable(),
                "details": self.details,
                "suggestions": self.suggestions,
            }
        })
    }
}

/// What a failing command writes to stderr, as one JSON document.
#[derive(Serialize, JsonSchema)]
pub struct ErrorDocument {
    pub error: ErrorBody,
}

#[derive(Serialize, JsonSchema)]
pub struct ErrorBody {
    /// Stable code; branch on this, not on the message.
    pub code: ErrorCode,
    /// One sentence for a person.
    pub message: String,
    /// Whether running the same command again, unchanged, can succeed.
    pub retryable: bool,
    /// Facts about the failure, such as the argument, the value, or SerpAPI's HTTP status.
    pub details: Value,
    /// Commands or changes that recover from the failure, most useful first.
    pub suggestions: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_carries_every_contract_field() {
        let document = Failure::unauthenticated("no key")
            .with_details(json!({ "variable": "SERPAPI_API_KEY" }))
            .suggest("export SERPAPI_API_KEY=<key>")
            .to_json();
        assert_eq!(document["error"]["code"], "UNAUTHENTICATED");
        assert_eq!(document["error"]["retryable"], false);
        assert_eq!(document["error"]["details"]["variable"], "SERPAPI_API_KEY");
        assert_eq!(document["error"]["suggestions"][0], "export SERPAPI_API_KEY=<key>");
    }

    #[test]
    fn only_an_unavailable_serpapi_is_retryable() {
        let retryable: Vec<ErrorCode> =
            ErrorCode::ALL.into_iter().filter(|code| code.retryable()).collect();
        assert_eq!(retryable, [ErrorCode::Unavailable]);
    }
}
