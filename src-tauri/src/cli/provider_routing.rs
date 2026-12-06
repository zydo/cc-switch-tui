//! Presentation uses the same routing contract as provider persistence.
pub(crate) use crate::provider_routing::provider_requires_routing;
#[cfg(test)]
pub(crate) use crate::provider_routing::provider_routing_requirement;
