---
name: bmc-language-review
description: Use when drafting a language pack's translations for a native speaker to review, or walking a developer through translation changes or review findings one at a time — writing, proposing, questioning or reporting edits to a language pack's translator files (`assets/intl/**/*.json`) or its glossary README. Covers how a batch is scoped and drafted, which authority a wording claim cites, and how each item is laid out so the reader sees the text, not just an id. The English source and its descriptions are `bmc-ui-copy`'s. Triggers on "translate the … screen", "draft the … pack", "next batch", "review the translation", "next item", "go through the findings", "self-review the language", or presenting any change to a translation.
---

# Drafting and reviewing translations

An agent's draft is a first pass for a native speaker to review, not a finished translation.

It should leave them deciding questions of taste, not fixing grammar, gaps and inconsistencies.

## Consult the language's authority

Every claim about the language — what a word means to readers, its register, which term is standard — cites a source.

Without one it is a feeling, and it gets said as one.

- First the normative authority, named in the pack's README; if it names none, ask which, and record the answer there.
- Then established usage where it is silent, as on UI terms: the wording of major operating systems and vendors.
- For a domain's own term (finance, mining, astronomy), what that domain's sites in the language call it; a national
  corpus, such as the Czech National Corpus (korpus.cz), shows a word in natural context.
- Say which kind of source a claim rests on, and say so when the authority has no entry.

## Drafting a batch

### Scope it by what a screen renders

- One batch is one screen or flow, as the user meets it.
- Collect its messages from what the screen renders, following its components and helpers.
- Nothing records where a message is declared, so grepping the screen's directory misses those declared elsewhere:
  - option labels in `frontend/src/proto/render.tsx`;
  - labels shared with another page;
  - screen-reader names inside shared components.
- Take a component's screen-reader names as a set. Translating only some leaves a listener hearing two languages.

### Before writing

- Read the pack's glossary README, and follow what it has decided.
- Reuse an already-translated file's wording for the same English in the same role, so device and web agree.
- Open each use site: buttons, labels, options and screen-reader names each want their own form.
- An option agrees with the label it sits under.
- Describe each single-word message in the source before translating it: alone, "Space" or "Off" has no one sense.
- A family of messages, such as a picker's categories, shares a description prefix as its own namespace.
- Where a component supplies a described default, delete the call site's bare override, not copy the description.
- A glossary note holds for every translator file the term appears in; check them all before writing it.
- Open the code path that shows a message, not only its description. Where a translation adds a cause, unit or time span
  the English lacks, suspect the description and fix it as below.
- For a state or notice, find every flow that sets it.
- Fill each placeholder with what the code passes, fixed labels and fallbacks included, and read the result.
- Read a server field error beside the label of the field it lands under.
- Where a glossary term is used, check that its sense is the one meant.

### Write into the file

- Write each translation into the translator file at once; a draft that lives only in the conversation is not one.
- Where there is a real choice, write the recommended option, then raise it, one item per message, as below.
- Afterwards run `just intl::extract`, check no-break spaces against the README, and run `just intl::verify`.
- `bmc-ui-copy` describes the round trip.

### Fix the source rather than translate around it

Changing a message's English drops its translation to `null` in every language, and so does splitting its id.

A new description alone keeps it. Say so when proposing a change; `bmc-ui-copy` explains why under "The description".

- Wrong English — fields a page lacks, a self-reference, a repeated title — gets fixed in the source, once agreed.
- An id that serves two meanings needing different grammar gets split in the source, by a description for each use.
- A generic message shared across many contexts, such as "N/A": find every call site before choosing.
- When no single form fits them all, leave it `null` and propose a ticket to split it (`bmc-jira-ticket-writing`).
- A source fix drafts the new wording in every existing pack in the same change, flagged for that language's reviewer;
  it never leaves a pack's translation `null`.
- A shared component's message sits in every widget that uses it; change each file.

### Review it

- Before the repository's pre-commit sequence, whose steps its fixes would restart, a fresh subagent reviews the batch.
- Once those are fixed, a second one reviews the entries that changed; fixes to its findings need no third review.
- Give each reviewer the decisions already taken, so it does not raise them again.
- Brief the batch reviewer with the kinds of finding a native review turns up, each with an example from the Czech one:
  - a description that misleads, so the translation adds a cause, unit or time span: _Fees (144 Blocks)_ read as 24 h;
  - a state reached from more flows than its description names: the tray's Wi-Fi setup mode, also shown on first boot;
  - a title naming a thing or a view written as an infinitive, as for a button: _Upgrade the System_;
  - one thing named two ways where the user sees both: two names for the snooze limit;
  - a glossary term taking over a word in another sense: _aktualizace_ for new content being fetched;
  - a placeholder the grammar around it breaks: _Začínáme s {product}_.

### Check it on screen

- Render the language on both surfaces: every gallery recipe with
  `just gallery::capture <recipe> <out> --global Language=<lang>`, and every widget's recordings with
  `just wasm::capture-all --language=<lang>`. Some widgets have only one of the two, and recordings reach viewports the
  recipes do not.
- Blame the language only after rendering the same shot in English: most overlaps and trims are the layout's. Show both
  side by side with the finding.
- A wrap is worse than a trim: a wrapped label can push its value onto the next row. A trimmed label is acceptable, but
  list each one. A description's pixel budget does not prove a fit; check the narrowest viewport.
- Before calling text an English leftover, find its `format_message!`; fixture data, upstream API text and bitmaps are
  not messages.
- The gallery offers the test languages too, so its setup screens show more language chips than a device.
- Every finding gets a crop, and whoever reports it opens the crop first.

## Presenting translation changes

The reader looks at the end of a message first. An id alone tells them nothing, so just before the closing question
every item shows the text itself: the English, what the file says now, and what is proposed.

### One item per message

Each message carries one item, in this order:

1. **A short title** naming the issue in words, not the id.
2. **The reasoning**: what is wrong or debatable, the options where there are several, a recommendation with the source
   it rests on, and anything about fit or length on the screen.
3. **One table per entry**, transposed: the fields are rows, so the table stays two columns wide and fits a narrow
   terminal.
4. **The question last**, in its own paragraph, naming the action and the id.

The layout, with a made-up entry:

```markdown
|          | `AbCdEfGhIj`                                         |
| -------- | ---------------------------------------------------- |
| English  | Couldn't restart. Try again.                         |
| Current  | Restartovat se nepodařilo. Zkuste to znovu.          |
| Proposed | Zařízení se nepodařilo restartovat. Zkuste to znovu. |
```

### The tables

- The header cell is the id in backticks; a glossary change puts the README path and line there and has no English row.
- English and Current are copied whole from the translator file, and Proposed is written out whole: never paraphrased,
  never cut short.
- Where options differ, one row per option, labelled with its name, in place of the single Proposed row.
- A source change has the header `` `old id` → (new) ``, as the new id exists only after extraction.
- Its rows are **English now**, **English proposed**, **Current** (the old id's translation) and **Proposed**.
- A no-break space shows as `⍽`, so a spacing change is visible; say once in the reasoning that it stands for U+00A0.
- Pad the columns so the table reads aligned in the raw text too.

### Reporting a change made

The same tables, with **Before** and **Now** for Current and Proposed, after a line on the change and its checks.
