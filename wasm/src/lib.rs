mod allocator;

/// The allocator this module runs on. See `allocator.rs` for why the default
/// one is not good enough.
#[cfg(all(target_arch = "wasm32", not(target_feature = "atomics")))]
#[global_allocator]
static ALLOCATOR: allocator::Allocator = allocator::allocator();

use pdf_inspector::{
    LayoutComplexity, MarkdownProfile, PageOcrReasons, PdfOptions, PdfProcessResult, PdfType,
    ProcessMode,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPESCRIPT_TYPES: &str = r#"
export type PdfType = "TextBased" | "Scanned" | "ImageBased" | "Mixed";
export type MarkdownProfile = "fidelity" | "compact";

export interface ProcessOptions {
  /** Restrict extraction to these 1-indexed page numbers. */
  pages?: number[];
  /** Password for an encrypted PDF. */
  password?: string;
  /** Source-faithful output by default, or compact output for fewer tokens. */
  profile?: MarkdownProfile;
  /** Insert `<!-- Page N -->` markers between pages. */
  includePageMarkers?: boolean;
  /** Include image placeholders in Markdown output. */
  includeImages?: boolean;
}

export interface PageOcrReasons {
  /** 1-indexed page number. */
  page: number;
  reasons: string[];
}

export interface LayoutComplexity {
  isComplex: boolean;
  /** 1-indexed page numbers. */
  pagesWithTables: number[];
  /** 1-indexed page numbers. */
  pagesWithColumns: number[];
}

export interface PdfProcessResult {
  pdfType: PdfType;
  markdown?: string;
  pageCount: number;
  processingTimeMs: number;
  /** 1-indexed page numbers. */
  pagesNeedingOcr: number[];
  ocrReasonsByPage: PageOcrReasons[];
  title?: string;
  confidence: number;
  layout: LayoutComplexity;
  hasEncodingIssues: boolean;
}

export interface PdfClassification {
  pdfType: PdfType;
  pageCount: number;
  /** 0-indexed page numbers, matching the native Node.js API. */
  pagesNeedingOcr: number[];
  confidence: number;
}

export type ItemType = "Text" | "Image" | "Link" | "FormField";

/** A positioned text item extracted from a PDF. */
export interface TextItem {
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  font: string;
  fontTag: string;
  fontSize: number;
  page: number;
  isBold: boolean;
  isItalic: boolean;
  isUnderline: boolean;
  isStrikeout: boolean;
  itemType: ItemType;
  linkUrl?: string;
  mcid?: number;
}

export interface PdfRectJs {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PdfLineJs {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface TaggedRoleJs {
  mcid: number;
  role: string;
}

export interface StructuredTableJs {
  basis: string;
  columns: number[];
  rows: number[];
  cells: string[][];
  itemIndices: number[];
}

export interface StructuredParagraphJs {
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  itemIndices: number[];
}

export interface StructuredSpanJs {
  text: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strikeout: boolean;
}

export interface StructuredBlockJs {
  page: number;
  kind: string;
  text: string;
  level?: number;
  spans: StructuredSpanJs[];
}

export interface StructuredPageJs {
  page: number;
  pageBox?: number[];
  rotation: number;
  needsOcr: boolean;
  ocrReasons: string[];
  items: TextItem[];
  rawItems: TextItem[];
  rects: PdfRectJs[];
  lines: PdfLineJs[];
  taggedRoles: TaggedRoleJs[];
  paragraphs: StructuredParagraphJs[];
  tables: StructuredTableJs[];
  blocks: StructuredBlockJs[];
}

export interface StructuredPagesResultJs {
  pages: StructuredPageJs[];
}

export function processPdf(data: Uint8Array, options?: ProcessOptions): PdfProcessResult;
export function detectPdf(data: Uint8Array, options?: Pick<ProcessOptions, "password">): PdfProcessResult;
export function classifyPdf(data: Uint8Array): PdfClassification;
export function extractText(data: Uint8Array): string;
export function version(): string;
export function extractStructuredPages(data: Uint8Array, pages?: number[]): StructuredPagesResultJs;
"#;

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct WasmProcessOptions {
    pages: Option<Vec<u32>>,
    password: Option<String>,
    profile: Option<WasmMarkdownProfile>,
    include_page_markers: Option<bool>,
    include_images: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WasmMarkdownProfile {
    Fidelity,
    Compact,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmPageOcrReasons {
    page: u32,
    reasons: Vec<String>,
}

impl From<PageOcrReasons> for WasmPageOcrReasons {
    fn from(value: PageOcrReasons) -> Self {
        Self {
            page: value.page,
            reasons: value.reasons,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmLayoutComplexity {
    is_complex: bool,
    pages_with_tables: Vec<u32>,
    pages_with_columns: Vec<u32>,
}

impl From<LayoutComplexity> for WasmLayoutComplexity {
    fn from(value: LayoutComplexity) -> Self {
        Self {
            is_complex: value.is_complex,
            pages_with_tables: value.pages_with_tables,
            pages_with_columns: value.pages_with_columns,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmPdfProcessResult {
    pdf_type: &'static str,
    markdown: Option<String>,
    page_count: u32,
    processing_time_ms: f64,
    pages_needing_ocr: Vec<u32>,
    ocr_reasons_by_page: Vec<WasmPageOcrReasons>,
    title: Option<String>,
    confidence: f64,
    layout: WasmLayoutComplexity,
    has_encoding_issues: bool,
}

impl From<PdfProcessResult> for WasmPdfProcessResult {
    fn from(value: PdfProcessResult) -> Self {
        Self {
            pdf_type: pdf_type_name(value.pdf_type),
            markdown: value.markdown,
            page_count: value.page_count,
            processing_time_ms: value.processing_time_ms as f64,
            pages_needing_ocr: value.pages_needing_ocr,
            ocr_reasons_by_page: value
                .ocr_reasons_by_page
                .into_iter()
                .map(Into::into)
                .collect(),
            title: value.title,
            confidence: value.confidence as f64,
            layout: value.layout.into(),
            has_encoding_issues: value.has_encoding_issues,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmPdfClassification {
    pdf_type: &'static str,
    page_count: u32,
    pages_needing_ocr: Vec<u32>,
    confidence: f64,
}

fn pdf_type_name(pdf_type: PdfType) -> &'static str {
    match pdf_type {
        PdfType::TextBased => "TextBased",
        PdfType::Scanned => "Scanned",
        PdfType::ImageBased => "ImageBased",
        PdfType::Mixed => "Mixed",
    }
}

fn js_error(context: &str, error: impl std::fmt::Display) -> JsValue {
    js_sys::Error::new(&format!("{context}: {error}")).into()
}

fn deserialize_options(value: JsValue) -> Result<WasmProcessOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(WasmProcessOptions::default());
    }

    serde_wasm_bindgen::from_value(value).map_err(|error| js_error("invalid options", error))
}

fn build_options(value: JsValue, mode: ProcessMode) -> Result<PdfOptions, JsValue> {
    let options = deserialize_options(value)?;
    if options
        .pages
        .as_ref()
        .is_some_and(|pages| pages.contains(&0))
    {
        return Err(js_error(
            "invalid options",
            "pages are 1-indexed; page 0 is invalid",
        ));
    }

    let mut result = PdfOptions::new().mode(mode);
    if let Some(pages) = options.pages {
        result = result.pages(pages);
    }
    if let Some(password) = options.password {
        result = result.password(password);
    }
    if let Some(profile) = options.profile {
        result.markdown.profile = match profile {
            WasmMarkdownProfile::Fidelity => MarkdownProfile::Fidelity,
            WasmMarkdownProfile::Compact => MarkdownProfile::Compact,
        };
    }
    if let Some(include_page_markers) = options.include_page_markers {
        result.markdown.include_page_numbers = include_page_markers;
    }
    if let Some(include_images) = options.include_images {
        result.markdown.include_images = include_images;
    }
    Ok(result)
}

fn serialize<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(value).map_err(|error| js_error("serialize result", error))
}

fn initialize() {
    console_error_panic_hook::set_once();
}

/// Process PDF bytes entirely inside WebAssembly.
#[wasm_bindgen(js_name = processPdf, skip_typescript)]
pub fn process_pdf(data: &[u8], options: JsValue) -> Result<JsValue, JsValue> {
    initialize();
    let options = build_options(options, ProcessMode::Full)?;
    let started = js_sys::Date::now();
    let mut result = pdf_inspector::process_pdf_mem_with_options(data, options)
        .map_err(|error| js_error("process PDF", error))?;
    result.processing_time_ms = (js_sys::Date::now() - started).max(0.0) as u64;
    serialize(&WasmPdfProcessResult::from(result))
}

/// Classify PDF bytes without extracting text or producing Markdown.
#[wasm_bindgen(js_name = detectPdf, skip_typescript)]
pub fn detect_pdf(data: &[u8], options: JsValue) -> Result<JsValue, JsValue> {
    initialize();
    let options = build_options(options, ProcessMode::DetectOnly)?;
    let started = js_sys::Date::now();
    let mut result = pdf_inspector::process_pdf_mem_with_options(data, options)
        .map_err(|error| js_error("detect PDF", error))?;
    result.processing_time_ms = (js_sys::Date::now() - started).max(0.0) as u64;
    serialize(&WasmPdfProcessResult::from(result))
}

/// Return the lightweight classification shape used by the native Node API.
#[wasm_bindgen(js_name = classifyPdf, skip_typescript)]
pub fn classify_pdf(data: &[u8]) -> Result<JsValue, JsValue> {
    initialize();
    let result =
        pdf_inspector::classify_pdf_mem(data).map_err(|error| js_error("classify PDF", error))?;
    serialize(&WasmPdfClassification {
        pdf_type: pdf_type_name(result.pdf_type),
        page_count: result.page_count,
        pages_needing_ocr: result.pages_needing_ocr,
        confidence: result.confidence as f64,
    })
}

/// Extract plain text from PDF bytes without Markdown conversion.
#[wasm_bindgen(js_name = extractText, skip_typescript)]
pub fn extract_text(data: &[u8]) -> Result<String, JsValue> {
    initialize();
    let items = pdf_inspector::extractor::extract_text_with_positions_mem(data)
        .map_err(|error| js_error("extract text", error))?;
    Ok(
        pdf_inspector::extractor::group_into_lines_preserving_all_text(items)
            .into_iter()
            .map(|line| line.text())
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Return the WebAssembly package version.
#[wasm_bindgen(skip_typescript)]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// One positioned text item. Field names and the `itemType` spellings match
/// the native Node bindings exactly.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmTextItem {
    text: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    font: String,
    font_tag: String,
    font_size: f64,
    page: u32,
    is_bold: bool,
    is_italic: bool,
    is_underline: bool,
    is_strikeout: bool,
    item_type: &'static str,
    link_url: Option<String>,
    mcid: Option<i64>,
}

fn item_type_name(value: &pdf_inspector::types::ItemType) -> (&'static str, Option<String>) {
    match value {
        pdf_inspector::types::ItemType::Text => ("Text", None),
        pdf_inspector::types::ItemType::Image => ("Image", None),
        pdf_inspector::types::ItemType::Link(url) => ("Link", Some(url.clone())),
        pdf_inspector::types::ItemType::FormField => ("FormField", None),
    }
}

fn to_wasm_text_item(item: pdf_inspector::TextItem) -> WasmTextItem {
    let (item_type, link_url) = item_type_name(&item.item_type);
    WasmTextItem {
        text: item.text,
        x: item.x as f64,
        y: item.y as f64,
        width: item.width as f64,
        height: item.height as f64,
        font: item.font,
        font_tag: item.font_tag,
        font_size: item.font_size as f64,
        page: item.page,
        is_bold: item.is_bold,
        is_italic: item.is_italic,
        is_underline: item.is_underline,
        is_strikeout: item.is_strikeout,
        item_type,
        link_url,
        mcid: item.mcid,
    }
}

/// One vector rectangle on a page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmPdfRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// One vector line on a page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmPdfLine {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

/// One structure-tree role attached to a marked-content id.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmTaggedRole {
    mcid: i64,
    role: String,
}

/// One detected table.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredTable {
    basis: String,
    columns: Vec<f64>,
    rows: Vec<f64>,
    cells: Vec<Vec<String>>,
    item_indices: Vec<u32>,
}

/// One detected paragraph.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredParagraph {
    text: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    item_indices: Vec<u32>,
}

/// One styled span inside a block.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredSpan {
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

/// One rendered block: the unit Markdown is produced from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredBlock {
    page: u32,
    kind: String,
    text: String,
    level: Option<u8>,
    spans: Vec<WasmStructuredSpan>,
}

/// One page's structured layout evidence.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredPage {
    page: u32,
    page_box: Option<Vec<f64>>,
    rotation: i32,
    needs_ocr: bool,
    ocr_reasons: Vec<String>,
    items: Vec<WasmTextItem>,
    raw_items: Vec<WasmTextItem>,
    rects: Vec<WasmPdfRect>,
    lines: Vec<WasmPdfLine>,
    tagged_roles: Vec<WasmTaggedRole>,
    paragraphs: Vec<WasmStructuredParagraph>,
    tables: Vec<WasmStructuredTable>,
    blocks: Vec<WasmStructuredBlock>,
}

/// The structured layout evidence for every requested page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmStructuredPagesResult {
    pages: Vec<WasmStructuredPage>,
}

/// Extract the same structured layout evidence used to render Markdown.
///
/// The result shape is identical to the native Node binding's
/// `extractStructuredPages`, field for field.
#[wasm_bindgen(js_name = extractStructuredPages, skip_typescript)]
pub fn extract_structured_pages(data: &[u8], pages: Option<Vec<u32>>) -> Result<JsValue, JsValue> {
    initialize();
    let result = pdf_inspector::extract_structured_pages_mem(data, pages.as_deref())
        .map_err(|error| js_error("extract_structured_pages", error))?;
    serialize(&WasmStructuredPagesResult {
        pages: result
            .pages
            .into_iter()
            .map(|page| WasmStructuredPage {
                page: page.page,
                page_box: page
                    .page_box
                    .map(|values| values.into_iter().map(f64::from).collect()),
                rotation: page.rotation,
                needs_ocr: page.needs_ocr,
                ocr_reasons: page.ocr_reasons,
                items: page.items.into_iter().map(to_wasm_text_item).collect(),
                raw_items: page.raw_items.into_iter().map(to_wasm_text_item).collect(),
                rects: page
                    .rects
                    .into_iter()
                    .map(|rect| WasmPdfRect {
                        x: rect.x as f64,
                        y: rect.y as f64,
                        width: rect.width as f64,
                        height: rect.height as f64,
                    })
                    .collect(),
                lines: page
                    .lines
                    .into_iter()
                    .map(|line| WasmPdfLine {
                        x1: line.x1 as f64,
                        y1: line.y1 as f64,
                        x2: line.x2 as f64,
                        y2: line.y2 as f64,
                    })
                    .collect(),
                tagged_roles: page
                    .tagged_roles
                    .into_iter()
                    .map(|(mcid, role)| WasmTaggedRole { mcid, role })
                    .collect(),
                paragraphs: page
                    .paragraphs
                    .into_iter()
                    .map(|paragraph| WasmStructuredParagraph {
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
                    .map(|table| WasmStructuredTable {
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
                    .map(|block| WasmStructuredBlock {
                        page: block.page,
                        kind: block.kind,
                        text: block.text,
                        level: block.level,
                        spans: block
                            .spans
                            .into_iter()
                            .map(|span| WasmStructuredSpan {
                                text: span.text,
                                bold: span.bold,
                                italic: span.italic,
                                underline: span.underline,
                                strikeout: span.strikeout,
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
    })
}

#[cfg(all(test, target_arch = "wasm32"))]
mod tests {
    use super::*;
    use js_sys::Reflect;
    use wasm_bindgen_test::*;

    const TEXT_PDF: &[u8] = include_bytes!("../../tests/fixtures/thermo-freon12.pdf");
    const ENCRYPTED_PDF: &[u8] = include_bytes!("../../tests/fixtures/encrypted-secret123.pdf");

    fn synthetic_korea1_pdf() -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];

        fn add_object(pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &str) {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            pdf.extend_from_slice(body.as_bytes());
            pdf.extend_from_slice(b"\nendobj\n");
        }

        add_object(
            &mut pdf,
            &mut offsets,
            1,
            "<< /Type /Catalog /Pages 2 0 R >>",
        );
        add_object(
            &mut pdf,
            &mut offsets,
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        );
        add_object(
            &mut pdf,
            &mut offsets,
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << /Font << /F0 5 0 R >> >> /Contents 4 0 R >>",
        );

        // Adobe-Korea1 CID 1086 (0x043E) maps to U+AC00 (Korean syllable GA).
        // There is deliberately no ToUnicode stream: decoding must use the
        // embedded predefined CMap rather than lopdf's plain-text fallback.
        // Korea1 CIDs 21 and 19 map to ASCII "4" and "2". Place them near
        // the bottom edge so they look exactly like a numeric page footer.
        let content = "BT /F0 12 Tf 50 100 Td <043E> Tj 0 -60 Td <00150013> Tj ET";
        add_object(
            &mut pdf,
            &mut offsets,
            4,
            &format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content.len(),
                content
            ),
        );
        add_object(
            &mut pdf,
            &mut offsets,
            5,
            "<< /Type /Font /Subtype /Type0 /BaseFont /SyntheticKorea1 /Encoding /Identity-H /DescendantFonts [6 0 R] >>",
        );
        add_object(
            &mut pdf,
            &mut offsets,
            6,
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SyntheticKorea1 /CIDSystemInfo << /Registry (Adobe) /Ordering (Korea1) /Supplement 2 >> /FontDescriptor 7 0 R /DW 1000 >>",
        );
        add_object(
            &mut pdf,
            &mut offsets,
            7,
            "<< /Type /FontDescriptor /FontName /SyntheticKorea1 /Flags 4 /FontBBox [-100 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>",
        );

        let xref_start = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for offset in offsets.iter().skip(1) {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF",
                offsets.len(),
                xref_start
            )
            .as_bytes(),
        );
        pdf
    }

    #[wasm_bindgen_test]
    fn processes_pdf_to_markdown() {
        let result = process_pdf(TEXT_PDF, JsValue::UNDEFINED).expect("process PDF");
        let pdf_type = Reflect::get(&result, &JsValue::from_str("pdfType"))
            .expect("pdfType")
            .as_string()
            .expect("pdfType string");
        let markdown = Reflect::get(&result, &JsValue::from_str("markdown"))
            .expect("markdown")
            .as_string()
            .expect("markdown string");

        assert_eq!(pdf_type, "TextBased");
        assert!(!markdown.is_empty());
    }

    #[wasm_bindgen_test]
    fn rejects_non_pdf_bytes() {
        assert!(process_pdf(b"not a PDF", JsValue::UNDEFINED).is_err());
    }

    #[wasm_bindgen_test]
    fn classifies_and_extracts_plain_text() {
        let classification = classify_pdf(TEXT_PDF).expect("classify PDF");
        let pdf_type = Reflect::get(&classification, &JsValue::from_str("pdfType"))
            .expect("pdfType")
            .as_string()
            .expect("pdfType string");
        let text = extract_text(TEXT_PDF).expect("extract text");

        assert_eq!(pdf_type, "TextBased");
        assert!(!text.is_empty());
    }

    #[wasm_bindgen_test]
    fn extracts_cjk_and_preserves_numeric_page_footer() {
        let text = extract_text(&synthetic_korea1_pdf()).expect("extract predefined CMap text");

        assert_eq!(text, "가\n42");
    }

    #[wasm_bindgen_test]
    fn opens_encrypted_pdf_with_password() {
        assert!(process_pdf(ENCRYPTED_PDF, JsValue::UNDEFINED).is_err());

        let options = js_sys::Object::new();
        Reflect::set(
            &options,
            &JsValue::from_str("password"),
            &JsValue::from_str("secret123"),
        )
        .expect("set password");
        let result = process_pdf(ENCRYPTED_PDF, options.into()).expect("process encrypted PDF");
        let markdown = Reflect::get(&result, &JsValue::from_str("markdown"))
            .expect("markdown")
            .as_string()
            .expect("markdown string");

        assert!(!markdown.is_empty());
    }
}
