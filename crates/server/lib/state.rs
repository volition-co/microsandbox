//! Shared application state passed to every request handler.

use std::sync::Arc;

//--------------------------------------------------------------------------------------------------
// Types
//--------------------------------------------------------------------------------------------------

/// Cheaply cloneable handle to server-wide state.
///
/// The server keeps no sandbox state of its own — sandboxes live in the
/// shared microsandbox catalog — so this holds only cross-cutting
/// configuration such as the optional bearer token used to authenticate
/// requests.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    api_key: Option<String>,
}

//--------------------------------------------------------------------------------------------------
// Methods
//--------------------------------------------------------------------------------------------------

impl AppState {
    /// Build state with an optional bearer token.
    ///
    /// When `api_key` is `Some`, every request must present a matching
    /// `Authorization: Bearer <token>` header. When `None`, the API is
    /// unauthenticated.
    pub fn new(api_key: Option<String>) -> Self {
        Self {
            inner: Arc::new(Inner { api_key }),
        }
    }

    /// The configured bearer token, if authentication is enabled.
    pub fn api_key(&self) -> Option<&str> {
        self.inner.api_key.as_deref()
    }
}
