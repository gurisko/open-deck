# Czech glossary

The choices behind the Czech translations, for whoever translates or reviews them next.

`system.json` is translated, `web.json` is under way, and the widgets are not started.

_Not yet applied_ marks choices agreed for what is left.

The authority is the Ústav pro jazyk český, through its [Internetová jazyková příručka](https://prirucka.ujc.cas.cz/).
Where it is silent, as on UI terms, the Czech wording of major operating systems and vendors decides.

## Register and style

- Formal vykání throughout: imperatives in the 2nd person plural (_Zvolte_, _Zadejte_, _Připojte_).
- Pronouns lowercase as in software UI (_vaše zařízení_, _zadejte své heslo_), not the letter-style _Vaše_.
- Buttons and menu items: infinitive or noun, as Czech UI does (_Uložit_, _Zrušit_, _Přidat widget_, _Nastavení_), not
  imperative. A title that tells the user what to do stays imperative (_Připojte ethernetový kabel_).
- A title or heading that names a thing or a view takes a noun (_Úprava budíku_, _Nový budík_). A dialog that only asks
  to confirm keeps a verb in its title (_Smazat budík_, _Spustit aktualizaci?_), as does a toggle (_Zobrazit datum_).
- _Choose_ is _Zvolte_.
- Sentence case, even where the English source is Title Case: `Snooze Limit` → _Počet odložení_.
- A process noun is the one Czech UI uses, whatever its form; neighbouring steps need not match: _Stahování_,
  _Ověřování_, but _Instalace_, _Aktivace_, _Příprava aktualizace_. Don't coin _Instalování_ for uniformity.
- Set compounds put the abbreviation first: _IP adresa_, _MAC adresa_, _API klíč_, _QR kód_, _LED oznámení_, _ID
  widgetu_. Otherwise it follows the noun: _adresa URL_, _modul WASM_, _adresa IPv4_.
- A service whose name does not decline gets a head noun that does: _služba Boser_, _Službu Braiins Pool_.
- No gendered agreement with a placeholder whose gender is unknown: `Your {device_name} is connected!` → _Zařízení
  {device_name} je připojeno!_
- A placeholder whose value carries its own head noun takes the colon form: _Smazat: {scene}_, _{item}: zvednuto_.
- The time a thing is set for takes _na {time}_ (_Budík na 7:30_), since _v_ needs _ve_ before many hours.
- An established term beats a plain coinage nobody can look up: _kotovaná měna_, not _měna ceny_. Plain wording wins
  only where it explains itself.
- Quotes „…“; the en dash with spaces for a parenthetical dash; `…` as a single character.
- A no-break space (U+00A0):
  - after the one-letter words _v_, _k_, _s_, _z_, _o_, _u_, _a_, _i_;
  - before `%`;
  - between a count and its noun: _{minutes} minut_;
  - after _do_, _za_, _na_, _před_, _od_, _po_ and _mezi_ before a time or figure: _do {time}_;
  - written as the character or as its JSON escape, both of which `just intl::extract` stores as the character;
  - shown as a plain space in this file's examples.
- Plurals use all four CLDR categories: `one` (1), `few` (2–4), `many` (decimals: _3,5 dne_), `other` (0, 5+).
- Another product's settings path follows that product's own Czech UI where it has one (Home Assistant: _Nastavení →
  Zařízení a služby → Entity_) and stays English where it has none (BOS). _Not yet applied._ This covers paths a user
  follows in the other product, not this app's own labels: the header tabs linking into BOS are translated.

## Stays English (inflected as Czech nouns where the sentence needs it)

| English  | Czech forms                                 | Note                                                                             |
| -------- | ------------------------------------------- | -------------------------------------------------------------------------------- |
| miner    | miner, mineru, minerem, minery, minerů      |                                                                                  |
| hashrate | hashrate (not declined)                     | _hashrate 120 TH/s_, _graf hashrate_                                             |
| pool     | pool, poolu, poolem, pooly, poolů           | _Braiins Pool_ as the product name                                               |
| Wi-Fi    | Wi-Fi (not declined), _síť Wi-Fi_           |                                                                                  |
| SSID     | SSID (not declined)                         | the label reads _Wi-Fi SSID_, in English order                                   |
| Braiins  | Braiins                                     | product names: Braiins Pool, Braiins OS                                          |
| Deck     | Deck (product name, not declined)           | product name only (_Braiins Deck_); UI copy says _zařízení_, _na tomto zařízení_ |
| BOS      | BOS (not declined)                          | _v BOS_, _miner s BOS_                                                           |
| token    | token, tokenu, tokenem, tokeny, tokenů      | _přístupový token_ where it needs spelling out                                   |
| widget   | widget, widgetu, widgetem, widgety, widgetů | _Přidat widget_                                                                  |
| firmware | firmware, firmwaru, firmwarem               | _aktualizace firmwaru_                                                           |
| worker   | worker, workeru, workerem, workery, workerů | the pool's name for one machine                                                  |
| halving  | halving                                     | the established Czech crypto term                                                |
| offline  | OFFLINE (the corner chip)                   | Czech UIs keep it as a loanword                                                  |

Czech UIs keep _token_, _widget_ and _firmware_ too: Proton, Microsoft, iOS, Todoist, Samsung, ASUS, Synology, QNAP.

_Not yet applied:_ hashrate, BOS, worker, halving.

## Translated

| English              | Czech                                                    | Note                                      |
| -------------------- | -------------------------------------------------------- | ----------------------------------------- |
| scene                | scéna                                                    |                                           |
| scene cycling        | střídání scén                                            | not _widget_ or _screen cycling_          |
| slot (widget slot)   | pozice                                                   | _Na této pozici už je jiný widget._       |
| alarm                | budík                                                    |                                           |
| setup (first boot)   | průvodce nastavením / průvodce                           | the flow; _průvodce_ where space is tight |
| setting up           | nastavit / nastavování                                   | the verb, and the process under way       |
| settings             | nastavení                                                | only settings, never the flow             |
| update / upgrade     | aktualizace / aktualizovat                               | one word for both, as Czech UI does       |
| password             | heslo                                                    |                                           |
| factory reset        | obnovit tovární nastavení / obnovení továrního nastavení | also _reset the device_ when it wipes it  |
| account (credential) | účet                                                     |                                           |
| full screen          | celá obrazovka / na celou obrazovku                      |                                           |
| reconfigure Wi-Fi    | změnit Wi-Fi / změna Wi-Fi                               | _znovu nastavit_ breaks the heading       |
| Wi-Fi setup          | změna Wi-Fi / nastavování Wi-Fi                          | the flow's notices / the state under way  |
| warning              | varování                                                 | _upozornění_ also reads as a notification |
| notification         | oznámení                                                 | _LED oznámení_                            |

_Not yet applied:_

| English           | Czech        | Note                          |
| ----------------- | ------------ | ----------------------------- |
| payout            | výplata      | _výplaty_, _poslední výplata_ |
| block             | blok         | _bloky_, _výška bloku_        |
| block height      | výška bloku  |                               |
| epoch             | epocha       | _epocha obtížnosti_           |
| difficulty        | obtížnost    |                               |
| fee               | poplatek     |                               |
| reward            | odměna       |                               |
| tile              | dlaždice     |                               |
| bind (an account) | přiřadit     | _Přiřaďte účet…_              |
| uptime            | doba provozu |                               |
| efficiency        | účinnost     |                               |
