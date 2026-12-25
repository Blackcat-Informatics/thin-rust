// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Original standard I/O failures with borrowed native metadata.

use std::boxed::Box;
use std::fmt::{self, Write as _};
use std::string::String;
use std::sync::{Arc, OnceLock};

use crate::{ErrorValue, ErrorVisitor, NativeError, StructuredError};

/// Portable name of an original I/O kind, when the standard category is known.
/// Unknown categories retain their native discriminant through structured inspection.
#[must_use]
pub fn io_error_kind_name(kind: std::io::ErrorKind) -> Option<&'static str> {
    match kind {
        std::io::ErrorKind::NotFound => Some("not-found"),
        std::io::ErrorKind::PermissionDenied => Some("permission-denied"),
        std::io::ErrorKind::ConnectionRefused => Some("connection-refused"),
        std::io::ErrorKind::ConnectionReset => Some("connection-reset"),
        std::io::ErrorKind::HostUnreachable => Some("host-unreachable"),
        std::io::ErrorKind::NetworkUnreachable => Some("network-unreachable"),
        std::io::ErrorKind::ConnectionAborted => Some("connection-aborted"),
        std::io::ErrorKind::NotConnected => Some("not-connected"),
        std::io::ErrorKind::AddrInUse => Some("address-in-use"),
        std::io::ErrorKind::AddrNotAvailable => Some("address-not-available"),
        std::io::ErrorKind::NetworkDown => Some("network-down"),
        std::io::ErrorKind::BrokenPipe => Some("broken-pipe"),
        std::io::ErrorKind::AlreadyExists => Some("already-exists"),
        std::io::ErrorKind::WouldBlock => Some("would-block"),
        std::io::ErrorKind::NotADirectory => Some("not-a-directory"),
        std::io::ErrorKind::IsADirectory => Some("is-a-directory"),
        std::io::ErrorKind::DirectoryNotEmpty => Some("directory-not-empty"),
        std::io::ErrorKind::ReadOnlyFilesystem => Some("read-only-filesystem"),
        std::io::ErrorKind::StaleNetworkFileHandle => Some("stale-network-file-handle"),
        std::io::ErrorKind::InvalidInput => Some("invalid-input"),
        std::io::ErrorKind::InvalidData => Some("invalid-data"),
        std::io::ErrorKind::TimedOut => Some("timed-out"),
        std::io::ErrorKind::WriteZero => Some("write-zero"),
        std::io::ErrorKind::StorageFull => Some("storage-full"),
        std::io::ErrorKind::NotSeekable => Some("not-seekable"),
        std::io::ErrorKind::QuotaExceeded => Some("quota-exceeded"),
        std::io::ErrorKind::FileTooLarge => Some("file-too-large"),
        std::io::ErrorKind::ResourceBusy => Some("resource-busy"),
        std::io::ErrorKind::ExecutableFileBusy => Some("executable-file-busy"),
        std::io::ErrorKind::Deadlock => Some("deadlock"),
        std::io::ErrorKind::CrossesDevices => Some("crosses-devices"),
        std::io::ErrorKind::TooManyLinks => Some("too-many-links"),
        std::io::ErrorKind::InvalidFilename => Some("invalid-filename"),
        std::io::ErrorKind::ArgumentListTooLong => Some("argument-list-too-long"),
        std::io::ErrorKind::Interrupted => Some("interrupted"),
        std::io::ErrorKind::Unsupported => Some("unsupported"),
        std::io::ErrorKind::UnexpectedEof => Some("unexpected-eof"),
        std::io::ErrorKind::OutOfMemory => Some("out-of-memory"),
        std::io::ErrorKind::Other => Some("other"),
        _ => None,
    }
}

impl StructuredError for std::io::ErrorKind {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        // Public stable categories have portable names. The standard library
        // also produces hidden categories and may add further ones. Retain
        // their actual unit discriminant rather than calling them Other or
        // formatting them. This native value is not a persistent identity.
        visitor.variant("std-io-kind");
        visit_io_kind_fields(*self, visitor);
    }
}

fn visit_io_kind_fields(kind: std::io::ErrorKind, visitor: &mut dyn ErrorVisitor<'_>) {
    visitor.value(
        Some("name"),
        io_error_kind_name(kind).map_or(ErrorValue::Absent, ErrorValue::Code),
    );
    visitor.value(
        Some("native_discriminant"),
        ErrorValue::Unsigned(kind as u128),
    );
}

/// The text `value` displays. A `Display` that reports a failure gives the
/// text it wrote before failing.
fn rendered(value: &dyn fmt::Display) -> String {
    let mut text = String::new();
    // The failure of a broken `Display` is not a reason to lose the capture.
    let _ = write!(text, "{value}");
    text
}

struct Payload {
    kind: std::io::ErrorKind,
    raw_os_error: Option<i32>,
    external_message: Option<String>,
    rendered: OnceLock<String>,
    original: std::io::Error,
}

struct NativeIoCause {
    cause: Box<dyn NativeError>,
}
impl fmt::Debug for NativeIoCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeIoCause").finish_non_exhaustive()
    }
}

impl StructuredError for NativeIoCause {
    crate::error_visit! {
        @record self { cause } => "std-io-native-cause" { "cause" => Cause(&*self.cause) }
    }
}

impl fmt::Display for NativeIoCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.cause, f)
    }
}
impl std::error::Error for NativeIoCause {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.cause)
    }
}

/// Carry a known structured cause through the standard I/O error channel.
///
/// No formatting occurs here or when [`IoFailure`] captures this error. Native
/// fields remain inspectable after `Read`/`Write` has erased the concrete type.
/// Human presentation is rendered only when explicitly requested.
///
/// The call makes three allocations: one box that holds the cause behind its
/// erased type, so that it can be found again by one concrete type, and the
/// two that `std::io::Error::new` makes for any custom payload. A cause of
/// size zero needs no box of its own, which leaves two.
pub fn io_error(
    kind: std::io::ErrorKind,
    cause: impl std::error::Error + StructuredError + Send + Sync + 'static,
) -> std::io::Error {
    std::io::Error::new(
        kind,
        NativeIoCause {
            cause: Box::new(cause),
        },
    )
}

/// An original I/O failure, shared without cloning or replacing its opaque cause.
///
/// The native kind and OS code remain typed. A cause wrapped by [`io_error`]
/// remains structured and is never rendered by capture or inspection. The
/// message of an opaque I/O error is captured once, when the failure is built.
/// Original custom payloads remain available through [`original`](Self::original)
/// and the standard source chain, without inventing fields for an opaque type.
/// External captures compare by kind, OS code and message; typed cause owners
/// compare by identity because an erased error need not implement equality.
///
/// A failure is one pointer wide, and so is `Result<(), IoFailure>`. Building
/// one from a structured cause makes one allocation, the shared payload. An
/// opaque error adds its message text, and an operating-system error also
/// what the standard library allocates to describe the code. Cloning,
/// comparing, hashing and inspecting allocate nothing. No method panics: a
/// cause whose `Display` reports a failure gives the text written before it.
///
/// A visit reports the same code and fields as one of `std::io::Error`, with
/// two differences. The `kind` field is a borrowed [`ErrorValue::Record`]
/// here and a pair of record events there, since an I/O error gives its kind
/// by value. The `message` field holds the captured text of an opaque error
/// here and is always absent there, since inspection renders nothing.
#[derive(Clone)]
pub struct IoFailure {
    payload: Arc<Payload>,
}

fn native_io_cause(original: &std::io::Error) -> Option<&NativeIoCause> {
    original.get_ref()?.downcast_ref::<NativeIoCause>()
}

/// Inspect an original I/O owner without capturing or rendering its presentation.
/// Known bridge payloads remain structured; opaque payloads remain in the source
/// owner and have no invented message or native fields.
impl StructuredError for std::io::Error {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("std-io");
        visitor.begin_record(Some("kind"), "std-io-kind");
        visit_io_kind_fields(self.kind(), visitor);
        visitor.end_record();
        visitor.value(
            Some("raw_os_error"),
            self.raw_os_error().map_or(ErrorValue::Absent, |code| {
                ErrorValue::Signed(i128::from(code))
            }),
        );
        visitor.value(Some("message"), ErrorValue::Absent);
        visitor.value(
            Some("cause"),
            native_io_cause(self).map_or(ErrorValue::Absent, |cause| ErrorValue::Cause(cause)),
        );
    }
}

impl From<std::io::Error> for IoFailure {
    fn from(original: std::io::Error) -> Self {
        let external_message = native_io_cause(&original)
            .is_none()
            .then(|| rendered(&original));
        Self {
            payload: Arc::new(Payload {
                kind: original.kind(),
                raw_os_error: original.raw_os_error(),
                external_message,
                rendered: OnceLock::new(),
                original,
            }),
        }
    }
}

impl IoFailure {
    /// The actual standard-library I/O classification.
    #[must_use]
    pub fn kind(&self) -> std::io::ErrorKind {
        self.payload.kind
    }

    /// The original platform-specific OS error code, when present.
    #[must_use]
    pub fn raw_os_error(&self) -> Option<i32> {
        self.payload.raw_os_error
    }

    /// Human-readable description, rendering a native cause lazily on request.
    /// Structured inspection never calls this presentation accessor.
    ///
    /// The first call on a failure with a structured cause renders the text,
    /// which allocates, and keeps it for every clone. Later calls and every
    /// call on an opaque failure allocate nothing.
    #[must_use]
    pub fn message(&self) -> &str {
        self.payload.external_message.as_deref().unwrap_or_else(|| {
            self.payload
                .rendered
                .get_or_init(|| rendered(self.original()))
        })
    }

    /// The unmodified standard I/O error, including any opaque custom cause.
    #[must_use]
    pub fn original(&self) -> &std::io::Error {
        &self.payload.original
    }

    /// The structured cause supplied through [`io_error`], or `None` for any
    /// other I/O error. The value is the carrier, with code
    /// `std-io-native-cause`; its `cause` field is the original cause.
    #[must_use]
    pub fn native_cause(&self) -> Option<&dyn StructuredError> {
        native_io_cause(self.original()).map(|cause| cause as &dyn StructuredError)
    }
}

impl StructuredError for IoFailure {
    crate::error_visit! {
        @record self { payload } => "std-io" {
            "kind" => Record(&self.payload.kind),
            "raw_os_error" => Value(self.payload.raw_os_error.map_or(ErrorValue::Absent,
                |code| ErrorValue::Signed(i128::from(code)))),
            "message" => Value(self.payload.external_message.as_deref().map_or(ErrorValue::Absent, ErrorValue::Message)),
            "cause" => Value(self.native_cause().map_or(ErrorValue::Absent, ErrorValue::Cause)),
        }
    }
}

impl PartialEq for IoFailure {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.payload, &other.payload)
            || (self.payload.kind == other.payload.kind
                && self.payload.raw_os_error == other.payload.raw_os_error
                && self.payload.external_message.is_some()
                && self.payload.external_message == other.payload.external_message)
    }
}
impl Eq for IoFailure {}

impl std::hash::Hash for IoFailure {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.payload.kind.hash(state);
        self.payload.raw_os_error.hash(state);
        self.payload.external_message.hash(state);
    }
}

impl fmt::Debug for IoFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IoFailure")
            .field("kind", &self.payload.kind)
            .field("raw_os_error", &self.payload.raw_os_error)
            .field("message", &self.payload.external_message)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for IoFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for IoFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.original())
    }
}
