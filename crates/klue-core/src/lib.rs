//! Carrier clients, data model, storage and alert rules. No UI.

pub mod alerts;
pub mod captcha;
pub mod carriers;
pub mod error;
pub mod format;
pub mod history;
mod http;
pub use http::{ProxyConfig, set_proxy, try_proxy, web_client};
mod json;
pub mod model;
pub mod net;
pub mod stats;
pub mod store;
pub mod transfer;
pub mod update;
pub mod widget;

pub use error::FetchError;
pub use model::{Bundle, BundleKind, BundleState, Carrier, Consumption, Fee, Landline, LandlineState, LineType, Recharge, Unit, Usage};
