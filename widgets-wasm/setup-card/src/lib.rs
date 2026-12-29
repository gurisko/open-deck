//! The card the Deck shows in a widget's tile while the widget waits for a setting:
//! the widget's name and a QR code to its settings in the web app.

#[cfg(target_arch = "wasm32")]
mod live;
mod manifest_params;
pub mod view;

pub use manifest_params::Params;
