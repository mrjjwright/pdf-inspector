#![deny(clippy::all)]

use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::collections::HashSet;
use std::panic;

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

/// PDF document type classification.
#[napi(string_enum)]
pub enum PdfType {
    TextBased,
    Scanned,
    ImageBased,
    Mixed,
}

/// Type of a positioned text item.
#[napi(string_enum)]
pub enum ItemType {
    Text,
    Image,
    Link,
    FormField,
}

/// Selects when OCR runs.
#[napi(string_enum)]
#[derive(Clone, Copy)]
pub enum OcrMode {
    /// Never run OCR; return the native extraction in the OCR result shape.
    Off,
    /// Run OCR only on pages selected by the native quality signals.
    Auto,
    /// Run OCR on every selected page.
    Force,
}

/// How final page content was sourced.
#[napi(string_enum)]
pub enum PageContentSource {
    Native,
    Ocr,
    Fused,
}

// ---------------------------------------------------------------------------
// Result types
// ---------------------------------------------------------------------------

/// Full PDF processing result with markdown and metadata.
#[napi(object)]
pub struct PdfResult {
    pub pdf_type: PdfType,
    pub markdown: Option<String>,
    pub page_count: u32,
    pub processing_time_ms: u32,
    /// 1-indexed page numbers that need OCR.
    pub pages_needing_ocr: Vec<u32>,
    /// Machine-readable OCR reasons by 1-indexed page.
    pub ocr_reasons_by_page: Vec<PageOcrReasons>,
    pub title: Option<String>,
    pub confidence: f64,
    pub is_complex_layout: bool,
    pub pages_with_tables: Vec<u32>,
    pub pages_with_columns: Vec<u32>,
    pub has_encoding_issues: bool,
}

/// OCR reasons for a single 1-indexed page.
#[napi(object)]
pub struct PageOcrReasons {
    pub page: u32,
    pub reasons: Vec<String>,
}

/// Lightweight PDF classification result.
#[napi(object)]
pub struct PdfClassification {
    pub pdf_type: PdfType,
    pub page_count: u32,
    /// 0-indexed page numbers that need OCR.
    pub pages_needing_ocr: Vec<u32>,
    pub confidence: f64,
}

/// A device RGB colour, components in `0.0`-`1.0`.
#[napi(object)]
pub struct ColorJs {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

#[napi(object)]
pub struct PdfObjectRefJs {
    pub object: u32,
    pub generation: u32,
}

#[napi(object)]
pub struct PdfSourceLocatorJs {
    pub page_object: PdfObjectRefJs,
    pub container_path: Vec<PdfObjectRefJs>,
    pub content_stream: Option<PdfObjectRefJs>,
    pub operation_index: u32,
    pub operand_index: Option<u32>,
    pub raw_bytes: Buffer,
    pub decoded_text: String,
    pub text_matrix: Option<Vec<f64>>,
    pub ctm: Option<Vec<f64>>,
    pub font_resource: String,
    pub font_size: f64,
    pub text_render_mode: i32,
    pub char_spacing: f64,
    pub word_spacing: f64,
    pub text_rise: f64,
    pub fill_color: Option<ColorJs>,
    pub stroke_color: Option<ColorJs>,
}

/// A positioned text item extracted from a PDF.
#[napi(object)]
pub struct TextItem {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub font: String,
    pub font_tag: String,
    pub font_size: f64,
    pub page: u32,
    pub is_bold: bool,
    pub is_italic: bool,
    /// Underline detected geometrically (drawn rule/thin rect under the
    /// baseline) — PDFs carry no underline font flag.
    pub is_underline: bool,
    /// Strikeout detected geometrically (rule crossing the glyphs at mid
    /// x-height).
    pub is_strikeout: bool,
    pub item_type: ItemType,
    /// URL for link items, `None` for other types.
    pub link_url: Option<String>,
    /// Marked Content ID linking this item to tagged-PDF structure.
    pub mcid: Option<i64>,
    /// Colour the glyphs paint with, `None` when it could not be resolved.
    pub color: Option<ColorJs>,
    pub source_locators: Vec<PdfSourceLocatorJs>,
}

#[napi(object)]
pub struct PdfRectJs {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Fill colour, `None` when the rect was never filled.
    pub fill_color: Option<ColorJs>,
    /// Stroke colour, `None` when the rect was never stroked.
    pub stroke_color: Option<ColorJs>,
}

#[napi(object)]
pub struct PdfLineJs {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// One painted placement of an image XObject.
///
/// `x`/`y` are the placement's left and bottom edges in PDF points with the
/// origin at the page bottom-left, matching `TextItem` coordinates. An image
/// painted twice appears twice, sharing an `xref`.
#[napi(object)]
pub struct PdfImageJs {
    /// Object number of the image XObject stream.
    pub xref: u32,
    pub xref_generation: u32,
    pub resource_path: Vec<String>,
    pub paint_source: PdfSourceLocatorJs,
    pub is_inline: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Source raster width in pixels (`/Width`).
    pub pixel_width: u32,
    /// Source raster height in pixels (`/Height`).
    pub pixel_height: u32,
    /// Stream length in bytes, still in its `/Filter` encoding.
    pub byte_length: f64,
}

#[napi(object)]
pub struct PdfAnnotationJs {
    pub object: Option<PdfObjectRefJs>,
    pub subtype: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub contents: Option<String>,
    pub uri: Option<String>,
}

#[napi(object)]
pub struct PdfFormFieldJs {
    pub field_object: PdfObjectRefJs,
    pub name: String,
    pub field_type: String,
    pub value: String,
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[napi(object)]
pub struct PdfStructureElementJs {
    pub object: PdfObjectRefJs,
    pub parent_path: Vec<PdfObjectRefJs>,
    pub role: String,
    pub page_object: Option<PdfObjectRefJs>,
    pub mcids: Vec<i64>,
}

#[napi(object)]
pub struct PdfMetadataEntryJs {
    pub object: Option<PdfObjectRefJs>,
    pub key: String,
    pub value: String,
}

#[napi(object)]
pub struct PdfOutlineJs {
    pub object: PdfObjectRefJs,
    pub parent_path: Vec<PdfObjectRefJs>,
    pub title: String,
    pub destination_object: Option<PdfObjectRefJs>,
}

#[napi(object)]
pub struct PdfPageLabelJs {
    pub start_page_index: u32,
    pub prefix: String,
    pub style: String,
    pub start_number: u32,
}

#[napi(object)]
pub struct PdfAttachmentJs {
    pub name: String,
    pub file_spec_object: Option<PdfObjectRefJs>,
    pub stream_object: Option<PdfObjectRefJs>,
    pub byte_length: f64,
}

#[napi(object)]
pub struct TaggedRoleJs {
    pub mcid: i64,
    pub role: String,
}

#[napi(object)]
pub struct StructuredTableJs {
    pub basis: String,
    pub columns: Vec<f64>,
    pub rows: Vec<f64>,
    pub cells: Vec<Vec<String>>,
    pub item_indices: Vec<u32>,
}

#[napi(object)]
pub struct StructuredParagraphJs {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub item_indices: Vec<u32>,
}

#[napi(object)]
pub struct StructuredBlockJs {
    pub kind: String,
    pub text: String,
}

#[napi(object)]
pub struct PdfEvidenceLinkJs {
    pub from: String,
    pub to: String,
    pub relation: String,
}

#[napi(object)]
pub struct StructuredPageJs {
    pub page: u32,
    pub page_xref: u32,
    pub page_xref_generation: u32,
    pub page_box: Option<Vec<f64>>,
    pub media_box: Option<Vec<f64>>,
    pub crop_box: Option<Vec<f64>>,
    pub bleed_box: Option<Vec<f64>>,
    pub trim_box: Option<Vec<f64>>,
    pub art_box: Option<Vec<f64>>,
    pub rotation: i32,
    pub needs_ocr: bool,
    pub ocr_reasons: Vec<String>,
    pub items: Vec<TextItem>,
    pub raw_items: Vec<TextItem>,
    pub rects: Vec<PdfRectJs>,
    pub lines: Vec<PdfLineJs>,
    /// Image XObject placements on this page, in paint order.
    pub images: Vec<PdfImageJs>,
    pub annotations: Vec<PdfAnnotationJs>,
    pub tagged_roles: Vec<TaggedRoleJs>,
    pub paragraphs: Vec<StructuredParagraphJs>,
    pub tables: Vec<StructuredTableJs>,
    pub blocks: Vec<StructuredBlockJs>,
    pub evidence_links: Vec<PdfEvidenceLinkJs>,
}

#[napi(object)]
pub struct StructuredPagesResultJs {
    pub schema_version: String,
    pub capabilities: Vec<String>,
    pub form_fields: Vec<PdfFormFieldJs>,
    pub structure_elements: Vec<PdfStructureElementJs>,
    pub metadata: Vec<PdfMetadataEntryJs>,
    pub outlines: Vec<PdfOutlineJs>,
    pub page_labels: Vec<PdfPageLabelJs>,
    pub attachments: Vec<PdfAttachmentJs>,
    pub pages: Vec<StructuredPageJs>,
}

/// A page's regions for text extraction: (page_index_0based, bboxes).
#[napi(object)]
pub struct PageRegions {
    pub page: u32,
    /// Each bbox is [x1, y1, x2, y2] in PDF points, top-left origin.
    pub regions: Vec<Vec<f64>>,
}

/// Extracted text for a single region.
#[napi(object)]
pub struct RegionText {
    pub text: String,
    /// `true` when the text should not be trusted (empty, GID fonts, garbage, encoding issues).
    pub needs_ocr: bool,
    /// Machine-readable OCR reason when the cause is known.
    pub ocr_reason: Option<String>,
}

/// Extracted text for one page's regions.
#[napi(object)]
pub struct PageRegionTexts {
    pub page: u32,
    pub regions: Vec<RegionText>,
}

/// Vector-grid detection result compatible with `extractTablesWithStructure*`.
#[napi(object)]
pub struct VectorGridDetectionJs {
    pub structure_tokens: Vec<String>,
    pub cell_bboxes: Vec<Vec<f64>>,
}

/// Options for one-call native extraction with selective OCR.
#[napi(object)]
#[derive(Clone)]
pub struct OcrOptions {
    /// OCR routing behavior. Defaults to Auto.
    pub mode: Option<OcrMode>,
    /// Optional 1-indexed page selection.
    pub page_numbers: Option<Vec<u32>>,
    /// Password for an encrypted PDF.
    pub password: Option<String>,
    /// Page rasterization resolution. Defaults to 150 DPI.
    pub dpi: Option<f64>,
    /// Drop OCR spans below this inclusive 0-1 threshold.
    pub minimum_confidence: Option<f64>,
    /// Recommend hosted parsing below this inclusive 0-1 page confidence.
    pub hosted_recommendation_confidence: Option<f64>,
    /// Directory containing an offline OCR model set.
    pub model_directory: Option<String>,
    /// Disable model downloads and require a model directory or warm cache.
    pub offline: Option<bool>,
}

/// Exact OCR model identity retained in page provenance.
#[napi(object)]
pub struct OcrModelIdentity {
    pub name: String,
    pub revision: String,
}

/// Per-page OCR processing timings.
#[napi(object)]
pub struct OcrTimings {
    pub render_ms: u32,
    pub ocr_ms: u32,
    pub assembly_ms: u32,
}

/// Source, model, confidence, and fallback metadata for one page.
#[napi(object)]
pub struct OcrPageProvenance {
    /// 1-indexed page number.
    pub page_number: u32,
    pub source: PageContentSource,
    pub ocr_model: Option<OcrModelIdentity>,
    pub render_dpi: Option<f64>,
    pub ocr_confidence: Option<f64>,
    pub timings: OcrTimings,
    pub warnings: Vec<String>,
    pub hosted_recommended: bool,
}

/// Final Markdown and provenance for one page.
#[napi(object)]
pub struct OcrPageResult {
    /// 1-indexed page number.
    pub page_number: u32,
    pub markdown: String,
    pub provenance: OcrPageProvenance,
}

/// Complete native/OCR Markdown output.
#[napi(object)]
pub struct OcrPdfResult {
    pub markdown: String,
    pub pages: Vec<OcrPageResult>,
    pub page_count: u32,
    pub pages_recommended_for_ocr: Vec<u32>,
    pub pages_routed_to_ocr: Vec<u32>,
    pub pages_recommending_hosted: Vec<u32>,
    pub ocr_reasons_by_page: Vec<PageOcrReasons>,
    pub pages_with_tables: Vec<u32>,
    pub pages_with_columns: Vec<u32>,
    pub is_complex: bool,
    pub processing_time_ms: u32,
    pub render_time_ms: u32,
    pub ocr_time_ms: u32,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn convert_pdf_type(t: pdf_inspector::PdfType) -> PdfType {
    match t {
        pdf_inspector::PdfType::TextBased => PdfType::TextBased,
        pdf_inspector::PdfType::Scanned => PdfType::Scanned,
        pdf_inspector::PdfType::ImageBased => PdfType::ImageBased,
        pdf_inspector::PdfType::Mixed => PdfType::Mixed,
    }
}

fn to_napi_result(r: pdf_inspector::PdfProcessResult) -> PdfResult {
    PdfResult {
        pdf_type: convert_pdf_type(r.pdf_type),
        markdown: r.markdown,
        page_count: r.page_count,
        processing_time_ms: r.processing_time_ms as u32,
        pages_needing_ocr: r.pages_needing_ocr,
        ocr_reasons_by_page: to_napi_page_ocr_reasons(r.ocr_reasons_by_page),
        title: r.title,
        confidence: r.confidence as f64,
        is_complex_layout: r.layout.is_complex,
        pages_with_tables: r.layout.pages_with_tables,
        pages_with_columns: r.layout.pages_with_columns,
        has_encoding_issues: r.has_encoding_issues,
    }
}

fn to_napi_page_ocr_reasons(reasons: Vec<pdf_inspector::PageOcrReasons>) -> Vec<PageOcrReasons> {
    reasons
        .into_iter()
        .map(|reason| PageOcrReasons {
            page: reason.page,
            reasons: reason.reasons,
        })
        .collect()
}

fn to_core_ocr_options(options: Option<OcrOptions>) -> pdf_inspector::vision::OcrPdfOptions {
    let mut result = pdf_inspector::vision::OcrPdfOptions::auto();
    let Some(options) = options else {
        return result;
    };

    if let Some(mode) = options.mode {
        result.ocr.mode = match mode {
            OcrMode::Off => pdf_inspector::vision::OcrMode::Off,
            OcrMode::Auto => pdf_inspector::vision::OcrMode::Auto,
            OcrMode::Force => pdf_inspector::vision::OcrMode::Force,
        };
    }
    if let Some(pages) = options.page_numbers {
        result = result.page_numbers(pages);
    }
    if let Some(password) = options.password {
        result = result.password(password);
    }
    if let Some(dpi) = options.dpi {
        result.render.dpi = dpi as f32;
    }
    if let Some(minimum_confidence) = options.minimum_confidence {
        result.ocr.minimum_confidence = minimum_confidence as f32;
    }
    if let Some(confidence) = options.hosted_recommendation_confidence {
        result.hosted_recommendation_confidence = confidence as f32;
    }
    if let Some(directory) = options.model_directory {
        result.ocr.model_directory = Some(directory.into());
    }
    if options.offline.unwrap_or(false) {
        result.ocr.model_downloads = pdf_inspector::vision::ModelDownloadPolicy::Offline;
    }
    result
}

fn convert_page_content_source(
    source: pdf_inspector::vision::PageContentSource,
) -> PageContentSource {
    match source {
        pdf_inspector::vision::PageContentSource::Native => PageContentSource::Native,
        pdf_inspector::vision::PageContentSource::Ocr => PageContentSource::Ocr,
        pdf_inspector::vision::PageContentSource::Fused => PageContentSource::Fused,
        _ => PageContentSource::Native,
    }
}

fn timing_ms(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn to_napi_ocr_result(result: pdf_inspector::vision::OcrPdfResult) -> OcrPdfResult {
    OcrPdfResult {
        markdown: result.markdown,
        pages: result
            .pages
            .into_iter()
            .map(|page| {
                let provenance = page.provenance;
                OcrPageResult {
                    page_number: page.page_number,
                    markdown: page.markdown,
                    provenance: OcrPageProvenance {
                        page_number: provenance.page_number,
                        source: convert_page_content_source(provenance.source),
                        ocr_model: provenance.ocr_model.map(|model| OcrModelIdentity {
                            name: model.name,
                            revision: model.revision,
                        }),
                        render_dpi: provenance.render_dpi.map(f64::from),
                        ocr_confidence: provenance.ocr_confidence.map(f64::from),
                        timings: OcrTimings {
                            render_ms: timing_ms(provenance.timings.render_ms),
                            ocr_ms: timing_ms(provenance.timings.ocr_ms),
                            assembly_ms: timing_ms(provenance.timings.assembly_ms),
                        },
                        warnings: provenance.warnings,
                        hosted_recommended: provenance.hosted_recommended,
                    },
                }
            })
            .collect(),
        page_count: result.page_count,
        pages_recommended_for_ocr: result.pages_recommended_for_ocr,
        pages_routed_to_ocr: result.pages_routed_to_ocr,
        pages_recommending_hosted: result.pages_recommending_hosted,
        ocr_reasons_by_page: to_napi_page_ocr_reasons(result.ocr_reasons_by_page),
        pages_with_tables: result.pages_with_tables,
        pages_with_columns: result.pages_with_columns,
        is_complex: result.is_complex,
        processing_time_ms: timing_ms(result.processing_time_ms),
        render_time_ms: timing_ms(result.render_time_ms),
        ocr_time_ms: timing_ms(result.ocr_time_ms),
    }
}

fn convert_item_type(t: &pdf_inspector::types::ItemType) -> (ItemType, Option<String>) {
    match t {
        pdf_inspector::types::ItemType::Text => (ItemType::Text, None),
        pdf_inspector::types::ItemType::Image => (ItemType::Image, None),
        pdf_inspector::types::ItemType::Link(url) => (ItemType::Link, Some(url.clone())),
        pdf_inspector::types::ItemType::FormField => (ItemType::FormField, None),
    }
}

fn to_napi_color(color: Option<pdf_inspector::Rgb>) -> Option<ColorJs> {
    color.map(|c| ColorJs {
        r: c.r as f64,
        g: c.g as f64,
        b: c.b as f64,
    })
}

fn to_napi_object_ref(object: pdf_inspector::PdfObjectRef) -> PdfObjectRefJs {
    PdfObjectRefJs {
        object: object.object,
        generation: u32::from(object.generation),
    }
}

fn to_napi_source_locator(source: pdf_inspector::PdfSourceLocator) -> PdfSourceLocatorJs {
    PdfSourceLocatorJs {
        page_object: PdfObjectRefJs {
            object: source.page_object.object,
            generation: u32::from(source.page_object.generation),
        },
        container_path: source
            .container_path
            .into_iter()
            .map(|container| PdfObjectRefJs {
                object: container.object,
                generation: u32::from(container.generation),
            })
            .collect(),
        content_stream: source.content_stream.map(|stream| PdfObjectRefJs {
            object: stream.object,
            generation: u32::from(stream.generation),
        }),
        operation_index: source.operation_index,
        operand_index: source.operand_index,
        raw_bytes: Buffer::from(source.raw_bytes),
        decoded_text: source.decoded_text,
        text_matrix: source
            .text_matrix
            .map(|matrix| matrix.into_iter().map(f64::from).collect()),
        ctm: source
            .ctm
            .map(|matrix| matrix.into_iter().map(f64::from).collect()),
        font_resource: source.font_resource,
        font_size: source.font_size as f64,
        text_render_mode: source.text_render_mode,
        char_spacing: source.char_spacing as f64,
        word_spacing: source.word_spacing as f64,
        text_rise: source.text_rise as f64,
        fill_color: to_napi_color(source.fill_color),
        stroke_color: to_napi_color(source.stroke_color),
    }
}

fn to_napi_text_item(item: pdf_inspector::TextItem) -> TextItem {
    let (item_type, link_url) = convert_item_type(&item.item_type);
    TextItem {
        text: item.text,
        x: item.x as f64,
        y: item.y as f64,
        width: item.width as f64,
        height: item.height as f64,
        font: item.font,
        font_size: item.font_size as f64,
        page: item.page,
        is_bold: item.is_bold,
        is_italic: item.is_italic,
        is_underline: item.is_underline,
        is_strikeout: item.is_strikeout,
        item_type,
        link_url,
        mcid: item.mcid,
        color: to_napi_color(item.color),
        source_locators: item
            .source_locators
            .into_iter()
            .map(to_napi_source_locator)
            .collect(),
    }
}

fn to_napi_err(e: impl std::fmt::Display, ctx: &str) -> Error {
    Error::new(Status::GenericFailure, format!("{ctx}: {e}"))
}

/// Run a closure, catching any Rust panic and converting it to a NAPI error.
/// Prevents process abort from unwind panics in the native module.
fn catch_panic<F, T>(ctx: &str, f: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + panic::UnwindSafe,
{
    match panic::catch_unwind(f) {
        Ok(result) => result,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            Err(Error::new(
                Status::GenericFailure,
                format!("{ctx}: Rust panic: {msg}"),
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// Shared implementations (single body behind sync and async entry points)
// ---------------------------------------------------------------------------

fn process_pdf_impl(bytes: &[u8], pages: Option<Vec<u32>>) -> Result<PdfResult> {
    let mut opts = pdf_inspector::PdfOptions::new();
    if let Some(p) = pages {
        opts = opts.pages(p);
    }
    let result = pdf_inspector::process_pdf_mem_with_options(bytes, opts)
        .map_err(|e| to_napi_err(e, "process_pdf"))?;
    Ok(to_napi_result(result))
}

fn process_pdf_with_ocr_impl(bytes: &[u8], options: Option<OcrOptions>) -> Result<OcrPdfResult> {
    let options = to_core_ocr_options(options);
    let result = pdf_inspector::vision::process_pdf_with_ocr_mem(bytes, options)
        .map_err(|error| to_napi_err(error, "process_pdf_with_ocr"))?;
    Ok(to_napi_ocr_result(result))
}

fn classify_pdf_impl(bytes: &[u8]) -> Result<PdfClassification> {
    let result =
        pdf_inspector::classify_pdf_mem(bytes).map_err(|e| to_napi_err(e, "classify_pdf"))?;
    Ok(PdfClassification {
        pdf_type: convert_pdf_type(result.pdf_type),
        page_count: result.page_count,
        pages_needing_ocr: result.pages_needing_ocr,
        confidence: result.confidence as f64,
    })
}

// ---------------------------------------------------------------------------
// Public NAPI API
// ---------------------------------------------------------------------------

/// Process a PDF from a Buffer: detect type, extract text, and convert to Markdown.
#[napi]
pub fn process_pdf(buffer: Buffer, pages: Option<Vec<u32>>) -> Result<PdfResult> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("process_pdf", move || process_pdf_impl(&bytes, pages))
}

/// Fast detection only — no text extraction or markdown.
#[napi]
pub fn detect_pdf(buffer: Buffer) -> Result<PdfResult> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("detect_pdf", move || {
        let result =
            pdf_inspector::detect_pdf_mem(&bytes).map_err(|e| to_napi_err(e, "detect_pdf"))?;
        Ok(to_napi_result(result))
    })
}

/// Lightweight PDF classification — returns type, page count, and OCR pages.
/// Faster than detectPdf as it skips building the full PdfResult.
/// Pages in pagesNeedingOcr are 0-indexed.
#[napi]
pub fn classify_pdf(buffer: Buffer) -> Result<PdfClassification> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("classify_pdf", move || classify_pdf_impl(&bytes))
}

/// Extract plain text from a PDF Buffer.
#[napi]
pub fn extract_text(buffer: Buffer) -> Result<String> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("extract_text", move || {
        pdf_inspector::extractor::extract_text_mem(&bytes)
            .map_err(|e| to_napi_err(e, "extract_text"))
    })
}

/// Extract text with position information from a PDF Buffer.
#[napi]
pub fn extract_text_with_positions(
    buffer: Buffer,
    pages: Option<Vec<u32>>,
) -> Result<Vec<TextItem>> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("extract_text_with_positions", move || {
        let items = match pages {
            Some(p) => {
                let page_set: HashSet<u32> = p.into_iter().collect();
                pdf_inspector::extractor::extract_text_with_positions_mem_pages(
                    &bytes,
                    Some(&page_set),
                )
                .map_err(|e| to_napi_err(e, "extract_text_with_positions"))?
            }
            None => pdf_inspector::extractor::extract_text_with_positions_mem(&bytes)
                .map_err(|e| to_napi_err(e, "extract_text_with_positions"))?,
        };

        Ok(items.into_iter().map(to_napi_text_item).collect())
    })
}

/// Extract native structured evidence before Markdown flattening.
#[napi]
pub fn extract_structured_pages(
    buffer: Buffer,
    pages: Option<Vec<u32>>,
) -> Result<StructuredPagesResultJs> {
    let bytes = buffer.to_vec();
    catch_panic("extract_structured_pages", move || {
        let result = pdf_inspector::extract_structured_pages_mem(&bytes, pages.as_deref())
            .map_err(|e| to_napi_err(e, "extract_structured_pages"))?;
        Ok(StructuredPagesResultJs {
            schema_version: result.schema_version,
            capabilities: result.capabilities,
            form_fields: result
                .form_fields
                .into_iter()
                .map(|field| PdfFormFieldJs {
                    field_object: PdfObjectRefJs {
                        object: field.field_object.object,
                        generation: u32::from(field.field_object.generation),
                    },
                    name: field.name,
                    field_type: field.field_type,
                    value: field.value,
                    page: field.page,
                    x: field.x as f64,
                    y: field.y as f64,
                    width: field.width as f64,
                    height: field.height as f64,
                })
                .collect(),
            structure_elements: result
                .structure_elements
                .into_iter()
                .map(|element| PdfStructureElementJs {
                    object: PdfObjectRefJs {
                        object: element.object.object,
                        generation: u32::from(element.object.generation),
                    },
                    parent_path: element
                        .parent_path
                        .into_iter()
                        .map(|object| PdfObjectRefJs {
                            object: object.object,
                            generation: u32::from(object.generation),
                        })
                        .collect(),
                    role: element.role,
                    page_object: element.page_object.map(|object| PdfObjectRefJs {
                        object: object.object,
                        generation: u32::from(object.generation),
                    }),
                    mcids: element.mcids,
                })
                .collect(),
            metadata: result
                .metadata
                .into_iter()
                .map(|entry| PdfMetadataEntryJs {
                    object: entry.object.map(to_napi_object_ref),
                    key: entry.key,
                    value: entry.value,
                })
                .collect(),
            outlines: result
                .outlines
                .into_iter()
                .map(|outline| PdfOutlineJs {
                    object: to_napi_object_ref(outline.object),
                    parent_path: outline
                        .parent_path
                        .into_iter()
                        .map(to_napi_object_ref)
                        .collect(),
                    title: outline.title,
                    destination_object: outline.destination_object.map(to_napi_object_ref),
                })
                .collect(),
            page_labels: result
                .page_labels
                .into_iter()
                .map(|label| PdfPageLabelJs {
                    start_page_index: label.start_page_index,
                    prefix: label.prefix,
                    style: label.style,
                    start_number: label.start_number,
                })
                .collect(),
            attachments: result
                .attachments
                .into_iter()
                .map(|attachment| PdfAttachmentJs {
                    name: attachment.name,
                    file_spec_object: attachment.file_spec_object.map(to_napi_object_ref),
                    stream_object: attachment.stream_object.map(to_napi_object_ref),
                    byte_length: attachment.byte_length as f64,
                })
                .collect(),
            pages: result
                .pages
                .into_iter()
                .map(|page| StructuredPageJs {
                    page: page.page,
                    page_xref: page.page_xref,
                    page_xref_generation: u32::from(page.page_xref_generation),
                    page_box: page
                        .page_box
                        .map(|v| v.into_iter().map(f64::from).collect()),
                    media_box: page
                        .media_box
                        .map(|v| v.into_iter().map(f64::from).collect()),
                    crop_box: page
                        .crop_box
                        .map(|v| v.into_iter().map(f64::from).collect()),
                    bleed_box: page
                        .bleed_box
                        .map(|v| v.into_iter().map(f64::from).collect()),
                    trim_box: page
                        .trim_box
                        .map(|v| v.into_iter().map(f64::from).collect()),
                    art_box: page.art_box.map(|v| v.into_iter().map(f64::from).collect()),
                    rotation: page.rotation,
                    needs_ocr: page.needs_ocr,
                    ocr_reasons: page.ocr_reasons,
                    items: page.items.into_iter().map(to_napi_text_item).collect(),
                    raw_items: page.raw_items.into_iter().map(to_napi_text_item).collect(),
                    rects: page
                        .rects
                        .into_iter()
                        .map(|r| PdfRectJs {
                            x: r.x as f64,
                            y: r.y as f64,
                            width: r.width as f64,
                            height: r.height as f64,
                            fill_color: to_napi_color(r.fill_color),
                            stroke_color: to_napi_color(r.stroke_color),
                        })
                        .collect(),
                    lines: page
                        .lines
                        .into_iter()
                        .map(|l| PdfLineJs {
                            x1: l.x1 as f64,
                            y1: l.y1 as f64,
                            x2: l.x2 as f64,
                            y2: l.y2 as f64,
                        })
                        .collect(),
                    images: page
                        .images
                        .into_iter()
                        .map(|i| PdfImageJs {
                            xref: i.xref,
                            xref_generation: u32::from(i.xref_generation),
                            resource_path: i.resource_path,
                            paint_source: to_napi_source_locator(i.paint_source),
                            is_inline: i.is_inline,
                            x: i.x as f64,
                            y: i.y as f64,
                            width: i.width as f64,
                            height: i.height as f64,
                            pixel_width: i.pixel_width,
                            pixel_height: i.pixel_height,
                            byte_length: i.byte_length as f64,
                        })
                        .collect(),
                    annotations: page
                        .annotations
                        .into_iter()
                        .map(|annotation| PdfAnnotationJs {
                            object: annotation.object.map(|object| PdfObjectRefJs {
                                object: object.object,
                                generation: u32::from(object.generation),
                            }),
                            subtype: annotation.subtype,
                            x: annotation.x as f64,
                            y: annotation.y as f64,
                            width: annotation.width as f64,
                            height: annotation.height as f64,
                            contents: annotation.contents,
                            uri: annotation.uri,
                        })
                        .collect(),
                    tagged_roles: page
                        .tagged_roles
                        .into_iter()
                        .map(|(mcid, role)| TaggedRoleJs { mcid, role })
                        .collect(),
                    paragraphs: page
                        .paragraphs
                        .into_iter()
                        .map(|paragraph| StructuredParagraphJs {
                            text: paragraph.text,
                            x: paragraph.x as f64,
                            y: paragraph.y as f64,
                            width: paragraph.width as f64,
                            height: paragraph.height as f64,
                            item_indices: paragraph.item_indices,
                        })
                        .collect(),
                    tables: page
                        .tables
                        .into_iter()
                        .map(|table| StructuredTableJs {
                            basis: table.basis,
                            columns: table.columns.into_iter().map(f64::from).collect(),
                            rows: table.rows.into_iter().map(f64::from).collect(),
                            cells: table.cells,
                            item_indices: table.item_indices,
                        })
                        .collect(),
                    blocks: page
                        .blocks
                        .into_iter()
                        .map(|block| StructuredBlockJs {
                            kind: block.kind,
                            text: block.text,
                        })
                        .collect(),
                    evidence_links: page
                        .evidence_links
                        .into_iter()
                        .map(|link| PdfEvidenceLinkJs {
                            from: link.from,
                            to: link.to,
                            relation: link.relation,
                        })
                        .collect(),
                })
                .collect(),
        })
    })
}

/// One structure-tree element reference from a tagged PDF.
#[napi(object)]
pub struct StructureElementJs {
    /// 1-indexed page number (matches `TextItem.page`).
    pub page: u32,
    /// Marked Content ID from the page's content stream (matches
    /// `TextItem.mcid`).
    pub mcid: i64,
    /// Standard structure type name ("H1".."H6", "P", "Table", "TD", …).
    /// Custom tags are resolved through the document's role map; tags with
    /// no standard mapping are returned verbatim.
    pub role: String,
}

/// Extract structure-tree element references from a tagged PDF.
///
/// Parses the document's structure tree (when present) and returns one
/// entry per marked-content reference, resolved to its 1-indexed page,
/// MCID, and structure type name. Returns an empty array when the PDF is
/// not tagged.
///
/// Join `(page, mcid)` against the `page`/`mcid` fields from
/// [`extractTextWithPositions`] to attach heading levels (H1..H6) and other
/// semantic roles to extracted text.
///
/// Pass 1-indexed page numbers (matching `TextItem.page`) to restrict
/// output; omit `pages` for the whole document. Entries are sorted by
/// `(page, mcid)`.
#[napi]
pub fn extract_structure_elements(
    buffer: Buffer,
    pages: Option<Vec<u32>>,
) -> Result<Vec<StructureElementJs>> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("extract_structure_elements", move || {
        let elements = pdf_inspector::extract_structure_elements_mem(&bytes, pages.as_deref())
            .map_err(|e| to_napi_err(e, "extract_structure_elements"))?;
        Ok(elements
            .into_iter()
            .map(|e| StructureElementJs {
                page: e.page,
                mcid: e.mcid,
                role: e.role,
            })
            .collect())
    })
}

/// Extract text within bounding-box regions from a PDF.
///
/// For hybrid OCR: layout model detects regions in rendered images,
/// this extracts PDF text within those regions — skipping GPU OCR
/// for text-based pages.
///
/// Each region result includes `needsOcr` — set when the extracted text
/// is unreliable (empty, GID-encoded fonts, garbage, encoding issues).
///
/// Coordinates are PDF points with top-left origin.
#[napi]
pub fn extract_text_in_regions(
    buffer: Buffer,
    page_regions: Vec<PageRegions>,
) -> Result<Vec<PageRegionTexts>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let regions = parse_page_regions(&page_regions);

    catch_panic("extract_text_in_regions", move || {
        let results = pdf_inspector::extract_text_in_regions_mem(&bytes, &regions)
            .map_err(|e| to_napi_err(e, "extract_text_in_regions"))?;
        Ok(to_page_region_texts(results))
    })
}

/// Extract markdown tables within bounding-box regions from a PDF.
///
/// Like `extractTextInRegions` but runs table detection on items within each
/// region and returns markdown pipe-tables instead of flat text.
///
/// When table structure is detected, `text` contains a markdown pipe-table and
/// `needsOcr` is `false`. When no table is found, `text` is empty and
/// `needsOcr` is `true` so the caller can fall back to GPU OCR.
///
/// Coordinates are PDF points with top-left origin.
#[napi]
pub fn extract_tables_in_regions(
    buffer: Buffer,
    page_regions: Vec<PageRegions>,
) -> Result<Vec<PageRegionTexts>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let regions = parse_page_regions(&page_regions);

    catch_panic("extract_tables_in_regions", move || {
        let results = pdf_inspector::extract_tables_in_regions_mem(&bytes, &regions)
            .map_err(|e| to_napi_err(e, "extract_tables_in_regions"))?;
        Ok(to_page_region_texts(results))
    })
}

/// Detect a vector ruled-line / rectangle grid inside one page region.
///
/// Returns TSR-compatible structure tokens plus crop-pixel cell bboxes, or
/// `null` when the region does not contain a valid vector grid.
///
/// `pageIdx` is 0-indexed. `regionPdfPtBbox` is `[x1,y1,x2,y2]` in PDF
/// points with top-left origin. `renderDpi` is the DPI of the crop image that
/// will consume the returned cell bboxes.
#[napi]
pub fn detect_vector_grid_in_region(
    buffer: Buffer,
    page_idx: u32,
    region_pdf_pt_bbox: Vec<f64>,
    render_dpi: f64,
) -> Result<Option<VectorGridDetectionJs>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let region = if region_pdf_pt_bbox.len() == 4 {
        [
            region_pdf_pt_bbox[0] as f32,
            region_pdf_pt_bbox[1] as f32,
            region_pdf_pt_bbox[2] as f32,
            region_pdf_pt_bbox[3] as f32,
        ]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    };

    catch_panic("detect_vector_grid_in_region", move || {
        let result = pdf_inspector::detect_vector_grid_in_region_mem(
            &bytes,
            page_idx,
            region,
            render_dpi as f32,
        )
        .map_err(|e| to_napi_err(e, "detect_vector_grid_in_region"))?;

        Ok(result.map(|r| VectorGridDetectionJs {
            structure_tokens: r.structure_tokens,
            cell_bboxes: r
                .cell_bboxes
                .into_iter()
                .map(|bbox| bbox.into_iter().map(|v| v as f64).collect())
                .collect(),
        }))
    })
}

/// One cropped table region plus its raw structure-recovery output, for
/// `extractTablesWithStructure`.
///
/// `structureTokens` and `cellBboxes` are typically produced by an external
/// table-structure recognition model (e.g. SLANet on PaddleOCR) running on
/// a rendered crop of the page. pdf-inspector uses the structure to lay out
/// the cells and pulls the cell text from the native PDF — no OCR involved.
#[napi(object)]
pub struct TsrTableInputJs {
    /// 0-indexed page number where the crop was taken from.
    pub page: u32,
    /// Crop bbox on the page, `[x1, y1, x2, y2]` in PDF points with
    /// top-left origin.
    pub crop_pdf_pt_bbox: Vec<f64>,
    /// DPI the crop image was rendered at (e.g. `200.0`).
    pub render_dpi: f64,
    /// Raw structure tokens emitted by the TSR model, in document order.
    pub structure_tokens: Vec<String>,
    /// One bbox per cell (in document order). May be 4-element
    /// `[x1,y1,x2,y2]` or 8-element 4-corner polygon, in crop image-pixel
    /// space.
    pub cell_bboxes: Vec<Vec<f64>>,
}

/// Extract markdown tables using externally-supplied structure recovery.
///
/// For each input, pairs structure tokens with cell bboxes (rowspan/colspan
/// aware), converts each cell bbox from crop image-pixels into page PDF
/// points, pulls the cell's text from the native PDF, and emits a markdown
/// pipe-table.
///
/// Returns one markdown string per input, in input order.
#[napi]
pub fn extract_tables_with_structure(
    buffer: Buffer,
    inputs: Vec<TsrTableInputJs>,
) -> Result<Vec<String>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let parsed = parse_tsr_inputs(&inputs);

    catch_panic("extract_tables_with_structure", move || {
        pdf_inspector::extract_tables_with_structure_mem(&bytes, &parsed)
            .map_err(|e| to_napi_err(e, "extract_tables_with_structure"))
    })
}

/// One resolved cell from `extractTablesWithStructureCells`.
#[napi(object)]
pub struct StructuredCellJs {
    /// 0-indexed grid row.
    pub row: u32,
    /// 0-indexed grid column.
    pub col: u32,
    /// 1 for a normal cell.
    pub rowspan: u32,
    /// 1 for a normal cell.
    pub colspan: u32,
    /// `true` when the cell is a `<th>` or sits inside `<thead>`.
    pub is_header: bool,
    /// Text extracted from the native PDF for this cell (may be empty).
    pub text: String,
    /// Axis-aligned bbox `[x1, y1, x2, y2]` in page PDF-points, top-left
    /// origin. Useful for debug overlays or per-cell post-processing.
    pub page_pt_bbox: Vec<f64>,
}

/// Extract structured cells using externally-supplied structure recovery.
///
/// Lower-level sibling of [`extractTablesWithStructure`]: instead of
/// rendering markdown, returns the resolved cells (row, col, rowspan,
/// colspan, isHeader, text, pagePtBbox) so callers can drive their own
/// rendering, debug overlays, or per-cell post-processing.
///
/// Returns one `Array<StructuredCellJs>` per input, in input order.
#[napi]
pub fn extract_tables_with_structure_cells(
    buffer: Buffer,
    inputs: Vec<TsrTableInputJs>,
) -> Result<Vec<Vec<StructuredCellJs>>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let parsed = parse_tsr_inputs(&inputs);

    catch_panic("extract_tables_with_structure_cells", move || {
        let result = pdf_inspector::extract_tables_with_structure_cells_mem(&bytes, &parsed)
            .map_err(|e| to_napi_err(e, "extract_tables_with_structure_cells"))?;
        Ok(result
            .into_iter()
            .map(|cells| {
                cells
                    .into_iter()
                    .map(|c| StructuredCellJs {
                        row: c.row as u32,
                        col: c.col as u32,
                        rowspan: c.rowspan as u32,
                        colspan: c.colspan as u32,
                        is_header: c.is_header,
                        text: c.text,
                        page_pt_bbox: c.page_pt_bbox.iter().map(|v| *v as f64).collect(),
                    })
                    .collect()
            })
            .collect())
    })
}

/// One result from `extractTablesWithStructureAuto` — markdown plus a
/// diagnostic flag identifying which path produced it.
///
/// `fallbackReason` is `null` when the TSR-hybrid path produced the
/// markdown directly. When stage 1's quality check fires (the cells
/// look like a SLANet detection pathology — phantom rows or multi-row
/// content in a single cell), the auto path may expand the TSR cells
/// in-place or run the heuristic table extractor on the same region.
/// `fallbackReason` carries the diagnostic label (for example
/// `"multi_row_in_cell_expanded"` or `"phantom_empty_row"`).
#[napi(object)]
pub struct TableExtractionResultJs {
    pub markdown: String,
    pub fallback_reason: Option<String>,
}

/// Auto-fallback variant of [`extractTablesWithStructure`].
///
/// Runs the TSR-hybrid path, checks the resulting cells for known
/// SLANet detection pathologies, expands multi-row cells in-place when
/// possible, and otherwise falls back to the heuristic
/// `extractTablesInRegions` for inputs where the TSR path looks
/// compromised.
///
/// On clean inputs this returns identical markdown to
/// `extractTablesWithStructure`; on flagged inputs `fallbackReason` is
/// set to the recovery path that produced the result.
#[napi]
pub fn extract_tables_with_structure_auto(
    buffer: Buffer,
    inputs: Vec<TsrTableInputJs>,
) -> Result<Vec<TableExtractionResultJs>> {
    let bytes: Vec<u8> = buffer.to_vec();
    let parsed = parse_tsr_inputs(&inputs);

    catch_panic("extract_tables_with_structure_auto", move || {
        let result = pdf_inspector::extract_tables_with_structure_auto_mem(&bytes, &parsed)
            .map_err(|e| to_napi_err(e, "extract_tables_with_structure_auto"))?;
        Ok(result
            .into_iter()
            .map(|r| TableExtractionResultJs {
                markdown: r.markdown,
                fallback_reason: r.fallback_reason,
            })
            .collect())
    })
}

fn parse_tsr_inputs(inputs: &[TsrTableInputJs]) -> Vec<pdf_inspector::TsrTableInput> {
    inputs
        .iter()
        .map(|i| {
            let crop = if i.crop_pdf_pt_bbox.len() == 4 {
                [
                    i.crop_pdf_pt_bbox[0] as f32,
                    i.crop_pdf_pt_bbox[1] as f32,
                    i.crop_pdf_pt_bbox[2] as f32,
                    i.crop_pdf_pt_bbox[3] as f32,
                ]
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };
            let cell_bboxes: Vec<Vec<f32>> = i
                .cell_bboxes
                .iter()
                .map(|bb| bb.iter().map(|v| *v as f32).collect())
                .collect();
            pdf_inspector::TsrTableInput {
                page: i.page,
                crop_pdf_pt_bbox: crop,
                render_dpi: i.render_dpi as f32,
                structure_tokens: i.structure_tokens.clone(),
                cell_bboxes,
            }
        })
        .collect()
}

/// Per-page markdown extraction result.
#[napi(object)]
pub struct PageMarkdownResult {
    /// 0-indexed page number.
    pub page: u32,
    /// Formatted markdown for this page.
    pub markdown: String,
    /// `true` when text on this page is unreliable.
    pub needs_ocr: bool,
    /// Machine-readable OCR reason when the cause is known.
    pub ocr_reason: Option<String>,
}

/// Combined per-page markdown extraction and layout classification result.
#[napi(object)]
pub struct PagesExtractionResult {
    /// Per-page markdown results.
    pub pages: Vec<PageMarkdownResult>,
    /// 1-indexed pages where tables were detected.
    pub pages_with_tables: Vec<u32>,
    /// 1-indexed pages where multi-column layout was detected.
    pub pages_with_columns: Vec<u32>,
    /// 1-indexed pages that need OCR (scanned/image-based).
    pub pages_needing_ocr: Vec<u32>,
    /// Machine-readable OCR reasons by 1-indexed page.
    pub ocr_reasons_by_page: Vec<PageOcrReasons>,
    /// True if any page has tables or columns.
    pub is_complex: bool,
}

/// Extract formatted markdown for pages of a PDF, with layout classification
/// metadata.
///
/// Returns per-page markdown and classification data (tables, columns,
/// OCR needs) from a single parse. Font statistics are computed from the
/// full document so header detection is consistent across pages.
///
/// Omit `pages` (or pass `undefined`) to return every page in document
/// order. Pass an array of 0-indexed page numbers to restrict output to
/// those pages, in caller-supplied order.
#[napi]
pub fn extract_pages_markdown(
    buffer: Buffer,
    pages: Option<Vec<u32>>,
) -> Result<PagesExtractionResult> {
    let bytes: Vec<u8> = buffer.to_vec();
    catch_panic("extract_pages_markdown", move || {
        extract_pages_markdown_impl(&bytes, pages.as_deref())
    })
}

fn extract_pages_markdown_impl(
    bytes: &[u8],
    pages: Option<&[u32]>,
) -> Result<PagesExtractionResult> {
    let result = pdf_inspector::extract_pages_markdown_mem(bytes, pages)
        .map_err(|e| to_napi_err(e, "extract_pages_markdown"))?;
    Ok(PagesExtractionResult {
        pages: result
            .pages
            .into_iter()
            .map(|r| PageMarkdownResult {
                page: r.page,
                markdown: r.markdown,
                needs_ocr: r.needs_ocr,
                ocr_reason: r.ocr_reason,
            })
            .collect(),
        pages_with_tables: result.pages_with_tables,
        pages_with_columns: result.pages_with_columns,
        pages_needing_ocr: result.pages_needing_ocr,
        ocr_reasons_by_page: to_napi_page_ocr_reasons(result.ocr_reasons_by_page),
        is_complex: result.is_complex,
    })
}

fn parse_page_regions(page_regions: &[PageRegions]) -> Vec<(u32, Vec<[f32; 4]>)> {
    page_regions
        .iter()
        .map(|pr| {
            let bboxes: Vec<[f32; 4]> = pr
                .regions
                .iter()
                .map(|r| {
                    if r.len() != 4 {
                        [0.0, 0.0, 0.0, 0.0]
                    } else {
                        [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]
                    }
                })
                .collect();
            (pr.page, bboxes)
        })
        .collect()
}

fn to_page_region_texts(results: Vec<pdf_inspector::PageRegionResult>) -> Vec<PageRegionTexts> {
    results
        .into_iter()
        .map(|page_result| PageRegionTexts {
            page: page_result.page,
            regions: page_result
                .regions
                .into_iter()
                .map(|r| RegionText {
                    text: r.text,
                    needs_ocr: r.needs_ocr,
                    ocr_reason: r.ocr_reason,
                })
                .collect(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Async variants (libuv thread pool via AsyncTask)
//
// The synchronous exports above parse on the calling thread, which in Node is
// the event loop. These `*Async` variants run the same shared implementations
// on the libuv thread pool and hand JavaScript a promise, so servers under
// concurrent load keep answering requests while a document parses. The sync
// exports keep their names, signatures, and behaviour.
//
// Each factory copies the input Buffer to an owned `Vec<u8>` on the calling
// (JS) thread — deliberately. JS execution is single-threaded, so no JS code
// can mutate the buffer while the synchronous part of the call copies it.
// Holding the napi `Buffer` and reading it from the worker instead would be
// zero-copy, but a caller mutating the buffer before the promise settles
// would then race the worker's reads — undefined behavior, not a recoverable
// error (a known napi-rs soundness hazard with cross-thread Buffer access).
// The copy is a one-time memcpy, negligible next to the parse it unblocks.
// ---------------------------------------------------------------------------

pub struct ProcessPdfTask {
    bytes: Vec<u8>,
    pages: Option<Vec<u32>>,
}

impl Task for ProcessPdfTask {
    type Output = PdfResult;
    type JsValue = PdfResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let bytes = std::mem::take(&mut self.bytes);
        let pages = self.pages.take();
        // AssertUnwindSafe: `bytes`/`pages` are moved into the closure and
        // dropped on unwind — no shared state can be observed broken.
        catch_panic(
            "process_pdf",
            panic::AssertUnwindSafe(move || process_pdf_impl(&bytes, pages)),
        )
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// Async variant of [`processPdf`]: same result, but the parse runs on the
/// libuv thread pool instead of the event loop and the call returns a
/// promise. The buffer is copied before the call returns, so it may be
/// reused or mutated immediately.
// ts_return_type is required: napi-rs emits `Promise<unknown>` for
// `AsyncTask<T>` returns without it.
#[napi(ts_return_type = "Promise<PdfResult>")]
pub fn process_pdf_async(buffer: Buffer, pages: Option<Vec<u32>>) -> AsyncTask<ProcessPdfTask> {
    AsyncTask::new(ProcessPdfTask {
        bytes: buffer.to_vec(),
        pages,
    })
}

pub struct ProcessPdfWithOcrTask {
    bytes: Vec<u8>,
    options: Option<OcrOptions>,
}

impl Task for ProcessPdfWithOcrTask {
    type Output = OcrPdfResult;
    type JsValue = OcrPdfResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let bytes = std::mem::take(&mut self.bytes);
        let options = self.options.take();
        catch_panic(
            "process_pdf_with_ocr",
            panic::AssertUnwindSafe(move || process_pdf_with_ocr_impl(&bytes, options)),
        )
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// Process a PDF with selective OCR on the libuv thread pool.
///
/// OCR defaults to Auto, which only loads PDFium, ONNX Runtime, and the OCR
/// model if native extraction routes at least one page. The input buffer is
/// copied before the promise is returned and is safe to reuse immediately.
#[napi(ts_return_type = "Promise<OcrPdfResult>")]
pub fn process_pdf_with_ocr(
    buffer: Buffer,
    options: Option<OcrOptions>,
) -> AsyncTask<ProcessPdfWithOcrTask> {
    AsyncTask::new(ProcessPdfWithOcrTask {
        bytes: buffer.to_vec(),
        options,
    })
}

pub struct ClassifyPdfTask {
    bytes: Vec<u8>,
}

impl Task for ClassifyPdfTask {
    type Output = PdfClassification;
    type JsValue = PdfClassification;

    fn compute(&mut self) -> Result<Self::Output> {
        let bytes = std::mem::take(&mut self.bytes);
        catch_panic(
            "classify_pdf",
            panic::AssertUnwindSafe(move || classify_pdf_impl(&bytes)),
        )
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// Async variant of [`classifyPdf`]: same result, but the classification runs
/// on the libuv thread pool instead of the event loop and the call returns a
/// promise. The buffer is copied before the call returns, so it may be
/// reused or mutated immediately.
#[napi(ts_return_type = "Promise<PdfClassification>")]
pub fn classify_pdf_async(buffer: Buffer) -> AsyncTask<ClassifyPdfTask> {
    AsyncTask::new(ClassifyPdfTask {
        bytes: buffer.to_vec(),
    })
}

pub struct ExtractPagesMarkdownTask {
    bytes: Vec<u8>,
    pages: Option<Vec<u32>>,
}

impl Task for ExtractPagesMarkdownTask {
    type Output = PagesExtractionResult;
    type JsValue = PagesExtractionResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let bytes = std::mem::take(&mut self.bytes);
        let pages = self.pages.take();
        catch_panic(
            "extract_pages_markdown",
            panic::AssertUnwindSafe(move || extract_pages_markdown_impl(&bytes, pages.as_deref())),
        )
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

/// Async variant of [`extractPagesMarkdown`]: same result, but the extraction
/// runs on the libuv thread pool instead of the event loop and the call
/// returns a promise. The buffer is copied before the call returns, so it
/// may be reused or mutated immediately.
#[napi(ts_return_type = "Promise<PagesExtractionResult>")]
pub fn extract_pages_markdown_async(
    buffer: Buffer,
    pages: Option<Vec<u32>>,
) -> AsyncTask<ExtractPagesMarkdownTask> {
    AsyncTask::new(ExtractPagesMarkdownTask {
        bytes: buffer.to_vec(),
        pages,
    })
}
