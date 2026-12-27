use bmc_wasm_sdk::{Building, Widget, network, render_ui, request_frame, widget, widget_viewport};

use crate::manifest_params::Params;
use crate::view::{Card, card_view};

struct SetupCard;

#[widget]
impl Widget for SetupCard {
    fn init(_: &Building<Self>) -> Self {
        Self
    }

    fn render(&mut self, _delta_ms: u32) {
        let viewport = widget_viewport();
        let params = Params::current();
        let station_ip = network::info().station_ip;
        let root = card_view(&Card::new(viewport, &params, &station_ip));
        let _ = render_ui(viewport.width, viewport.height, root);
    }

    fn on_params_update(&mut self) {
        request_frame();
    }

    /// The QR code follows the Deck onto and off its Wi-Fi.
    fn on_network_update(&mut self) {
        request_frame();
    }
}
