---
name: bmc-ui-copy
description: Use when adding, changing or moving any user-facing text — on the device, in the web app, or in a data crate such as a schema or a wire protocol. Covers where a message is declared (`format_message!` or `formatMessage` at the use site, a lazy `Message` where there is no formatter), what the translator's description must say, the ICU MessageFormat traps the gates refuse, how values and numbers enter a message, and the extract → translate → verify round trip. Triggers on "add a label", "reword", "translate", "new message", "this string is English", "`default_message`", "`defaultMessage`", or any literal a person will read on the device or the web.
---

# User-facing copy

Every sentence a person reads is an ICU MessageFormat message in English, declared in code and extracted into a
translator file in a language pack, which the device reads at run time. English is the source; there is no `en` catalog.
The rules below are what the gates enforce and what they cannot.

## Where a message is declared

**A Rust crate that holds a formatter words its copy inline**, with `bmc_intl::format_message!` where the text is used:

```rust
let title = format_message!(
    intl,
    default_message: "Connect to {ssid}",
    description: "Setup screen title; ssid is the Wi-Fi network's name",
    values: { ssid: network.ssid() },
);
```

The pattern, its description and its values sit together. Always give values in the `values: { name: value }` form: only
that form checks the placeholders against the English at compile time, and `no-unchecked-message-values` refuses a
`values: some_map` that would skip the check. A `format_message!` with one caller is written at that site; a function
exists only for shared words or for an enum mapping (one sentence per variant). The `no-message-descriptor` rule refuses
a hoisted `message_descriptor!` whose message takes an argument or a tag, and `no-format-message-in-macro` refuses a
`format_message!` nested in another macro (`vec![…]`, `assert!(…)`), which the extractor cannot see into: bind it to a
local first.

**An error the web shows is worded with the request's language.** Under `bmc/src/web`, a gRPC status, a field violation
and a widget upload refusal take their text from `format_message!` with the `intl` the request asked for
(`grpc::intl::intl(&ctx)`, or `intl_from_headers` where there is no context). Technical detail goes to the log, not the
message. `no-english-status` refuses one built from a literal, `format!`, `.to_string()` or a constant, so pass worded
text as it is, not through `.to_string()`.

**An argument-free message may be a constant**, a `bmc_intl::message_descriptor!` worded with `bmc_intl::format_lazy`.
Name it for the place it is drawn rather than for what it is: `TITLE` says nothing of where it appears. Declare it in
the module that draws it. Never reuse it in another context: one message has one description and one translation, and a
button and a title that read alike in English may not in another language, so the second place declares its own.

**A sentence is one message, never halves laid side by side.** Two messages fix their order, and a language that wants
it the other way cannot follow. A stretch drawn differently, such as a bold gesture, is a `<b>…</b>` tag in that one
message, and the description says the tag may move. Worded through `intl.prose()`, the message becomes one paragraph's
spans, each tag's value the style it gives the spans it wraps; a live time inside the sentence is an argument whose
value is a `LiveText`:

```rust
let spans = format_message!(
    intl.prose(),
    default_message: "Last refresh <b>{ago}</b>",
    description: "…; <b> marks the time, drawn bold, and may go wherever the sentence needs it",
    values: { b: |span| Span { weight: Some(FontWeight::BOLD), ..span }, ago: refreshed },
);
```

Hold the formatter, never build one per render: `bmc_intl::Localized` keeps one for the surface's language and says when
it changes; code answering many callers takes `bmc_intl::shared_formatter`.

**A crate with no formatter — a schema, a wire protocol — declares its copy as a lazy message** with
`bmc_intl_message::message_descriptor!`, next to the data it names, and the edge that knows the language words it with
`bmc_intl::format_lazy`:

```rust
// in the schema crate, no formatter anywhere near
pub name: Message = message_descriptor!(
    default_message: "Braiins Pool",
    description: "Credential type name; the product name",
);

// at the edge, which knows the language
name: format_lazy(intl, &t.name),
```

A lazy message carries **no arguments**: values can only be checked where they exist, so text that needs values is a
`format_message!` where the values are, taking the lazy label as one of them. `Message` is neither `Display` nor
`Into<String>`; it cannot become a string without a language.

**The web** calls `formatMessage({ defaultMessage, description }, values)` or `<FormattedMessage>` where the text is
rendered. `no-define-messages-ts` refuses a `defineMessages` table. Copy that belongs to data (a step list, a table of
options) stays beside the data as a function taking `formatMessage`; keep the parameter named `formatMessage`, the call
the extractor collects.

**A widget** declares its handle once, with `bmc_wasm_sdk::intl_handle!()` in its own crate, keeps the `Intl` that the
crate's `intl()` gives it at init (`me.intl()` on the widget trait, through `#[widget(intl)]`), and words each message
with the SDK's `format_message!(intl, …)` where it is drawn, as `widgets-wasm-examples/pomodoro` does. The handle builds
in its translator files, `lang/<key>.json` beside its `Cargo.toml`, the one directory the `intl` tool reads. Gallery
scenes that draw the widget's views word through the same `intl()`, so they show what the widget ships. An argument-free
message may be a constant there too: `bmc_wasm_sdk::message_descriptor!`, worded with `bmc_wasm_sdk::format_lazy`, its
tests comparing against the constant's `default_message`. `[package.metadata.nix] include` lists `lang/*.json` and
`manifest.json`, whose uid finds a pack's file for the widget natively. The Nix source filter would otherwise drop both.
A widget message's English stays within 2,048 bytes and 64 `{` or `<`. Past either, a device shows the raw pattern,
braces and all, in every language, and `intl verify` refuses it.

**The SDK's own copy is the device's**: `bmc-wasm-sdk` words it through `Intl::of_the_sdk()`, and `intl extract host`
files it in `system.json`, translated once for every widget. A device whose BMC application is older than the message
shows its English.

**The texts of a widget's `manifest.json` are messages too**: its names, descriptions, help, option labels and the rest.
Write them there as plain English, not ICU. `intl extract widgets` files each in the widget's `lang/<key>.json` with an
id and a description of its own making, so nothing is declared. Where that description cannot say what a text is — what
a setting does, or that a name is a product's — write the text as
`{ "message": "Sizing", "description": "how the image fills the widget…" }`, and the note follows the generated part.
The id comes from the English and the text's place in the manifest, so adding a note keeps the translations, and
renaming a param's key or an option's value changes the ids under it. These stay within 8,192 bytes once respelled for
en-XA, which stands in for a wordier language and grows typical English about 2.4 times: some 3,300 bytes of it. An
option's label, which the widget may draw, stays within a widget message's limits.

## The description

It is for the translator, who sees the English and nothing else. Say where the text appears, what it is (a title, a
button, a one-line status), what any placeholder holds and in what form (`ago is a relative time such as 7m ago`), and
when a word is a product name. Short words that translate differently by context ("Off", "None", "Time") need one. Two
messages with the same English and description are one entry. The id is a hash of the English and the description, so
changing either changes the id; `intl extract` recovers the translation by identical English when exactly one prior
entry has it.

## Values and numbers

Numbers, dates and durations are formatted with the device's preference-aware helpers first and enter the message as
values. The ICU `{n, number}`, `{d, date}` and `{t, time}` styles format by the language alone, which none of the
device's preferences reach, so they are not used. The Rust runtime prints a plain integer argument ungrouped (`{millis}`
with `1234` is `1234`), and so does the web for a simple argument.

A count shown with its digits grouped is two values: the integer that picks the plural branch, and the figure as the
device writes it, which the branch shows: `{count, plural, one {{shown} day} other {{shown} days}}`.

### Figures in widgets

- A rate in money — dollars per petahash and day, satoshis per terahash and day — is one composed unit: `Unit::Measure`,
  the currency code an own part placed like `digital-bit`, per its divisors, as `Hashvalue::figure` builds it. It reads
  `56.20 USD/PH/d`, never the money parted from what it is per (`USD 56.20/PH/d`).
- Before choosing how to build a figure, look for an SDK type that already writes that kind of value (`Money`,
  `Hashrate`, `Hashvalue`, `Ratio`…) and copy its construction.

## ICU traps the gates refuse

- `#` in a plural or selectordinal branch is the count through the locale's number formatter, grouped ("1,234"). Write
  `{count}`. `no-hash-in-plural` (Rust and web) and `intl verify` over translations.
- A plural gives a branch for every category of its language's CLDR rules: English's `one` and `other`, Czech's `one`,
  `few`, `many` and `other`. A selectordinal does the same for the ordinal rules. An exact value such as `=1` stands in
  for none, and a device falls back to `other` where a branch is missing. `intl verify`, over the English and every
  translation whose language has a pack; a device keeps such a translation and reports it, and
  `just intl::check-packs <roots>` fails on it.
- A plural gives no branch for a category its language lacks, which nothing ever picks: an English `zero`, a Chinese
  `one`. Write `=0` for an exact zero. `intl verify`, over the English and every translation whose language has a pack.
- `{n, number}`, `{d, date}` and `{t, time}` ignore the device's preferences. Format the value first and pass it as
  `{n}`. `no-styled-argument` (Rust and web) and `intl verify` over translations, inside plurals and selects too.
- An ASCII apostrophe before `{` quotes the argument out of the message: `'{state}'` renders the braces. Reword or use a
  typographic quote. `no-quoted-argument`.
- A newline, tab or doubled space in a default message is collapsed before hashing. A deliberate line break is an
  argument the translation places: `{br}` with `"\n"`. `no-whitespace-run-in-message`. A translation whose language
  needs no break there may leave `{br}` out: a plain `{br}` is the one argument `intl verify` and the device let a
  translation drop.
- A no-break space is whitespace too, collapsed into a plain one with no gate to say so, so the glue it meant is lost.
  Make it an argument as well: `{nbsp}` with `NBSP`, its description saying a translation places it between two words to
  keep together, since `intl verify` refuses one that drops it.
- A missing or extra argument in a `format_message!` fails to compile; in a translation, `intl verify` refuses it.
- Broken ICU in a translator file fails `intl verify` naming the file and the entry. A device leaves the entry out and
  reports it; `just intl::check-packs <roots>` shows a pack author the same report.

## The round trip

1. Declare or change the message in code.
2. `just intl::extract [host|web|widgets]` rewrites the surface's translator files. For the host and the web, that is
   the file in every shipped pack, `assets/intl/profile-languages/<key>/system.json` for the host and `web.json` for the
   web: new entries with `"translation": null`, gone entries dropped, `source` and `description` refreshed. Ids of
   untouched messages survive. A language is added by adding its pack: the directory named by `bmc_intl::pack_language`
   (`zh` for Simplified Chinese, never `zh-Hans`; the load report names the spelling when it skips another), its CLDR
   data from `just intl::pack-data <dir>`, and empty translator files. Naming it in the default of `offeredLanguages` in
   `nix/pkgs/core/default.nix` releases it; to try it on one device, use that device's `/etc/bmc/i18n` (see
   `docs/deployment.md`). `pack-data` also writes `LICENSE-unicode`, the notice the CLDR data ships with, and
   `cldr.markers`, which names that data so that a device can refuse a pack lacking some, while the flag's licence goes
   in a `LICENSE` of the pack's own. A regional pack (`zh-SG`) holds every entry, as `extract` writes it, but fills only
   what differs from its parent (`zh`): a `null` there shows the parent's text. Its CLDR data, unit patterns, name and
   flags are its own. `extract` also writes the `en-XA` pseudo-locale's pack in `assets/intl/pseudo/en-XA/` whole, every
   entry respelled. Its CLDR data is English's, which `just intl::cldr-data` copies in. A widget is a surface of its
   own. `extract widgets` rewrites each `lang/<key>.json` the widget has and writes its en-XA file whole at
   `assets/intl/pseudo/en-XA/widgets/<crate>.<uid>.json`; a device files it by the uid alone. A language is added by
   creating `lang/<key>.json` holding `{}`, the key spelt as a pack's directory is (`zh`). A file a device does not read
   whole is passed over with a warning, and `intl verify` fails it with the device's report. A device reads a widget's
   file only once it has that language's pack, so a file may wait for a pack a later release brings. The other way
   round, a widget of `widgets-wasm` with no file for a shipped pack is counted as if it had one, every entry `null`.
3. Fill the `null`s. Reuse the terms the files already use; leave product names as they are; match the register of
   neighbouring entries. One you cannot fill stays `null`, never `""`, which `intl verify` refuses. A `null` fails
   nothing: it shows the parent pack's text, if any, else the English. `just intl::untranslated` lists every one a
   device shows in English, and the merge request's `intl-untranslated` job lists those newly waiting on the branch.
4. `just intl::verify` — every surface must pass. It runs in `just validate` and CI.
5. Never write a test that asserts one of your own translations; assert the English default only. Language coverage is
   the tooling's job.
6. Before review, `just intl::sweep [--url URL]` renders the overlays, every widget and the web UI at `URL` in the
   `en-XA` pseudo-locale, under `.tmp/intl-sweep/`. `just intl::extract` respells the `en-XA` catalogs from the
   extraction. The gallery and `just fe::serve` load the `en-XA` pack, and a device gets it from
   `deck deploy --packages language-en-xa`. A widget with no gallery recipe in its own crate has its capture recordings
   replayed instead, so only the states they hold are seen. The replay builds only what git tracks: a new widget not yet
   `git add`-ed fails to build, and a freshly extracted `en-XA` file not yet added leaves that widget's shots English. A
   message that went through the pipeline reads bracketed and accented there. Plain English is copy that did not, except
   for two things en-XA leaves as they are: data such as a network name, and what CLDR formats, such as a number, a unit
   or a relative time (`5 hours ago`). It starts no server: give it the URL of one already running.

## What a review looks for

- Copy declared where it is used, or lazily where the data is — never mapped at an edge.
- A description a translator could act on without opening the code.
- Values formatted by the device's preference before they enter the pattern, and no `#`; a count through
  `{n, plural, …}`, never `{n} days`; a value with its unit as one message, `{amount} BTC`.
- A reason or caption crossing an API is a whole sentence, a message where it is made, never a fragment the other end
  frames (`Restart: {caption}`); a label formatted outside render does not follow a language change.
- Every new entry translated, or left `null` on purpose; `intl verify` green, and the ast-grep scan clean.
