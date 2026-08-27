// Structured-pages parity for the nodejs-target WebAssembly package.
//
// The golden in `goldens/structured-pages.json` was produced by the native
// Node binding (`napi/index.js`) with `extractStructuredPages`. The wasm
// package must return the same thing, field for field, for the same bytes.
//
// Regenerate the golden only when the native output is meant to change:
//   node -e "const n=require('./napi'),f=require('fs');const out={};
//     for (const name of ['forecast_table_chart.pdf','firecrawl_docs_tagged.pdf','hebrew_logical_order.pdf'])
//       out[name]={whole:n.extractStructuredPages(f.readFileSync('tests/fixtures/'+name))};
//     out['firecrawl_docs_tagged.pdf'].firstPageOnly=
//       n.extractStructuredPages(f.readFileSync('tests/fixtures/firecrawl_docs_tagged.pdf'),[1]);
//     f.writeFileSync('wasm/goldens/structured-pages.json', JSON.stringify(out,null,1))"
//
// Build first: wasm-pack build . --release --target nodejs --out-dir pkg-node --out-name pdf_inspector_wasm
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { test } from 'node:test'

const require = createRequire(import.meta.url)
const wasm = require('./pkg-node/pdf_inspector_wasm.js')

const fixture = (name) => readFileSync(fileURLToPath(new URL(`../tests/fixtures/${name}`, import.meta.url)))
const golden = JSON.parse(
  readFileSync(fileURLToPath(new URL('./goldens/structured-pages.json', import.meta.url)), 'utf8')
)

/** JSON has no `undefined`, and serde omits what napi leaves undefined. Drop
 *  absent fields on both sides so what is compared is what a caller can see. */
const normalise = (value) => {
  if (value === null || value === undefined) return null
  if (Array.isArray(value)) return value.map(normalise)
  if (typeof value !== 'object') return value
  const out = {}
  for (const key of Object.keys(value).sort()) {
    if (value[key] === undefined) continue
    out[key] = normalise(value[key])
  }
  return out
}

for (const name of Object.keys(golden)) {
  test(`extractStructuredPages matches the native golden: ${name}`, () => {
    assert.deepStrictEqual(
      normalise(wasm.extractStructuredPages(fixture(name))),
      normalise(golden[name].whole)
    )
  })
}

// Restricting to a page changes what is extracted, not only what is returned:
// the native binding reports fewer items for a single page than for that page
// inside a whole-document parse. The golden pins that behaviour too.
test('extractStructuredPages restricts output the way the native binding does', () => {
  const name = 'firecrawl_docs_tagged.pdf'
  assert.ok(golden[name].whole.pages.length > 1)
  assert.deepStrictEqual(
    normalise(wasm.extractStructuredPages(fixture(name), [1])),
    normalise(golden[name].firstPageOnly)
  )
})

test('extractStructuredPages refuses an encrypted PDF the way the native binding does', () => {
  assert.throws(
    () => wasm.extractStructuredPages(fixture('encrypted-secret123.pdf')),
    /^Error: extract_structured_pages: PDF is encrypted$/
  )
})
