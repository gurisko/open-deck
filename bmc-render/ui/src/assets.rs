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

//! Package asset identity and the static-asset descriptor the `include_*!` macros emit.

use core::fmt;
use core::str::FromStr;

use crate::wire::{Reader, Writer};

pub const PACKAGE_ASSET_ID_LEN: usize = 32;
pub const PACKAGE_ASSET_ID_HEX_LEN: usize = PACKAGE_ASSET_ID_LEN * 2;
pub const PACKAGE_ASSET_REF_MAGIC: [u8; 8] = *b"BMCREFV1";
pub const PACKAGE_ASSET_REF_LEN: usize = PACKAGE_ASSET_REF_MAGIC.len() + 1 + PACKAGE_ASSET_ID_LEN;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PackageAssetId([u8; PACKAGE_ASSET_ID_LEN]);

impl PackageAssetId {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; PACKAGE_ASSET_ID_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; PACKAGE_ASSET_ID_LEN] {
        &self.0
    }

    #[must_use]
    pub fn to_hex(self) -> String {
        hex::encode(self.0)
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackageAssetRef([u8; PACKAGE_ASSET_REF_LEN]);

impl PackageAssetRef {
    #[must_use]
    pub const fn new(kind: PackageAssetKind, id: PackageAssetId) -> Self {
        let mut bytes = [0; PACKAGE_ASSET_REF_LEN];
        let mut index = 0;
        while index < PACKAGE_ASSET_REF_MAGIC.len() {
            bytes[index] = PACKAGE_ASSET_REF_MAGIC[index];
            index += 1;
        }
        bytes[PACKAGE_ASSET_REF_MAGIC.len()] = kind.to_wire();
        let mut id_index = 0;
        while id_index < PACKAGE_ASSET_ID_LEN {
            bytes[PACKAGE_ASSET_REF_MAGIC.len() + 1 + id_index] = id.as_bytes()[id_index];
            id_index += 1;
        }
        Self(bytes)
    }

    #[must_use]
    pub fn kind(self) -> PackageAssetKind {
        PackageAssetKind::from_wire(self.0[PACKAGE_ASSET_REF_MAGIC.len()])
            .expect("BUG: package asset reference contains a validated kind")
    }

    #[must_use]
    pub fn id(self) -> PackageAssetId {
        PackageAssetId::from_bytes(
            self.0[PACKAGE_ASSET_REF_MAGIC.len() + 1..]
                .try_into()
                .expect("BUG: package asset reference ID slice has the declared length"),
        )
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; PACKAGE_ASSET_REF_LEN] {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageAssetRefError {
    Length(usize),
    Magic,
    Kind(u8),
}

impl TryFrom<&[u8]> for PackageAssetRef {
    type Error = PackageAssetRefError;

    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        if bytes.len() != PACKAGE_ASSET_REF_LEN {
            return Err(PackageAssetRefError::Length(bytes.len()));
        }
        if bytes[..PACKAGE_ASSET_REF_MAGIC.len()] != PACKAGE_ASSET_REF_MAGIC {
            return Err(PackageAssetRefError::Magic);
        }
        let kind = bytes[PACKAGE_ASSET_REF_MAGIC.len()];
        PackageAssetKind::from_wire(kind).map_err(|_| PackageAssetRefError::Kind(kind))?;
        Ok(Self(bytes.try_into().expect(
            "BUG: checked package asset reference length must fit its array",
        )))
    }
}

/// A packaged wasm widget's asset: a reference into its `bmc_assets_v1` section.
///
/// The asset descriptors are generic over their source,
/// so each consumer names the one its target registers and a mismatch does not compile.
#[derive(Clone, Copy, Debug)]
pub struct PackageSource(&'static PackageAssetRef);

impl PackageSource {
    #[must_use]
    pub const fn new(package_ref: &'static PackageAssetRef) -> Self {
        Self(package_ref)
    }

    #[must_use]
    pub const fn package_ref(self) -> &'static PackageAssetRef {
        self.0
    }
}

/// An asset whose processed payload a native build keeps in the binary.
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedSource(&'static [u8]);

impl EmbeddedSource {
    #[must_use]
    pub const fn new(data: &'static [u8]) -> Self {
        Self(data)
    }

    #[must_use]
    pub const fn data(self) -> &'static [u8] {
        self.0
    }
}

/// Compiled icon descriptor (output of `include_svg!`).
///
/// WASM builds keep the processed paths in the widget package; native builds
/// retain embedded bytes for storybook rendering.
#[derive(Debug)]
pub struct Svg<S> {
    pub source: S,
    pub name: &'static str,
    pub viewbox: (f32, f32),
}

impl<S> Svg<S> {
    /// The compiled-SVG viewBox `(width, height)`.
    /// The host scales X and Y independently, so a non-square glyph must be
    /// fitted by the caller or it comes out stretched.
    #[must_use]
    pub fn viewbox(&self) -> (f32, f32) {
        self.viewbox
    }
}

/// Static raster image descriptor (output of `include_bitmap!`).
///
/// WASM builds load the encoded image from the widget package; native builds
/// retain embedded bytes for storybook rendering.
#[derive(Debug)]
pub struct Bitmap<S> {
    pub source: S,
    pub name: &'static str,
}

/// Static audio descriptor (output of `include_audio!`).
///
/// WASM builds load the sample from the widget package.
/// `name` remains the stable host registration tag.
#[derive(Debug)]
pub struct Audio<S> {
    pub source: S,
    pub name: &'static str,
}

/// A widget's translator file for one language
/// (one of those `include_translator_files!` gives).
///
/// `language` is spelt as the file was named, `zh` for `zh.json`,
/// and what `source` leads to is a [`TranslatorAsset`].
#[derive(Debug)]
pub struct Translation<S> {
    pub source: S,
    pub language: &'static str,
}

/// A translator file as a package carries it:
/// a length byte, its language, then the file as its translator left it.
///
/// An extracted asset is named by its digest alone,
/// so the language rides in the bytes
/// for whoever finds one without its [`Translation`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranslatorAsset<'a> {
    pub language: &'a str,
    pub file: &'a [u8],
}

impl<'a> TranslatorAsset<'a> {
    /// The longest language a translator asset carries:
    /// what its length byte counts.
    pub const MAX_LANGUAGE_LEN: usize = 255;

    /// `None` for no language, or one longer
    /// than its length byte counts.
    #[must_use]
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        if self.language.is_empty() {
            return None;
        }
        let mut bytes = Vec::new();
        let mut out = Writer::new(&mut bytes);
        out.str_u8(
            self.language,
            "a translator file's language is longer than its length byte counts",
        );
        out.bytes(self.file);
        out.overflow().is_none().then_some(bytes)
    }

    /// `None` for bytes cut short of the language their length byte counts,
    /// and for a language that is empty or not UTF-8.
    #[must_use]
    pub fn from_bytes(bytes: &'a [u8]) -> Option<Self> {
        let mut bytes = Reader::new(bytes);
        let language_len = bytes.u8().ok()?;
        let language = core::str::from_utf8(bytes.bytes(usize::from(language_len)).ok()?).ok()?;
        let file = bytes.bytes(bytes.remaining()).ok()?;
        (!language.is_empty()).then_some(Self { language, file })
    }
}

impl fmt::Display for PackageAssetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&hex::encode(self.0))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParsePackageAssetIdError {
    Length(usize),
    NonLowercaseHex,
    InvalidHex,
}

impl fmt::Display for ParsePackageAssetIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(length) => write!(
                formatter,
                "package asset ID has {length} hexadecimal characters; expected {PACKAGE_ASSET_ID_HEX_LEN}"
            ),
            Self::NonLowercaseHex => {
                formatter.write_str("package asset ID must use lowercase hexadecimal")
            }
            Self::InvalidHex => {
                formatter.write_str("package asset ID contains invalid hexadecimal")
            }
        }
    }
}

impl FromStr for PackageAssetId {
    type Err = ParsePackageAssetIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != PACKAGE_ASSET_ID_HEX_LEN {
            return Err(ParsePackageAssetIdError::Length(value.len()));
        }
        if value.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return Err(ParsePackageAssetIdError::NonLowercaseHex);
        }
        let mut bytes = [0; PACKAGE_ASSET_ID_LEN];
        hex::decode_to_slice(value, &mut bytes)
            .map_err(|_| ParsePackageAssetIdError::InvalidHex)?;
        Ok(Self(bytes))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PackageAssetKind {
    Svg,
    Bitmap,
    Mesh,
    Audio,
    TranslatorFile,
}

impl PackageAssetKind {
    #[must_use]
    pub const fn to_wire(self) -> u8 {
        match self {
            Self::Svg => 1,
            Self::Bitmap => 2,
            Self::Mesh => 3,
            Self::Audio => 4,
            Self::TranslatorFile => 5,
        }
    }

    pub const fn from_wire(value: u8) -> Result<Self, UnknownPackageAssetKind> {
        match value {
            1 => Ok(Self::Svg),
            2 => Ok(Self::Bitmap),
            3 => Ok(Self::Mesh),
            4 => Ok(Self::Audio),
            5 => Ok(Self::TranslatorFile),
            other => Err(UnknownPackageAssetKind(other)),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Bitmap => "bitmap",
            Self::Mesh => "mesh",
            Self::Audio => "audio",
            Self::TranslatorFile => "lang",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownPackageAssetKind(pub u8);

impl fmt::Display for UnknownPackageAssetKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "unknown package asset kind {}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use core::str::FromStr;

    use super::{
        PACKAGE_ASSET_ID_LEN, PACKAGE_ASSET_REF_LEN, PackageAssetId, PackageAssetKind,
        PackageAssetRef, PackageAssetRefError, ParsePackageAssetIdError, TranslatorAsset,
    };

    #[test]
    fn package_asset_kinds_round_trip_through_their_wire_values() {
        for kind in [
            PackageAssetKind::Svg,
            PackageAssetKind::Bitmap,
            PackageAssetKind::Mesh,
            PackageAssetKind::Audio,
            PackageAssetKind::TranslatorFile,
        ] {
            assert_eq!(PackageAssetKind::from_wire(kind.to_wire()), Ok(kind));
        }
    }

    #[test]
    fn unknown_package_asset_kind_is_rejected() {
        assert!(PackageAssetKind::from_wire(0).is_err());
        assert!(PackageAssetKind::from_wire(6).is_err());
    }

    #[test]
    fn a_translator_asset_is_a_length_byte_its_language_then_its_file() {
        let asset = TranslatorAsset {
            language: "zh-SG",
            file: b"{\"probe\": {}}\n",
        };
        let bytes = asset.to_bytes().expect("BUG: the language fits its length");
        assert_eq!(bytes, b"\x05zh-SG{\"probe\": {}}\n");
        assert_eq!(TranslatorAsset::from_bytes(&bytes), Some(asset));
    }

    #[test]
    fn a_translator_asset_keeps_a_file_of_nothing_and_one_that_is_not_text() {
        for file in [&b""[..], b"\xFF\x00\n"] {
            let asset = TranslatorAsset {
                language: "zh",
                file,
            };
            let bytes = asset.to_bytes().expect("BUG: the language fits its length");
            assert_eq!(TranslatorAsset::from_bytes(&bytes), Some(asset), "{file:?}");
        }
    }

    #[test]
    fn a_translator_asset_carries_a_language_up_to_what_its_length_byte_counts() {
        assert_eq!(TranslatorAsset::MAX_LANGUAGE_LEN, usize::from(u8::MAX));
        let longest = "x".repeat(TranslatorAsset::MAX_LANGUAGE_LEN);
        let too_long = "x".repeat(TranslatorAsset::MAX_LANGUAGE_LEN + 1);
        let of = |language| TranslatorAsset {
            language,
            file: b"{}",
        };
        let at_the_limit = of(&longest)
            .to_bytes()
            .expect("BUG: a length byte counts 255");
        assert_eq!(
            TranslatorAsset::from_bytes(&at_the_limit),
            Some(of(&longest)),
            "what a length byte counts, read back"
        );
        assert_eq!(of(&too_long).to_bytes(), None, "one byte more");
        assert_eq!(of("").to_bytes(), None, "no language");
    }

    #[test]
    fn bytes_that_carry_no_language_are_no_translator_asset() {
        let no_language: [(&str, &[u8]); 4] = [
            ("nothing", b""),
            ("a language of no length", b"\x00{}"),
            ("a language cut short of its length", b"\x03zh"),
            ("a language that is not UTF-8", b"\x01\xFF{}"),
        ];
        for (what, bytes) in no_language {
            assert_eq!(TranslatorAsset::from_bytes(bytes), None, "{what}");
        }
    }

    #[test]
    fn package_asset_id_round_trips_lowercase_hex() {
        let id = PackageAssetId::from_bytes([0xab; PACKAGE_ASSET_ID_LEN]);
        assert_eq!(PackageAssetId::from_str(&id.to_hex()), Ok(id));
    }

    #[test]
    fn package_asset_id_rejects_bad_length_and_hex() {
        assert_eq!(
            PackageAssetId::from_str("ab"),
            Err(ParsePackageAssetIdError::Length(2))
        );
        assert_eq!(
            PackageAssetId::from_str(&"AB".repeat(PACKAGE_ASSET_ID_LEN)),
            Err(ParsePackageAssetIdError::NonLowercaseHex)
        );
        assert_eq!(
            PackageAssetId::from_str(&"zz".repeat(PACKAGE_ASSET_ID_LEN)),
            Err(ParsePackageAssetIdError::InvalidHex)
        );
    }

    #[test]
    fn package_asset_reference_round_trips_kind_and_complete_id() {
        let id = PackageAssetId::from_bytes([0xab; PACKAGE_ASSET_ID_LEN]);
        let reference = PackageAssetRef::new(PackageAssetKind::Mesh, id);
        let parsed = PackageAssetRef::try_from(reference.as_bytes().as_slice())
            .expect("BUG: generated package reference must parse");

        assert_eq!(parsed.kind(), PackageAssetKind::Mesh);
        assert_eq!(parsed.id(), id);
        assert_eq!(reference.as_bytes().len(), PACKAGE_ASSET_REF_LEN);
    }

    #[test]
    fn package_asset_reference_rejects_wrong_length_magic_and_kind() {
        let reference = PackageAssetRef::new(
            PackageAssetKind::Bitmap,
            PackageAssetId::from_bytes([0xcd; PACKAGE_ASSET_ID_LEN]),
        );
        let mut bytes = *reference.as_bytes();
        assert_eq!(
            PackageAssetRef::try_from(&bytes[..PACKAGE_ASSET_REF_LEN - 1]),
            Err(PackageAssetRefError::Length(PACKAGE_ASSET_REF_LEN - 1))
        );
        bytes[0] ^= 1;
        assert_eq!(
            PackageAssetRef::try_from(bytes.as_slice()),
            Err(PackageAssetRefError::Magic)
        );
        bytes = *reference.as_bytes();
        bytes[8] = 0;
        assert_eq!(
            PackageAssetRef::try_from(bytes.as_slice()),
            Err(PackageAssetRefError::Kind(0))
        );
    }
}
