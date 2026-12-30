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

//! Audio playback abstraction for keyboard sounds.
//!
//! The keyboard names the sound a key makes and hands it to the host-provided [`AudioSink`].
//! The sounds themselves (compiled from AOSP ogg files, Apache 2.0) come with the
//! `keyboard-sounds` feature, so only a host that plays them carries their bytes.

/// Stable identifier for a sound asset, opaque to the [`AudioSink`].
///
/// The same tag names a given sound every time,
/// so the sink can use it as a cache key for its decoded form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SoundTag(pub &'static str);

/// Which keyboard sound to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySound {
    Standard,
    Delete,
    Return,
    Spacebar,
}

impl KeySound {
    #[must_use]
    pub const fn tag(self) -> SoundTag {
        match self {
            Self::Standard => SoundTag("kb.standard"),
            Self::Delete => SoundTag("kb.delete"),
            Self::Return => SoundTag("kb.return"),
            Self::Spacebar => SoundTag("kb.spacebar"),
        }
    }

    /// The sound as an OGG file.
    #[cfg(feature = "keyboard-sounds")]
    #[must_use]
    pub fn ogg(self) -> &'static [u8] {
        match self {
            Self::Standard => SOUND_STANDARD,
            Self::Delete => SOUND_DELETE,
            Self::Return => SOUND_RETURN,
            Self::Spacebar => SOUND_SPACEBAR,
        }
    }
}

/// Host-provided audio playback capability.
pub trait AudioSink {
    fn play_sound(&mut self, sound: KeySound);
}

/// No-op sink that silently discards all sounds.
#[derive(Debug)]
pub struct SilentSink;

impl AudioSink for SilentSink {
    fn play_sound(&mut self, _sound: KeySound) {}
}

#[cfg(feature = "keyboard-sounds")]
static SOUND_STANDARD: &[u8] =
    bmc_shared_utils::include_lfs!("../../assets/keyboard/sounds/KeypressStandard.ogg");
#[cfg(feature = "keyboard-sounds")]
static SOUND_DELETE: &[u8] =
    bmc_shared_utils::include_lfs!("../../assets/keyboard/sounds/KeypressDelete.ogg");
#[cfg(feature = "keyboard-sounds")]
static SOUND_RETURN: &[u8] =
    bmc_shared_utils::include_lfs!("../../assets/keyboard/sounds/KeypressReturn.ogg");
#[cfg(feature = "keyboard-sounds")]
static SOUND_SPACEBAR: &[u8] =
    bmc_shared_utils::include_lfs!("../../assets/keyboard/sounds/KeypressSpacebar.ogg");

/// Play the appropriate sound for a key action.
pub fn play(sink: &mut dyn AudioSink, sound: KeySound) {
    sink.play_sound(sound);
}
