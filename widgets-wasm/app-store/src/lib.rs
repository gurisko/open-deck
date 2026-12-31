//! The App Store: browse the Deck's widget catalogue on shelves, search it,
//! and install, update or remove widgets, each change asked of the user first.

pub mod catalogue;
#[cfg(target_arch = "wasm32")]
mod live;
pub mod mock;
pub mod view;

bmc_wasm_sdk::intl_handle!();
