//! Canonical semantic content assembled directly from native PDF evidence.
//!
//! This module is below every renderer. It must not depend on Markdown or on
//! any serialized presentation format.

use std::collections::{HashMap, HashSet};

use crate::extractor::{
    group_into_lines_preserving_all_text, group_into_paragraph_flows_preserving_all_text,
};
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
        let is_list = is_list_item_text(&paragraph.text);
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

    join_split_list_markers(&mut blocks);

    for table in tables {
        for (row_index, row) in table.cells.iter().enumerate() {
            blocks.extend(canonical_table_row_blocks(
                page, row, row_index, table, items,
            ));
        }
    }

    blocks.retain(|block| !is_only_list_markers(&block.text));

    enrich_block_spans(&mut blocks, items);
    blocks
}

fn is_only_list_markers(text: &str) -> bool {
    let mut saw_marker = false;
    for character in text.chars() {
        if character.is_whitespace() {
            continue;
        }
        if matches!(character, '•' | '●' | '○' | '◦' | '▪' | '▫' | '◆' | '◇') {
            saw_marker = true;
            continue;
        }
        return false;
    }
    saw_marker
}

fn join_split_list_markers(blocks: &mut Vec<StructuredBlock>) {
    let mut index = 0;
    while index + 1 < blocks.len() {
        let marker = blocks[index].text.trim().to_string();
        if matches!(
            marker.as_str(),
            "•" | "●" | "○" | "◦" | "▪" | "▫" | "◆" | "◇"
        ) && blocks[index + 1].kind == "paragraph"
            && !blocks[index + 1].text.trim().is_empty()
        {
            let body = blocks.remove(index + 1);
            blocks[index].kind = "list".to_string();
            blocks[index].text = format!("{marker} {}", body.text.trim());
            continue;
        }
        index += 1;
    }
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
    let canonical_lines = group_into_lines_preserving_all_text(selected.clone());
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
            }) || line_starts_list_item(&line);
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
                && !line_text.starts_with(char::is_whitespace)
                && previous_line.as_ref().is_some_and(|previous| {
                    !structured_line_text(previous).ends_with(char::is_whitespace)
                });
            if !paragraph.text.is_empty() && !line_text.trim().is_empty() && !inline_without_space {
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
    let mut source_used = vec![false; items.len()];
    let mut canonical_rank = HashMap::new();
    let mut next_rank = 0usize;
    for line in canonical_lines {
        for line_item in line.items {
            if let Some(index) = items
                .iter()
                .enumerate()
                .find(|(index, item)| !source_used[*index] && same_item(item, &line_item))
                .map(|(index, _)| index)
            {
                source_used[index] = true;
                canonical_rank.insert(index as u32, next_rank);
                next_rank += 1;
            }
        }
    }
    paragraphs.sort_by_key(|paragraph| {
        paragraph
            .item_indices
            .iter()
            .filter_map(|index| canonical_rank.get(index))
            .copied()
            .min()
            .unwrap_or(usize::MAX)
    });
    paragraphs.retain(|paragraph| !paragraph.text.trim().is_empty());
    paragraphs
}

fn canonical_table_row_text(row: &[String]) -> String {
    row.iter()
        .map(|cell| cell.trim())
        .filter(|cell| !cell.is_empty() && *cell != "|")
        .collect::<Vec<_>>()
        .join("\t")
}

fn canonical_table_row_blocks(
    page: u32,
    row: &[String],
    row_index: usize,
    table: &StructuredTable,
    items: &[TextItem],
) -> Vec<StructuredBlock> {
    let nonempty: Vec<&str> = row
        .iter()
        .map(|cell| cell.trim())
        .filter(|cell| !cell.is_empty())
        .collect();
    if nonempty.len() == 1 {
        let list_items = split_bullet_list(nonempty[0]);
        if list_items.len() > 1 {
            return list_items
                .into_iter()
                .map(|text| StructuredBlock {
                    page,
                    kind: "list".to_string(),
                    text,
                    level: None,
                    spans: Vec::new(),
                })
                .collect();
        }
    }
    let text = canonical_table_row_positioned_text(row_index, table, items)
        .unwrap_or_else(|| canonical_table_row_text(row));
    if text.is_empty() {
        Vec::new()
    } else {
        vec![StructuredBlock {
            page,
            kind: "tableRow".to_string(),
            text,
            level: None,
            spans: Vec::new(),
        }]
    }
}

fn canonical_table_row_positioned_text(
    row_index: usize,
    table: &StructuredTable,
    items: &[TextItem],
) -> Option<String> {
    if table.basis != "rect" {
        return None;
    }
    table.rows.get(row_index)?;
    let row_items: Vec<&TextItem> = table
        .item_indices
        .iter()
        .filter_map(|index| items.get(*index as usize))
        .filter(|item| {
            !is_image_placeholder(&item.text)
                && table
                    .rows
                    .iter()
                    .enumerate()
                    .min_by(|(_, left), (_, right)| {
                        (item.y - **left).abs().total_cmp(&(item.y - **right).abs())
                    })
                    .is_some_and(|(nearest, _)| nearest == row_index)
        })
        .collect();
    if row_items.is_empty() {
        return None;
    }
    let largest_font = row_items
        .iter()
        .map(|item| item.font_size)
        .fold(0.0, f32::max);
    let has_positioned_script = row_items.iter().any(|item| {
        item.font_size < largest_font * 0.85
            && item
                .text
                .trim()
                .chars()
                .all(|character| character.is_ascii_digit())
    });
    if has_positioned_script {
        let (scripts, body): (Vec<&TextItem>, Vec<&TextItem>) =
            row_items.into_iter().partition(|item| {
                item.font_size < largest_font * 0.85
                    && item
                        .text
                        .trim()
                        .chars()
                        .all(|character| character.is_ascii_digit())
            });
        let mut lines = group_into_lines_preserving_all_text(body.into_iter().cloned().collect());
        for script in scripts {
            if let Some(line) = lines.iter_mut().min_by(|left, right| {
                (script.y - left.y)
                    .abs()
                    .total_cmp(&(script.y - right.y).abs())
            }) {
                line.items.push(script.clone());
            }
        }
        let text = lines
            .iter_mut()
            .map(|line| {
                line.items.sort_by(|left, right| left.x.total_cmp(&right.x));
                let items: Vec<&TextItem> = line.items.iter().collect();
                crate::tables::join_cell_items(&items)
            })
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return (!text.trim().is_empty()).then_some(text);
    }
    None
}

fn split_bullet_list(text: &str) -> Vec<String> {
    let text = text.trim();
    let Some(marker) = text
        .chars()
        .next()
        .filter(|marker| matches!(marker, '•' | '●' | '○' | '◦' | '▪' | '▫' | '◆' | '◇'))
    else {
        return Vec::new();
    };
    text.split(marker)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| format!("{marker} {item}"))
        .collect()
}

fn line_starts_list_item(line: &TextLine) -> bool {
    is_list_item_text(&structured_line_text(line))
}

fn is_list_item_text(text: &str) -> bool {
    let text = text.trim_start();
    for marker in ['•', '●', '○', '◦', '▪', '▫', '◆', '◇'] {
        if let Some(rest) = text.strip_prefix(marker) {
            return !rest.is_empty();
        }
    }
    for marker in ['-', '*'] {
        if let Some(rest) = text.strip_prefix(marker) {
            return rest.is_empty() || rest.starts_with(char::is_whitespace);
        }
    }

    let marker_end = text
        .char_indices()
        .take_while(|(_, character)| character.is_ascii_digit())
        .last()
        .map(|(index, character)| index + character.len_utf8())
        .filter(|end| *end > 0)
        .or_else(|| {
            let mut characters = text.char_indices();
            let (index, character) = characters.next()?;
            character
                .is_ascii_alphabetic()
                .then_some(index + character.len_utf8())
        });
    if let Some(end) = marker_end {
        let rest = &text[end..];
        if let Some(after_punctuation) = rest.strip_prefix(['.', ')']) {
            return after_punctuation.is_empty()
                || after_punctuation.starts_with(char::is_whitespace);
        }
    }

    let Some(parenthesized) = text.strip_prefix('(') else {
        return false;
    };
    let Some(end) = parenthesized.find(')') else {
        return false;
    };
    let marker = &parenthesized[..end];
    let rest = &parenthesized[end + 1..];
    !marker.is_empty()
        && (marker.chars().all(|character| character.is_ascii_digit())
            || (marker.len() == 1
                && marker
                    .chars()
                    .all(|character| character.is_ascii_alphabetic())))
        && (rest.is_empty() || rest.starts_with(char::is_whitespace))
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
    let Some(bullet_index) = line
        .items
        .iter()
        .position(|item| matches!(item.text.trim(), "•" | "●" | "▪"))
    else {
        return line.text();
    };
    let Some(body_index) = line
        .items
        .iter()
        .enumerate()
        .skip(bullet_index + 1)
        .find_map(|(index, item)| {
            item.text.trim_start().chars().next().and_then(|character| {
                (character.is_lowercase() || character.is_ascii_digit()).then_some(index)
            })
        })
    else {
        return line.text();
    };
    let body = &line.items[body_index];
    let body_starts_with_digit = body
        .text
        .trim_start()
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_digit());
    let Some(prefix_index) =
        line.items
            .iter()
            .enumerate()
            .skip(body_index + 1)
            .find_map(|(index, item)| {
                let trimmed = item.text.trim();
                let count = trimmed.chars().count();
                let prefix_shape = if body_starts_with_digit {
                    (1..=4).contains(&count)
                        && trimmed.chars().all(|character| character.is_ascii_digit())
                } else {
                    (1..=12).contains(&count)
                        && trimmed.chars().next().is_some_and(char::is_uppercase)
                };
                (prefix_shape
                    && item.x > body.x
                    && item.x <= body.x + body.font_size * 4.0
                    && item.x + item.width < body.x + body.width)
                    .then_some(index)
            })
    else {
        return line.text();
    };
    let mut recovered = line.clone();
    let prefix = recovered.items.remove(prefix_index);
    recovered.items[body_index].text = format!(
        "{}{}",
        prefix.text.trim(),
        recovered.items[body_index].text.trim_start()
    );
    let recovered = recovered.text();
    let mut characters = recovered.chars();
    let marker = characters
        .next()
        .expect("recovered bullet line is non-empty");
    let rest = characters.as_str();
    if rest
        .chars()
        .next()
        .is_some_and(|character| !character.is_whitespace())
    {
        format!("{marker} {rest}")
    } else {
        recovered
    }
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

        let paragraphs = paragraphs_excluding(&[prefix, subscript, suffix], &HashSet::new());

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

    #[test]
    fn canonical_blocks_keep_stacked_bullets_separate() {
        let items = vec![
            item("• Either conducted directly via a cable", 36.0, 340.0, 10.0),
            item(
                "• Or amplified and converted to a 4-20 mA signal",
                36.0,
                328.0,
                10.0,
            ),
            item("• And sent to the central unit", 36.0, 316.0, 10.0),
        ];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        let text: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(
            text,
            [
                "• Either conducted directly via a cable",
                "• Or amplified and converted to a 4-20 mA signal",
                "• And sent to the central unit",
            ]
        );
        assert!(blocks.iter().all(|block| block.kind == "list"));
    }

    #[test]
    fn canonical_blocks_preserve_distinct_list_markers() {
        let items = vec![
            item("○ White bullet", 36.0, 340.0, 10.0),
            item("- Hyphen item", 36.0, 328.0, 10.0),
            item("2) Numbered item", 36.0, 316.0, 10.0),
        ];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        let text: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(
            text,
            ["○ White bullet", "- Hyphen item", "2) Numbered item"]
        );
        assert!(blocks.iter().all(|block| block.kind == "list"));
    }

    #[test]
    fn canonical_blocks_keep_table_rows_separate_without_pipe_markers() {
        let items = vec![
            item("a", 36.0, 340.0, 10.0),
            item("a", 120.0, 340.0, 10.0),
            item("b", 36.0, 328.0, 10.0),
            item("b", 120.0, 328.0, 10.0),
        ];
        let tables = vec![StructuredTable {
            basis: "rect".into(),
            columns: vec![36.0, 200.0],
            rows: vec![340.0, 328.0],
            cells: vec![vec!["a".into(), "a".into()], vec!["b".into(), "b".into()]],
            item_indices: vec![0, 1, 2, 3],
        }];
        let blocks = blocks_from_evidence(1, &items, &[], &[], &tables);
        let text: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(text, ["a\ta", "b\tb"]);
        assert!(blocks.iter().all(|block| block.kind == "tableRow"));
        assert!(
            blocks.iter().all(|block| !block.text.contains('|')),
            "table row blocks must not use presentation pipes"
        );
    }

    #[test]
    fn canonical_blocks_keep_chemical_subscripts_in_formula_text() {
        let mut prefix = item("CO", 72.0, 720.0, 12.0);
        prefix.width = 16.0;
        let mut subscript = item("₂", 88.0, 717.0, 7.0);
        subscript.width = 6.0;
        let mut suffix = item(" and H", 94.0, 720.0, 12.0);
        suffix.width = 36.0;
        let mut h_sub = item("₂", 130.0, 717.0, 7.0);
        h_sub.width = 6.0;
        let mut s = item("S", 136.0, 720.0, 12.0);
        s.width = 8.0;
        let items = vec![prefix, subscript, suffix, h_sub, s];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "CO₂ and H₂S");
        assert!(!blocks[0].text.contains("CO ₂"));
        assert!(!blocks[0].text.contains("H ₂"));
    }

    #[test]
    fn canonical_paragraphs_keep_image_placeholders_out_of_blocks() {
        let items = vec![
            item("Real paragraph text.", 36.0, 340.0, 10.0),
            item("[Image: Im0]", 36.0, 328.0, 10.0),
        ];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        assert_eq!(paragraphs.len(), 1);
        assert_eq!(paragraphs[0].text, "Real paragraph text.");
        assert_eq!(paragraphs[0].item_indices, vec![0]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "Real paragraph text.");
        assert_eq!(items[1].text, "[Image: Im0]");
        assert!(matches!(items[1].item_type, ItemType::Text));
    }

    #[test]
    fn canonical_blocks_keep_inline_fragments_with_their_sentence() {
        let mut prefix = item("CTX 300 O", 36.0, 727.68, 10.0);
        prefix.width = 324.0;
        let mut subscript = item("2 ", 360.05, 724.35, 5.83);
        subscript.width = 4.67;
        let mut suffix = item("Helium-free system)", 364.37, 727.68, 10.0);
        suffix.width = 196.65;
        let items = vec![prefix, subscript, suffix];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, "paragraph");
        assert_eq!(blocks[0].text, "CTX 300 O2 Helium-free system)");
    }

    #[test]
    fn canonical_blocks_keep_four_parallel_panels_in_column_order() {
        let mut items = Vec::new();
        for (column, x) in [18.9, 160.4, 301.9, 443.4].into_iter().enumerate() {
            for line in 0..3 {
                let mut entry = item(
                    &format!("panel {column} line {line}"),
                    x,
                    661.7 - line as f32 * 7.0,
                    7.0,
                );
                entry.width = if column == 3 { 86.0 } else { 135.0 };
                items.push(entry);
            }
        }
        for line in 0..4 {
            items.push(item(
                &format!("unrelated page text {line}"),
                40.0 + line as f32 * 18.0,
                760.0 - line as f32 * 12.0,
                10.0,
            ));
        }

        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let panel_text: Vec<&str> = paragraphs
            .iter()
            .filter(|paragraph| paragraph.text.starts_with("panel"))
            .map(|paragraph| paragraph.text.as_str())
            .collect();

        assert_eq!(
            panel_text,
            [
                "panel 0 line 0 panel 0 line 1 panel 0 line 2",
                "panel 1 line 0 panel 1 line 1 panel 1 line 2",
                "panel 2 line 0 panel 2 line 1 panel 2 line 2",
                "panel 3 line 0 panel 3 line 1 panel 3 line 2",
            ]
        );
    }

    #[test]
    fn canonical_blocks_recognize_damaged_bullet_without_a_space() {
        let items = vec![
            item(
                "•est and Calibration solution for the instrument",
                40.0,
                340.0,
                9.0,
            ),
            item("• Simple to use", 40.0, 331.0, 9.0),
        ];
        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);

        assert_eq!(blocks.len(), 2);
        assert!(blocks.iter().all(|block| block.kind == "list"));
        assert_eq!(
            blocks[0].text,
            "•est and Calibration solution for the instrument"
        );
        assert_eq!(blocks[1].text, "• Simple to use");
    }

    #[test]
    fn canonical_blocks_reconstruct_threshold_formula_list() {
        let mut title = item(
            "Configuration of thresholds as standard*:",
            36.0,
            340.0,
            10.0,
        );
        title.width = 190.0;
        let mut oxygen = item("• O", 36.0, 328.0, 10.0);
        oxygen.width = 18.0;
        let mut oxygen_subscript = item("₂", 54.0, 325.0, 6.0);
        oxygen_subscript.width = 5.0;
        let decreasing = item(" : decreasing threshold", 59.0, 328.0, 10.0);
        let mut gases = item("• CO/CO", 36.0, 316.0, 10.0);
        gases.width = 47.0;
        let mut carbon_subscript = item("₂", 83.0, 313.0, 6.0);
        carbon_subscript.width = 5.0;
        let mut methane = item("/CH", 88.0, 316.0, 10.0);
        methane.width = 18.0;
        let mut methane_subscript = item("₄", 106.0, 313.0, 6.0);
        methane_subscript.width = 5.0;
        let mut hydrogen = item("/LPG/H", 111.0, 316.0, 10.0);
        hydrogen.width = 35.0;
        let mut hydrogen_subscript = item("₂", 146.0, 313.0, 6.0);
        hydrogen_subscript.width = 5.0;
        let increasing = item(" : increasing threshold", 151.0, 316.0, 10.0);
        let items = vec![
            title,
            oxygen,
            oxygen_subscript,
            decreasing,
            gases,
            carbon_subscript,
            methane,
            methane_subscript,
            hydrogen,
            hydrogen_subscript,
            increasing,
        ];

        let paragraphs = paragraphs_excluding(&items, &HashSet::new());
        let blocks = blocks_from_evidence(1, &items, &[], &paragraphs, &[]);
        let text: Vec<&str> = blocks.iter().map(|block| block.text.as_str()).collect();

        assert_eq!(
            text,
            [
                "Configuration of thresholds as standard*:",
                "• O₂ : decreasing threshold",
                "• CO/CO₂/CH₄/LPG/H₂ : increasing threshold",
            ]
        );
        for damaged in ["O ₂", "CO ₂", "CH ₄", "H ₂"] {
            assert!(text.iter().all(|block| !block.contains(damaged)));
        }
        assert_eq!(blocks[1].kind, "list");
        assert_eq!(blocks[2].kind, "list");
    }
}
