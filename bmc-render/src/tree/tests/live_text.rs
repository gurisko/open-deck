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

use super::*;
use bmc_ui::LiveText;

const NOW: i64 = 1_700_000_000;
const HOUR: i64 = 3_600;

const ANCHOR: i64 = NOW + 3 * HOUR;
const FORMAT: RelTimeFormat = RelTimeFormat {
    length: RelTimeLength::Long,
    segments: RelTimeSegments::Single,
    breaks: RelTimeBreaks::Anywhere,
};
const CLAMP: RelTimeClamp = RelTimeClamp::RemainingOnly;
const IN_HOURS: LiveText = LiveText::RelTime {
    anchor: ANCHOR,
    format: FORMAT,
    clamp: CLAMP,
};

/// What layout made of `node` at [`NOW`] in English:
/// its taffy style, the words it measures and draws,
/// and when it asked to be woken.
fn laid_out(node: &Node) -> (Style, Vec<String>, Option<u32>) {
    let mut taffy = TaffyTree::new();
    let mut result = TreeResult::default();
    let id = build_taffy_node(
        &mut taffy,
        node,
        NOW,
        &bmc_intl::formatter(bmc_intl::Language::default()),
        &crate::components::RelTimeWords::new(),
        &mut result,
        &mut Vec::new(),
    )
    .expect("BUG: a paragraph leaf always builds");
    let words = taffy
        .get_node_context(id)
        .and_then(|context| context.paragraph.as_ref())
        .expect("BUG: a paragraph leaf carries its spans")
        .spans
        .iter()
        .map(|span| span.content.clone())
        .collect();
    let style = taffy
        .style(id)
        .expect("BUG: the node was just built")
        .clone();
    (style, words, result.next_frame_delay_ms)
}

fn paragraph(spans: Vec<Span>) -> Node {
    Node::Paragraph {
        props: PropsData::default(),
        base_style: TextStyle::default(),
        spans,
    }
}

#[test]
fn a_live_span_is_worded_among_its_paragraphs_words_and_wakes_the_frame() {
    let (_, words, wake) = laid_out(&paragraph(vec![
        Span::plain("Next payout "),
        Span::live(IN_HOURS),
        Span::plain("."),
    ]));

    assert_eq!(words, ["Next payout ", "in 3 hours", "."]);
    assert!(wake.is_some(), "a label counting down has a next change");
}

#[test]
fn a_paragraph_without_live_text_asks_for_no_wake() {
    let (_, _, wake) = laid_out(&paragraph(vec![Span::plain("Next payout")]));
    assert_eq!(wake, None);
}

/// Widgets built before live spans still send the node, so it
/// has to land exactly where the paragraph the SDK sends now does.
#[test]
fn a_relative_time_node_lays_out_as_its_one_span_paragraph() {
    let node = Node::RelTime {
        anchor: ANCHOR,
        format: FORMAT,
        clamp: CLAMP,
        style: TextStyle::default(),
    };

    assert_eq!(
        laid_out(&node),
        laid_out(&paragraph(vec![Span::live(IN_HOURS)]))
    );
}
