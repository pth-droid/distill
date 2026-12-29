// Change local-sources-r2 (T3): written documents in the drop zone and the picker. The page reads the engine's one
// format list (GET /api/formats); the reading itself is tested in the engine (PDF, Word, web page, Markdown).
const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const made = [];
test.afterAll(() => { for (const folder of made) fs.rmSync(folder, {recursive: true, force: true}); });
function scratchFile(name, content) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'distill-pw-docs-'));
  made.push(folder);
  const file = path.join(folder, name);
  fs.writeFileSync(file, content);
  return file;
}
const secret = page => page.evaluate(() => document.querySelector('meta[name="distill-token"]').content);
async function testRoute(page, route, body) {
  const token = await secret(page);
  return page.evaluate(async ([route, body, token]) => (await fetch(route, {method: 'POST', headers: {'x-distill': token, 'Content-Type': 'application/json'}, body: JSON.stringify(body)})).json(), [route, body, token]);
}
async function fileTab(page) {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await expect(page.locator('#drop-zone')).toBeVisible();
}
async function desktopPage(page) {
  await page.addInitScript(() => { window.distillDesktop = true; });
  await fileTab(page);
}
const MARKDOWN = '# Cà phê\n\nNhiệt bắt đầu quá trình rang.\n\nMàu sắc thay đổi sau đó.\n';
const PAGE = '<html><body><main><h1>Cà phê</h1><p>Nhiệt bắt đầu quá trình rang.</p></main></body></html>';

test('AC-D8: the third column and the file field show the document kinds of the format list', async ({page}) => {
  await fileTab(page);
  const list = await page.evaluate(() => fetch('/api/formats').then(response => response.json()));
  const documents = list.formats.filter(item => item.column === 'document').map(item => item.ext);
  for (const ext of ['.txt', '.srt', '.vtt', '.json', '.pdf', '.docx', '.html', '.htm', '.md']) expect(documents).toContain(ext);
  await expect(page.locator('.drop-column[data-column="document"] .drop-kinds')).toHaveText(documents.filter(ext => ext !== '.htm').join(' '));
  await expect(page.locator('.drop-column[data-column="document"] .drop-column-name')).toHaveText('Documents');
  const accept = await page.locator('#source-file').getAttribute('accept');
  for (const ext of ['.pdf', '.docx', '.html', '.htm', '.md']) expect(accept.split(',')).toContain(ext);
  // The words at the foot of the zone name the limits of documents too.
  await expect(page.locator('#drop-zone-kinds')).toContainText('1 GB');
  await expect(page.locator('#drop-zone-kinds')).toContainText('20 MB');
});

test('AC-D8: a document is chosen in an ordinary browser, shown as a document, and uploaded to the transcript route', async ({page}) => {
  await fileTab(page);
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST') sent.push(request.url()); });
  await page.locator('#source-file').setInputFiles({name: 'ghi chú.md', mimeType: 'text/markdown', buffer: Buffer.from(MARKDOWN)});
  await expect(page.locator('#chosen-name')).toHaveText('ghi chú.md');
  await expect(page.locator('#chosen-facts')).toContainText('Document');
  // A document has no recording type and no YouTube link to attach; its help line says what is read.
  await expect(page.locator('#recording-row')).toBeHidden();
  await expect(page.locator('#import-url-row')).toBeHidden();
  await expect(page.locator('#import-help')).toContainText('PDF');
  await expect(page.locator('#import-help')).toContainText('20 MB');
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(sent.some(url => url.endsWith('/api/import'))).toBe(true);
  expect(sent.some(url => url.endsWith('/api/audio-import'))).toBe(false);
});

test('AC-D8 (window): a click opens the engine picker; a chosen web page is read in place through its handle', async ({page}) => {
  await desktopPage(page);
  await expect(page.locator('#drop-zone-kinds')).toContainText('300 MB');
  await testRoute(page, '/api/_test/next-pick', {path: scratchFile('trang web.html', PAGE)});
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST') sent.push(request.url()); });
  await page.locator('#drop-zone').click();
  await expect(page.locator('#chosen-name')).toHaveText('trang web.html');
  await expect(page.locator('#chosen-facts')).toContainText('Document');
  await expect(page.locator('#recording-row')).toBeHidden();
  await expect(page.locator('#import-url-row')).toBeHidden();
  await page.locator('#create-button').click();
  await expect(page.locator('#view-jobs')).toBeVisible();
  expect(sent.some(url => url.endsWith('/api/local-import'))).toBe(true);
  expect(sent.some(url => url.endsWith('/api/import') || url.endsWith('/api/audio-import'))).toBe(false);
});

test('an old Word file is refused with what to do, in the browser and in the window; nothing is sent', async ({page}) => {
  await fileTab(page);
  const sent = [];
  page.on('request', request => { if (/local-import|audio-import|\/api\/import/.test(request.url())) sent.push(request.url()); });
  await page.locator('#source-file').setInputFiles({name: 'cũ.doc', mimeType: 'application/msword', buffer: Buffer.from('x')});
  await expect(page.locator('#new-error')).toHaveText('Save it as .docx and try again.');
  await expect(page.locator('#chosen-file')).toBeHidden();
  await desktopPage(page);
  const {id} = await testRoute(page, '/api/_test/local-file', {path: scratchFile('báo cáo cũ.doc', 'x')});
  await page.evaluate(id => window.distillDrop({type: 'drop', id}), id);
  await expect(page.locator('#new-error')).toHaveText('Save it as .docx and try again.');
  await expect(page.locator('#chosen-file')).toBeHidden();
  expect(sent).toEqual([]);
});

test('a document that the engine refuses shows its message and is no longer shown as chosen', async ({page}) => {
  await fileTab(page);
  await page.locator('#source-file').setInputFiles({name: 'giả.docx', mimeType: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', buffer: Buffer.from('this is not a zip file')});
  await expect(page.locator('#chosen-name')).toHaveText('giả.docx');
  await page.locator('#create-button').click();
  await expect(page.locator('#new-error')).toHaveText('This file could not be read.');
  await expect(page.locator('#chosen-file')).toBeHidden();
  await expect(page.locator('#drop-zone')).toBeVisible();
});

test('the word tables keep the same keys, and the new words are English', async ({page}) => {
  await page.goto('/');
  const keys = await page.evaluate(() => [Object.keys(LOCAL_TEXT.en).sort(), Object.keys(LOCAL_TEXT.vi).sort(), LOCAL_TEXT.en.kind_document, localText('kind_document')]);
  expect(keys[1]).toEqual(keys[0]);
  expect(keys[0]).toContain('kind_document');
  expect(keys[2]).toBe('Document');
  expect(keys[3]).toBe('Document');
});
