//! Read-only document-level native evidence that is not part of page content streams.

use crate::types::{PdfAttachment, PdfMetadataEntry, PdfOutline, PdfPageLabel};
use lopdf::{Document, Object, ObjectId};
use std::collections::HashSet;

fn dictionary<'a>(
    doc: &'a Document,
    value: &'a Object,
) -> Option<(&'a lopdf::Dictionary, Option<ObjectId>)> {
    match value {
        Object::Dictionary(dict) => Some((dict, None)),
        Object::Reference(id) => doc.get_dictionary(*id).ok().map(|dict| (dict, Some(*id))),
        _ => None,
    }
}

fn text(value: &Object) -> Option<String> {
    match value {
        Object::String(bytes, _) => Some(String::from_utf8_lossy(bytes).into_owned()),
        Object::Name(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        Object::Integer(value) => Some(value.to_string()),
        Object::Real(value) => Some(value.to_string()),
        Object::Boolean(value) => Some(value.to_string()),
        _ => None,
    }
}

pub(crate) fn metadata(doc: &Document) -> Vec<PdfMetadataEntry> {
    let Ok(info) = doc.trailer.get(b"Info") else {
        return Vec::new();
    };
    let Some((dict, object)) = dictionary(doc, info) else {
        return Vec::new();
    };
    dict.iter()
        .filter_map(|(key, value)| {
            Some(PdfMetadataEntry {
                object: object.map(Into::into),
                key: String::from_utf8_lossy(key).into_owned(),
                value: text(value)?,
            })
        })
        .collect()
}

pub(crate) fn page_labels(doc: &Document) -> Vec<PdfPageLabel> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Ok(labels) = catalog.get(b"PageLabels") else {
        return Vec::new();
    };
    let Some((dict, _)) = dictionary(doc, labels) else {
        return Vec::new();
    };
    let Some(nums) = dict
        .get(b"Nums")
        .ok()
        .and_then(|value| value.as_array().ok())
    else {
        return Vec::new();
    };
    nums.chunks_exact(2)
        .filter_map(|pair| {
            let start_page_index = pair[0].as_i64().ok()? as u32;
            let (label, _) = dictionary(doc, &pair[1])?;
            Some(PdfPageLabel {
                start_page_index,
                prefix: label.get(b"P").ok().and_then(text).unwrap_or_default(),
                style: label.get(b"S").ok().and_then(text).unwrap_or_default(),
                start_number: label
                    .get(b"St")
                    .ok()
                    .and_then(|value| value.as_i64().ok())
                    .unwrap_or(1) as u32,
            })
        })
        .collect()
}

pub(crate) fn outlines(doc: &Document) -> Vec<PdfOutline> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Some(root) = catalog
        .get(b"Outlines")
        .ok()
        .and_then(|value| value.as_reference().ok())
    else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut stack = doc
        .get_dictionary(root)
        .ok()
        .and_then(|dict| dict.get(b"First").ok())
        .and_then(|value| value.as_reference().ok())
        .map(|first| vec![(first, vec![root])])
        .unwrap_or_default();
    let mut visited = HashSet::new();
    while let Some((id, parents)) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        let Ok(dict) = doc.get_dictionary(id) else {
            continue;
        };
        let title = dict.get(b"Title").ok().and_then(text).unwrap_or_default();
        let destination_object = dict
            .get(b"Dest")
            .ok()
            .and_then(|value| match value {
                Object::Reference(id) => Some(*id),
                Object::Array(values) => values.first().and_then(|value| value.as_reference().ok()),
                _ => None,
            })
            .map(Into::into);
        result.push(PdfOutline {
            object: id.into(),
            parent_path: parents.iter().copied().map(Into::into).collect(),
            title,
            destination_object,
        });
        if let Some(next) = dict
            .get(b"Next")
            .ok()
            .and_then(|value| value.as_reference().ok())
        {
            stack.push((next, parents.clone()));
        }
        if let Some(child) = dict
            .get(b"First")
            .ok()
            .and_then(|value| value.as_reference().ok())
        {
            let mut child_parents = parents;
            child_parents.push(id);
            stack.push((child, child_parents));
        }
    }
    result
}

pub(crate) fn attachments(doc: &Document) -> Vec<PdfAttachment> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Some((names, _)) = catalog
        .get(b"Names")
        .ok()
        .and_then(|value| dictionary(doc, value))
    else {
        return Vec::new();
    };
    let Some((embedded, _)) = names
        .get(b"EmbeddedFiles")
        .ok()
        .and_then(|value| dictionary(doc, value))
    else {
        return Vec::new();
    };
    let Some(entries) = embedded
        .get(b"Names")
        .ok()
        .and_then(|value| value.as_array().ok())
    else {
        return Vec::new();
    };
    entries
        .chunks_exact(2)
        .filter_map(|pair| {
            let name = text(&pair[0])?;
            let (spec, file_spec_id) = dictionary(doc, &pair[1])?;
            let stream_id = spec
                .get(b"EF")
                .ok()
                .and_then(|value| dictionary(doc, value))
                .and_then(|(ef, _)| ef.get(b"F").ok())
                .and_then(|value| value.as_reference().ok());
            let byte_length = stream_id
                .and_then(|id| doc.get_object(id).ok())
                .and_then(|value| value.as_stream().ok())
                .map(|stream| stream.content.len() as u64)
                .unwrap_or(0);
            Some(PdfAttachment {
                name,
                file_spec_object: file_spec_id.map(Into::into),
                stream_object: stream_id.map(Into::into),
                byte_length,
            })
        })
        .collect()
}
