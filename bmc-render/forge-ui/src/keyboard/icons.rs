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

//! Keyboard icon assets compiled from Carbon Design System SVGs (Apache 2.0).
//!
//! The caller registers them, with the renderer or the widget SDK,
//! through [`KeyboardIcons::register`](crate::keyboard::KeyboardIcons::register).
//! A failed registration leaves the function key's icon spot blank:
//! function keys (Shift / Backspace / Enter) carry an empty `key.label`,
//! so the keyboard stays operable and only the visual cue is missing.

use bmc_render_macros::include_svg;

/// An icon as both the renderer and the widget SDK register it.
#[cfg(target_arch = "wasm32")]
pub type Icon = bmc_ui::Svg<bmc_ui::PackageSource>;
/// An icon as both the renderer and the widget SDK register it.
#[cfg(not(target_arch = "wasm32"))]
pub type Icon = bmc_ui::Svg<bmc_ui::EmbeddedSource>;

// Carbon Design System icons (Apache 2.0).
// TODO(kubijo): manually clean up SVGs — remove padding, scale to 24, union paths.
pub const SHIFT: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/shift.svg");
pub const BACKSPACE: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/backspace.svg");
pub const ENTER: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/enter.svg");
pub const ARROW_LEFT: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/arrow-left.svg");
pub const ARROW_RIGHT: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/arrow-right.svg");
pub const VIEW: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/view.svg");
pub const VIEW_OFF: Icon = include_svg!(bmc_ui, "assets/keyboard/icons/view-off.svg");
