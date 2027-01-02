//! Crate-wide error type. Module-level errors fold into these variants;
//! keep messages free of secret material (D-0005).

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("config: {0}")]
    Config(String),

    #[error("state: {0}")]
    State(#[from] rusqlite::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    // Field is `origin`, not `source`: thiserror treats a field literally
    // named `source` as the error-chain source, which demands StdError.
    #[error("source {origin}: {message}")]
    Source { origin: String, message: String },

    #[error("llm provider {provider}: {message}")]
    Llm { provider: String, message: String },

    #[error("alert sink: {0}")]
    Alert(String),

    #[error("filter rule: {0}")]
    Filter(String),

    #[error("invalid finding transition: {from} -> {to}")]
    InvalidTransition { from: String, to: String },

    #[error("web: {0}")]
    Web(String),
}

impl Error {
    pub fn source(origin: impl Into<String>, message: impl Into<String>) -> Self {
        Error::Source {
            origin: origin.into(),
            message: message.into(),
        }
    }

    pub fn llm(provider: impl Into<String>, message: impl Into<String>) -> Self {
        Error::Llm {
            provider: provider.into(),
            message: message.into(),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
