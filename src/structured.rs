//! Canonical semantic content assembled directly from native PDF evidence.
//!
//! This module is below every renderer. It must not depend on Markdown or on
//! any serialized presentation format.

use std::collections::{HashMap, HashSet};

use crate::extractor::group_into_paragraph_flows_preserving_all_text;
use crate::types::{
    StructuredBlock, StructuredParagraph, StructuredSpan, StructuredTable, TextItem, TextLine,
};

/// Build the canonical semantic blocks directly from native structured evidence.
/// Renderers consume these blocks; this layer never consumes renderer output.
pub(crate) fn blocks_from_evidence(
    page: u32,
    items: &[TextItem],
    tagged_roles: &[(i64, String)],
    paragraphs: &[StructuredParagraph],
    tables: &[StructuredTable],
) -> Vec<StructuredBlock> {
    let mut blocks = Vec::new();

    for paragraph in paragraphs {
        let source: Vec<&TextItem> = paragraph
            .item_indices
            .iter()
            .filter_map(|index| items.get(*index as usize))
            .collect();
        let heading_level = source
            .iter()
            .filter_map(|item| item.mcid)
            .filter_map(|mcid| {
                tagged_roles
                    .iter()
                    .find(|(candidate, _)| *candidate == mcid)
            })
            .find_map(|(_, role)| {
                let normalized = role.trim_matches('"').to_ascii_uppercase();
                normalized
                    .strip_prefix('H')
                    .and_then(|level| level.parse::<u8>().ok())
                    .filter(|level| (1..=6).contains(level))
            });
        let is_list = paragraph
            .text
            .trim_start()
            .chars()
            .next()
            .is_some_and(|character| matches!(character, '•' | '●' | '▪'));
        let is_heading = !is_list && heading_level.is_some();
        let kind = if is_list {
            "list"
        } else if is_heading {
            "heading"
        } else {
            "paragraph"
        };
        blocks.push(StructuredBlock {
            page,
            kind: kind.to_string(),
            text: paragraph.text.clone(),
            level: heading_level,
            spans: Vec::new(),
        });
    }

    for table in tables {
        blocks.extend(table.cells.iter().filter_map(|row| {
            let text = row
                .iter()
                .map(|cell| cell.trim())
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            (!text.is_empty()).then(|| StructuredBlock {
                page,
                kind: "tableRow".to_string(),
                text,
                level: None,
                spans: Vec::new(),
            })
        }));
    }

    enrich_block_spans(&mut blocks, items);
    blocks
}

pub(crate) fn enrich_block_spans(blocks: &mut [StructuredBlock], items: &[TextItem]) {
    for block in blocks {
        if block.text.is_empty() || block.kind == "tableRow" || block.kind == "image" {
            continue;
        }
        let mut candidates = Vec::new();
        for item in items {
            let needle = item.text.trim();
            if needle.is_empty() {
                continue;
            }
            for (start, _) in block.text.match_indices(needle) {
                candidates.push((start, start + needle.len(), item));
            }
        }
        candidates.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| (right.1 - right.0).cmp(&(left.1 - left.0)))
        });

        let mut cursor = 0;
        for (start, end, item) in candidates {
            if start < cursor {
                continue;
            }
            if start > cursor {
                push_span(&mut block.spans, &block.text[cursor..start], None);
            }
            push_span(&mut block.spans, &block.text[start..end], Some(item));
            cursor = end;
        }
        if cursor < block.text.len() {
            push_span(&mut block.spans, &block.text[cursor..], None);
        }
        if block
            .spans
            .iter()
            .all(|span| !span.bold && !span.italic && !span.underline && !span.strikeout)
        {
            block.spans.clear();
        }
    }
}

fn push_span(spans: &mut Vec<StructuredSpan>, text: &str, item: Option<&TextItem>) {
    if text.is_empty() {
        return;
    }
    let next = StructuredSpan {
        text: text.to_string(),
        bold: item.is_some_and(|value| value.is_bold),
        italic: item.is_some_and(|value| value.is_italic),
        underline: item.is_some_and(|value| value.is_underline),
        strikeout: item.is_some_and(|value| value.is_strikeout),
    };
    if let Some(previous) = spans.last_mut() {
        if previous.bold == next.bold
            && previous.italic == next.italic
            && previous.underline == next.underline
            && previous.strikeout == next.strikeout
        {
            previous.text.push_str(&next.text);
            return;
        }
    }
    spans.push(next);
}

pub(crate) fn common_font_size(items: &[TextItem]) -> f32 {
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for item in items {
        *counts
            .entry((item.font_size * 10.0).round() as i32)
            .or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(size, count)| (*count, *size))
        .map(|(size, _)| size as f32 / 10.0)
        .unwrap_or(10.0)
}

pub(crate) fn paragraphs_excluding(
    items: &[TextItem],
    excluded_indices: &HashSet<u32>,
) -> Vec<StructuredParagraph> {
    let selected: Vec<TextItem> = items
        .iter()
        .enumerate()
        .filter(|(index, item)| {
            !excluded_indices.contains(&(*index as u32)) && !is_image_placeholder(&item.text)
        })
        .map(|(_, item)| item.clone())
        .collect();
    let flows = group_into_paragraph_flows_preserving_all_text(selected);
    let mut gaps = Vec::new();
    for flow in &flows {
        for pair in flow.windows(2) {
            let gap = pair[0].y - pair[1].y;
            if gap > 0.0 {
                gaps.push(gap);
            }
        }
    }
    gaps.sort_by(f32::total_cmp);
    let base_size = common_font_size(items);
    let ordinary_gap = gaps
        .get(gaps.len() / 4)
        .copied()
        .unwrap_or(base_size * 1.15)
        .min(base_size * 1.35);
    let break_gap = (ordinary_gap * 1.55).max(base_size * 1.35);
    let mut used = vec![false; items.len()];
    let mut paragraphs = Vec::new();

    for flow in flows {
        let mut previous_y: Option<f32> = None;
        let mut previous_font_size: Option<f32> = None;
        let mut previous_line: Option<TextLine> = None;
        for line in flow {
            let line_font_size = line
                .items
                .iter()
                .map(|item| item.font_size)
                .fold(0.0, f32::max);
            let marker_break = line.items.iter().any(|item| {
                let text = item.text.trim();
                matches!(text, "•" | "●" | "▪") || has_dot_leader(text)
            });
            let font_transition = previous_font_size.is_some_and(|size| {
                (size - line_font_size).abs() >= base_font_transition(size, line_font_size)
            });
            let inline_continuation = previous_line
                .as_ref()
                .is_some_and(|previous| lines_are_adjacent_inline_fragments(previous, &line));
            if previous_y.is_none_or(|y| y - line.y > break_gap)
                || marker_break
                || (font_transition && !inline_continuation)
            {
                paragraphs.push(StructuredParagraph {
                    text: String::new(),
                    x: f32::MAX,
                    y: f32::MAX,
                    width: 0.0,
                    height: 0.0,
                    item_indices: Vec::new(),
                });
            }
            let paragraph = paragraphs.last_mut().expect("paragraph exists");
            let line_text = structured_line_text(&line);
            let inline_without_space = inline_continuation
                && previous_font_size.is_some_and(|size| line_font_size < size);
            if !paragraph.text.is_empty()
                && !line_text.trim().is_empty()
                && !inline_without_space
            {
                paragraph.text.push(' ');
            }
            paragraph.text.push_str(line_text.trim());
            for line_item in &line.items {
                let index = items
                    .iter()
                    .enumerate()
                    .find(|(index, item)| !used[*index] && same_item(item, line_item))
                    .map(|(index, _)| index)
                    .expect("grouped item came from source evidence");
                used[index] = true;
                paragraph.item_indices.push(index as u32);
            }
            previous_y = Some(line.y);
            previous_font_size = Some(line_font_size);
            previous_line = Some(line);
        }
    }

    for paragraph in &mut paragraphs {
        let source: Vec<&TextItem> = paragraph
            .item_indices
            .iter()
            .map(|index| &items[*index as usize])
            .collect();
        let left = source.iter().map(|item| item.x).fold(f32::MAX, f32::min);
        let bottom = source.iter().map(|item| item.y).fold(f32::MAX, f32::min);
        let right = source
            .iter()
            .map(|item| item.x + item.width)
            .fold(f32::MIN, f32::max);
        let top = source
            .iter()
            .map(|item| item.y + item.height)
            .fold(f32::MIN, f32::max);
        paragraph.x = left;
        paragraph.y = bottom;
        paragraph.width = right - left;
        paragraph.height = top - bottom;
    }
    paragraphs.retain(|paragraph| !paragraph.text.trim().is_empty());
    paragraphs
}

fn lines_are_adjacent_inline_fragments(previous: &TextLine, current: &TextLine) -> bool {
    let (Some(left), Some(right)) = (previous.items.last(), current.items.first()) else {
        return false;
    };
    let smaller = left.font_size.min(right.font_size);
    let larger = left.font_size.max(right.font_size).max(1.0);
    if smaller / larger > 0.8 {
        return false;
    }
    let vertical_overlap = (left.y + left.height).min(right.y + right.height) - left.y.max(right.y);
    if vertical_overlap <= 0.0 {
        return false;
    }
    let left_edge = left.x + left.width;
    let gap = (right.x - left_edge).abs();
    gap <= larger
}

fn structured_line_text(line: &TextLine) -> String {
    line.text()
}

fn base_font_transition(left: f32, right: f32) -> f32 {
    left.min(right).max(1.0) * 0.15
}

pub(crate) fn is_parallel_prose_table(table: &crate::tables::Table) -> bool {
    if table.kind != crate::tables::TableKind::Data
        || !(2..=6).contains(&table.columns.len())
        || table.rows.len() < 3
    {
        return false;
    }
    let mut non_empty = 0usize;
    let mut long_prose = 0usize;
    let mut parallel_rows = 0usize;
    for row in &table.cells {
        let mut row_long = 0usize;
        for cell in row {
            let text = cell.trim();
            if text.is_empty() {
                continue;
            }
            non_empty += 1;
            let characters = text
                .chars()
                .filter(|character| !character.is_whitespace())
                .count();
            let alphabetic = text
                .chars()
                .filter(|character| character.is_alphabetic())
                .count();
            if characters >= 28
                && text.split_whitespace().count() >= 5
                && alphabetic * 5 >= characters * 3
            {
                long_prose += 1;
                row_long += 1;
            }
        }
        if row_long >= 2 {
            parallel_rows += 1;
        }
    }
    non_empty >= 5
        && non_empty < table.cells.len() * table.columns.len()
        && long_prose >= 4
        && long_prose * 2 >= non_empty
        && parallel_rows >= 2
}

fn same_item(left: &TextItem, right: &TextItem) -> bool {
    left.text == right.text
        && left.x == right.x
        && left.y == right.y
        && left.width == right.width
        && left.height == right.height
}

fn is_image_placeholder(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("[Image: ") && text.ends_with(']')
}

fn has_dot_leader(text: &str) -> bool {
    text.chars().filter(|character| *character == '.').count() >= 4
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ItemType;

    fn item(text: &str, x: f32, y: f32, size: f32) -> TextItem {
        TextItem {
            text: text.to_string(),
            x,
            y,
            width: 100.0,
            height: size,
            font_size: size,
            page: 1,
            item_type: ItemType::Text,
            ..TextItem::default()
        }
    }

    #[test]
    fn three_parallel_cards_remain_three_independent_flows() {
        let items = vec![
            item("Calibration", 36.0, 370.0, 14.0),
            item("Calibration body", 36.0, 340.0, 10.0),
            item("Data storage", 206.0, 370.0, 14.0),
            item("Storage body", 206.0, 340.0, 10.0),
            item("COM software", 388.0, 370.0, 14.0),
            item("Software body", 388.0, 340.0, 10.0),
        ];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let text: Vec<&str> = paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect();
        assert_eq!(
            text,
            [
                "Calibration",
                "Calibration body",
                "Data storage",
                "Storage body",
                "COM software",
                "Software body"
            ]
        );
    }

    #[test]
    fn paragraph_keeps_adjacent_subscript_with_its_sentence() {
        let mut prefix = item("CTX 300 O", 36.0, 727.68, 10.0);
        prefix.width = 324.0;
        let mut subscript = item("2 ", 360.05, 724.35, 5.83);
        subscript.width = 4.67;
        let mut suffix = item("Helium-free system)", 364.37, 727.68, 10.0);
        suffix.width = 196.65;

        let paragraphs = paragraphs_excluding(
            &[prefix, subscript, suffix],
            &HashSet::new(),
        );

        assert_eq!(paragraphs.len(), 1);
        assert_eq!(paragraphs[0].text, "CTX 300 O2 Helium-free system)");
        assert_eq!(paragraphs[0].item_indices, vec![0, 1, 2]);
    }

    #[test]
    fn canonical_blocks_preserve_separate_column_paragraphs() {
        let items = vec![
            item("Left column paragraph", 36.0, 340.0, 10.0),
            item("Right column paragraph", 315.0, 334.5, 10.0),
        ];
        let paragraphs = vec![
            StructuredParagraph {
                text: "Left column paragraph".into(),
                x: 36.0,
                y: 340.0,
                width: 100.0,
                height: 10.0,
                item_indices: vec![0],
            },
            StructuredParagraph {
                text: "Right column paragraph".into(),
                x: 315.0,
                y: 334.5,
                width: 100.0,
                height: 10.0,
                item_indices: vec![1],
            },
        ];

        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, "Left column paragraph");
        assert_eq!(blocks[1].text, "Right column paragraph");
    }
}
