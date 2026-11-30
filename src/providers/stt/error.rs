//! Error classification, ErrorInfo extraction, and circuit-breaker mapping for the STT service.

use std::{error::Error, fmt};

use prost::Message;
use tonic::Status;

use crate::grpc::rpc::error_details::{ErrorInfo, Status as RpcStatus};
use crate::grpc::stt::v1::ErrorCode;

/// Type URL of `google.rpc.ErrorInfo` inside status details (contract §1).
const ERROR_INFO_TYPE_URL: &str = "type.googleapis.com/google.rpc.ErrorInfo";

/// Whether a failed call counts toward opening the service breaker.
///
/// Contract §4/§1: only transport, timeouts, and internal-like statuses are
/// breaker failures; contract answers (validation, auth, language unsupported,
/// provider unavailable, capacity limits) mean a healthy service and the caller simply
/// degrades without opening the breaker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SttFailure {
    /// Transport, deadline, or internal failure: breaker counts it.
    Transient,
    /// Service refused the call or reported upstream provider issues: degrade without opening breaker.
    ServiceRefused,
}

impl SttFailure {
    /// True when this failure must advance the circuit breaker.
    pub fn is_transient(self) -> bool {
        matches!(self, Self::Transient)
    }
}

/// Decodes the contract `reason` from `google.rpc.ErrorInfo` status details;
/// `None` when the status carries no recognizable ErrorInfo.
pub fn error_reason(status: &Status) -> Option<String> {
    let rich = RpcStatus::decode(status.details()).ok()?;
    let any = rich.details.first()?;
    if any.type_url != ERROR_INFO_TYPE_URL {
        return None;
    }
    let info = ErrorInfo::decode(any.value.as_slice()).ok()?;
    Some(info.reason)
}

/// Classifies a failed gRPC status by contract reason (preferred) or gRPC code.
pub fn classify(status: &Status) -> SttFailure {
    match error_reason(status).as_deref() {
        Some("unauthorized")
        | Some("invalid_request")
        | Some("language_unsupported")
        | Some("limit_exceeded")
        | Some("provider_unavailable")
        | Some("providers_unavailable") => SttFailure::ServiceRefused,
        Some("deadline_exceeded") | Some("internal") => SttFailure::Transient,
        // No ErrorInfo: fall back to transport-oriented gRPC codes.
        Some(_) | None => match status.code() {
            tonic::Code::Unavailable
            | tonic::Code::DeadlineExceeded
            | tonic::Code::Cancelled
            | tonic::Code::Internal
            | tonic::Code::Unknown
            | tonic::Code::Unimplemented => SttFailure::Transient,
            _ => SttFailure::ServiceRefused,
        },
    }
}

/// Classifies a typed `ServerEvent.error` by its `ErrorCode`.
///
/// Same contract rule as the status classifier: a typed error always comes from a
/// healthy service, so `DEADLINE_EXCEEDED` and an unspecified code are transient
/// (deadline, unclassified contract violation) while every refusal degrades the
/// caller without advancing the breaker.
pub fn classify_event_error(code: ErrorCode) -> SttFailure {
    match code {
        ErrorCode::InvalidInput
        | ErrorCode::LanguageUnsupported
        | ErrorCode::ProviderUnavailable
        | ErrorCode::LimitExceeded => SttFailure::ServiceRefused,
        ErrorCode::DeadlineExceeded | ErrorCode::Unspecified => SttFailure::Transient,
    }
}

/// Wire name of a typed `ServerEvent.error` code, matching the contract spelling.
pub fn event_code_name(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::InvalidInput => "invalid_input",
        ErrorCode::LanguageUnsupported => "language_unsupported",
        ErrorCode::ProviderUnavailable => "provider_unavailable",
        ErrorCode::LimitExceeded => "limit_exceeded",
        ErrorCode::DeadlineExceeded => "deadline_exceeded",
        ErrorCode::Unspecified => "unspecified",
    }
}

/// Client-side error produced by the STT service client or proxy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SttClientError {
    message: String,
    reason: Option<String>,
    code: Option<tonic::Code>,
    event_code: Option<ErrorCode>,
    transient: bool,
}

impl SttClientError {
    /// Creates a safe error with no gRPC status.
    pub fn safe(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            reason: None,
            code: None,
            event_code: None,
            transient: false,
        }
    }

    /// Creates a transient error that counts toward opening the breaker.
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            reason: None,
            code: None,
            event_code: None,
            transient: true,
        }
    }

    /// Wraps a gRPC status, extracting ErrorInfo reason and classifying transience.
    pub fn from_status(context: &str, status: &Status) -> Self {
        let reason = error_reason(status);
        let failure = classify(status);
        Self {
            message: format!("{context} failed (code={:?})", status.code()),
            reason,
            code: Some(status.code()),
            event_code: None,
            transient: failure.is_transient(),
        }
    }

    /// Wraps a typed `ServerEvent.error`.
    ///
    /// Like [`Self::from_status`], the summary never carries the service message
    /// text: the typed code is enough to log and map the failure.
    pub fn from_event_error(code: ErrorCode) -> Self {
        let failure = classify_event_error(code);
        Self {
            message: format!("Recognize stream failed (event={})", event_code_name(code)),
            reason: Some(event_code_name(code).to_owned()),
            code: None,
            event_code: Some(code),
            transient: failure.is_transient(),
        }
    }

    /// Decoded ErrorInfo reason, or the wire name of the typed event code.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Optional gRPC status code.
    pub fn code(&self) -> Option<tonic::Code> {
        self.code
    }

    /// Optional server event error code.
    pub fn event_code(&self) -> Option<ErrorCode> {
        self.event_code
    }

    /// True when this error represents a transport or transient failure.
    pub fn is_transient(&self) -> bool {
        self.transient
    }
}

impl fmt::Display for SttClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for SttClientError {}
