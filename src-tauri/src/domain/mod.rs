//! Provider domain model, independent of any app's config file layout.
//!
//! A [`Provider`] is one account at one vendor: a [`Credential`] plus the
//! [`Endpoint`]s it can be reached on. Providers form one pool shared by every
//! app; an [`AppBinding`] holds what a single app overrides. [`resolve`] decides
//! how an app reaches a provider: directly, through the local proxy along a
//! [`ResolvedRoute`], or not at all.

mod binding;
mod credential;
mod dialect;
mod format;
mod provider;
mod quota;
mod resolve;

pub use binding::{AppBinding, ModelRole};
pub use credential::{renamed_sign_on, sign_on_name, AuthHeader, Credential, OAuthKind};
pub use dialect::reasoning_vendor_model;
pub use dialect::{
    Dialect, DialectCaps, EffortParam, EffortValues, ReasoningControl, ThinkingParam,
};
pub use format::WireFormat;
pub use provider::{Endpoint, Provider, ProviderBilling};
pub use quota::{QuotaSource, QuotaVendor};
pub use resolve::{
    native_formats, proxy_client_format, resolve, resolve_choosing, Resolution, ResolvedRoute,
    Unavailable,
};
