// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

use bmc_wasm_protocol::PACKAGE_ASSET_SECTION_NAME;
use wasmparser::{Parser, Payload};

pub(crate) fn reject_embedded_package_assets(wasm: &[u8]) -> anyhow::Result<()> {
    for payload in Parser::new(0).parse_all(wasm) {
        if let Payload::CustomSection(section) = payload?
            && section.name() == PACKAGE_ASSET_SECTION_NAME
        {
            anyhow::bail!(
                "WebAssembly module contains unstripped {PACKAGE_ASSET_SECTION_NAME} section"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_transport_section_is_rejected() {
        let wasm = wat::parse_str(r#"(module (@custom "bmc_assets_v1" (after data) "payload"))"#)
            .expect("BUG: build custom-section fixture");
        let result = crate::WasmWidgetRuntime::new(
            &wasm,
            1,
            1,
            bmc_ui::ViewportShape::Rectangular,
            crate::RuntimeDisplayInfo {
                width: 1,
                height: 1,
                shape: bmc_ui::DisplayShape::Rectangular,
                dpi: 1,
            },
            chrono::Local::now().fixed_offset(),
            crate::RuntimeConfig::default(),
        );
        let Err(error) = result else {
            panic!("runtime construction must reject unstripped package transport");
        };

        assert!(error.to_string().contains(PACKAGE_ASSET_SECTION_NAME));
    }
}
