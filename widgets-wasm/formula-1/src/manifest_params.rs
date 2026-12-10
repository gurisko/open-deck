// AUTO-GENERATED FROM ../manifest.json by `bmc-widget-codegen` v0.1.0.
// Do not edit by hand. Run `just wasm::gen <widget>` after changing the manifest.

#![allow(
    dead_code,
    reason = "fields are widget-specific; not every key is used by every render path"
)]

use bmc_wasm_sdk::params as snapshot;
use bmc_wasm_sdk::params::typed::ParamRead;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Gasly,
    Colapinto,
    Alonso,
    Stroll,
    Hulkenberg,
    Bortoleto,
    Bottas,
    Perez,
    Leclerc,
    Hamilton,
    Ocon,
    Bearman,
    Norris,
    Piastri,
    Russell,
    Antonelli,
    MaxVerstappen,
    Hadjar,
    Lawson,
    ArvidLindblad,
    Albon,
    Sainz,
}
impl Driver {
    /// Every variant, in manifest-declaration order. Useful when a widget
    /// wants to render a "pick one" UI or audit the enum exhaustively.
    pub const ALL: &'static [Self] = &[
        Self::Gasly,
        Self::Colapinto,
        Self::Alonso,
        Self::Stroll,
        Self::Hulkenberg,
        Self::Bortoleto,
        Self::Bottas,
        Self::Perez,
        Self::Leclerc,
        Self::Hamilton,
        Self::Ocon,
        Self::Bearman,
        Self::Norris,
        Self::Piastri,
        Self::Russell,
        Self::Antonelli,
        Self::MaxVerstappen,
        Self::Hadjar,
        Self::Lawson,
        Self::ArvidLindblad,
        Self::Albon,
        Self::Sainz,
    ];
    /// Manifest wire value for this variant.
    #[must_use]
    pub fn as_manifest_value(self) -> &'static str {
        match self {
            Self::Gasly => "gasly",
            Self::Colapinto => "colapinto",
            Self::Alonso => "alonso",
            Self::Stroll => "stroll",
            Self::Hulkenberg => "hulkenberg",
            Self::Bortoleto => "bortoleto",
            Self::Bottas => "bottas",
            Self::Perez => "perez",
            Self::Leclerc => "leclerc",
            Self::Hamilton => "hamilton",
            Self::Ocon => "ocon",
            Self::Bearman => "bearman",
            Self::Norris => "norris",
            Self::Piastri => "piastri",
            Self::Russell => "russell",
            Self::Antonelli => "antonelli",
            Self::MaxVerstappen => "max_verstappen",
            Self::Hadjar => "hadjar",
            Self::Lawson => "lawson",
            Self::ArvidLindblad => "arvid_lindblad",
            Self::Albon => "albon",
            Self::Sainz => "sainz",
        }
    }
    /// The label the manifest's `enum_values` gives it, in the device language.
    #[must_use]
    pub fn manifest_label(self, intl: &bmc_wasm_sdk::Intl) -> String {
        let (id, english) = match self {
            Self::Gasly => ("XNG4+ojXH7", "ALP — Pierre Gasly"),
            Self::Colapinto => ("+be8s/ItDJ", "ALP — Franco Colapinto"),
            Self::Alonso => ("SeyWcUvEFU", "AST — Fernando Alonso"),
            Self::Stroll => ("tvAhr/Nfuh", "AST — Lance Stroll"),
            Self::Hulkenberg => ("OQFul1H39b", "AUD — Nico Hulkenberg"),
            Self::Bortoleto => ("8s4O0wuVUd", "AUD — Gabriel Bortoleto"),
            Self::Bottas => ("l6eAF58DnZ", "CAD — Valtteri Bottas"),
            Self::Perez => ("lgb93lpw9l", "CAD — Sergio Perez"),
            Self::Leclerc => ("m0NKT84zyh", "FER — Charles Leclerc"),
            Self::Hamilton => ("onlApk3IMu", "FER — Lewis Hamilton"),
            Self::Ocon => ("iclZcyRwcK", "HAA — Esteban Ocon"),
            Self::Bearman => ("HBcP5LQ7Pg", "HAA — Oliver Bearman"),
            Self::Norris => ("PjTmaDeLL+", "MCL — Lando Norris"),
            Self::Piastri => ("Dp6y2iKUWr", "MCL — Oscar Piastri"),
            Self::Russell => ("yR/Sm8Ij7u", "MER — George Russell"),
            Self::Antonelli => ("qMcOLsvWsV", "MER — Kimi Antonelli"),
            Self::MaxVerstappen => ("Ps0XwxI0rd", "RBR — Max Verstappen"),
            Self::Hadjar => ("vUiuZLtptV", "RBR — Isack Hadjar"),
            Self::Lawson => ("R7jEmx5mi2", "RCB — Liam Lawson"),
            Self::ArvidLindblad => ("iwMxYY0TDt", "RCB — Arvid Lindblad"),
            Self::Albon => ("1wUwh3XmbQ", "WIL — Alexander Albon"),
            Self::Sainz => ("9CoiZf4B03", "WIL — Carlos Sainz"),
        };
        intl.manifest_text(id, english)
    }
    #[must_use]
    pub fn from_manifest_value(s: &str) -> Option<Self> {
        match s {
            "gasly" => Some(Self::Gasly),
            "colapinto" => Some(Self::Colapinto),
            "alonso" => Some(Self::Alonso),
            "stroll" => Some(Self::Stroll),
            "hulkenberg" => Some(Self::Hulkenberg),
            "bortoleto" => Some(Self::Bortoleto),
            "bottas" => Some(Self::Bottas),
            "perez" => Some(Self::Perez),
            "leclerc" => Some(Self::Leclerc),
            "hamilton" => Some(Self::Hamilton),
            "ocon" => Some(Self::Ocon),
            "bearman" => Some(Self::Bearman),
            "norris" => Some(Self::Norris),
            "piastri" => Some(Self::Piastri),
            "russell" => Some(Self::Russell),
            "antonelli" => Some(Self::Antonelli),
            "max_verstappen" => Some(Self::MaxVerstappen),
            "hadjar" => Some(Self::Hadjar),
            "lawson" => Some(Self::Lawson),
            "arvid_lindblad" => Some(Self::ArvidLindblad),
            "albon" => Some(Self::Albon),
            "sainz" => Some(Self::Sainz),
            _ => None,
        }
    }
}
bmc_wasm_sdk::impl_manifest_str_enum!(Driver);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Auto,
    NextRace,
    Standings,
    Driver,
}
impl View {
    /// Every variant, in manifest-declaration order. Useful when a widget
    /// wants to render a "pick one" UI or audit the enum exhaustively.
    pub const ALL: &'static [Self] = &[Self::Auto, Self::NextRace, Self::Standings, Self::Driver];
    /// Manifest wire value for this variant.
    #[must_use]
    pub fn as_manifest_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::NextRace => "next_race",
            Self::Standings => "standings",
            Self::Driver => "driver",
        }
    }
    /// The label the manifest's `enum_values` gives it, in the device language.
    #[must_use]
    pub fn manifest_label(self, intl: &bmc_wasm_sdk::Intl) -> String {
        let (id, english) = match self {
            Self::Auto => (
                "Auf/Raz9An",
                "Automatic (live session, next race, or standings)",
            ),
            Self::NextRace => ("/gbK4t/lTe", "Next Race"),
            Self::Standings => ("Ax4SEhpkwW", "Driver Standings"),
            Self::Driver => ("PKo4e+nMEB", "Driver Statistics"),
        };
        intl.manifest_text(id, english)
    }
    #[must_use]
    pub fn from_manifest_value(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "next_race" => Some(Self::NextRace),
            "standings" => Some(Self::Standings),
            "driver" => Some(Self::Driver),
            _ => None,
        }
    }
}
bmc_wasm_sdk::impl_manifest_str_enum!(View);
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub driver: Driver,
    pub local_time: bool,
    pub view: View,
}
impl Params {
    /// Materialise a typed snapshot from a dynamic [`snapshot::Params`].
    #[must_use]
    pub fn from_snapshot(snap: &snapshot::Params) -> Self {
        Self {
            driver: <Driver as ParamRead>::read_required(snap, "driver"),
            local_time: <bool as ParamRead>::read_required(snap, "local_time"),
            view: <View as ParamRead>::read_required(snap, "view"),
        }
    }
    /// Latest typed snapshot delivered for this widget instance.
    /// Cached per-thread; only re-parses when `snapshot::version()` changes
    /// since the last call.
    #[must_use]
    pub fn current() -> Self {
        thread_local! {
            static CACHE : core::cell::RefCell < Option < (u64, Params) >> = const {
            core::cell::RefCell::new(None) };
        }
        let v = snapshot::version();
        CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some((cv, ref params)) = *cache
                && cv == v
            {
                return params.clone();
            }
            let fresh = Self::from_snapshot(&snapshot::current());
            *cache = Some((v, fresh.clone()));
            fresh
        })
    }
    /// Snapshot delivered immediately before [`current`]; `None` until at
    /// least one update has been observed (i.e. during `init` and the
    /// first `render`).
    #[must_use]
    pub fn previous() -> Option<Self> {
        let prev = snapshot::previous();
        if prev.is_empty() {
            None
        } else {
            Some(Self::from_snapshot(&prev))
        }
    }
    /// Manifest keys whose value differs between `self` and `other`.
    ///
    /// Intended for `on_params_update` diffing — pass `current()` and the
    /// inside-hook value of `previous()` to get the set of keys to react
    /// to. Field-by-field `PartialEq`; emitted in struct-field order so
    /// the result is deterministic.
    #[must_use]
    pub fn changed_keys(&self, other: &Self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.driver != other.driver {
            out.push("driver");
        }
        if self.local_time != other.local_time {
            out.push("local_time");
        }
        if self.view != other.view {
            out.push("view");
        }
        out
    }
}
