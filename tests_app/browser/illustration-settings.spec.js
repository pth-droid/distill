const {test, expect} = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');

// Task I3 of change ai-illustrations: the Settings section "AI illustrations" (named "Illustration Image" since task A of local-sources-r2). The style choice (the illustration, and the
// realistic picture shown as not available with its reason), the service choice (off, or Claude Code when it is set up;
// Codex is not listed), and one plain sentence that the text of a slide goes to the service. The words of this section are
// English whatever the language of the Settings (owner, 2026-12-11 and 2026-12-12: like the other tabs of Settings), and none
// of them is a file-format word. Set I3_SHOTS to a folder to keep a screenshot of each case.
const SHOTS = process.env.I3_SHOTS || '';
async function shoot(page, name) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, {recursive: true});
  await page.screenshot({path: path.join(SHOTS, `${name}.png`)});
}

// The Vietnamese Settings show the same English words (a Vietnamese letter anywhere in the section is a fault).
const VIETNAMESE = /[ạảãàáâậầấẩẫăặằắẳẵẹẻẽèéêệềếểễịỉĩìíọỏõòóôộồốổỗơợờớởỡụủũùúưựừứửữỵỷỹỳýđ]/i;
const WORDS = {
  vi: {
    title: 'Illustration Image', style: 'Illustration', hint: 'Flat shapes in the colours of the lesson. Uses your subscription at no extra cost.',
    realistic: 'Realistic picture', reason: 'Needs an image service; none is set up.', off: 'Off (default)',
    leaves: /The text of a slide goes to the service you choose here/,
  },
  en: {
    title: 'Illustration Image', style: 'Illustration', hint: 'Flat shapes in the colours of the lesson. Uses your subscription at no extra cost.',
    realistic: 'Realistic picture', reason: 'Needs an image service; none is set up.', off: 'Off (default)',
    leaves: /The text of a slide goes to the service you choose here/,
  },
};

async function put(page, body) {
  const token = await page.evaluate(() => document.querySelector('meta[name="distill-token"]').content);
  const response = await page.request.put('/api/settings', {headers: {'x-distill': token, 'content-type': 'application/json'}, data: body});
  expect(response.ok(), await response.text()).toBe(true);
}
const saved = async page => (await (await page.request.get('/api/settings')).json()).preferences;

async function open(page) {
  await page.goto('/#settings/illustrations');
  // Only the hash changes from the page that was open before: load the settings again, so that they are the saved ones.
  await page.reload();
  await expect(page.locator('#storage-details')).not.toBeEmpty();
  await expect(page.locator('#settings-illustrations')).toBeVisible();
}

for (const language of ['vi', 'en']) {
  test(`settings ${language}: the illustration section offers the style, the service and one sentence about the text`, async ({page}) => {
    const words = WORDS[language];
    await page.goto('/');
    await put(page, {language});
    try {
      await page.setViewportSize({width: 1280, height: 900});
      await open(page);
      const section = page.locator('#settings-illustrations');
      await expect(section.getByRole('heading', {name: words.title, level: 2})).toBeVisible();
      await expect(page.locator('.settings-nav a[data-section="illustrations"]')).toHaveText(/Illustration Image$/);
      expect(await section.innerText(), 'no Vietnamese word in the section').not.toMatch(VIETNAMESE);
      expect(await section.locator('#settings-illustration-provider option').allTextContents(), 'no Vietnamese word in the list').not.toContain('Tắt (mặc định)');
      // The style: the illustration is chosen; the realistic picture is shown, cannot be chosen, and says why.
      const style = section.getByRole('radio', {name: new RegExp(`^${words.style}`)});
      await expect(style).toBeChecked();
      await expect(section.getByText(words.hint, {exact: true})).toBeVisible();
      const realistic = section.locator('input[value="realistic"]');
      await expect(realistic).toBeDisabled();
      await expect(realistic).not.toBeChecked();
      await expect(section.locator('label').filter({has: page.locator('input[value="realistic"]')})).toContainText(words.realistic);
      await expect(section.getByText(words.reason, {exact: true})).toBeVisible();
      await expect(realistic).toHaveAttribute('aria-describedby', 'settings-realistic-reason');
      // The service: off, Claude Code (SVG only) and Codex (change local-sources-r2, part B); no connection is saved here.
      const service = page.locator('#settings-illustration-provider');
      const options = await service.locator('option').allTextContents();
      expect(options[0]).toBe(words.off);
      // No connection is saved: after the two tools come the hint rows of Gemini and OpenAI compatible (owner, 2026-12-12).
      expect(options.length).toBe(5);
      expect(options[1]).toMatch(/^Claude/);
      expect(options[2]).toMatch(/^Codex/);
      expect(options.slice(3)).toEqual(['Gemini – add a connection in Services API Key', 'OpenAI compatible – add a connection in Services API Key']);
      await expect(service).toHaveValue('off');
      await expect(page.locator('#settings-illustration-leave')).toHaveText(words.leaves);
      // No file-format word anywhere in the section, except the two phrases that the owner approved for Claude (part B of
      // local-sources-r2): "(SVG only)" in the list and "Claude makes drawings (SVG) only." as the reason of the style.
      const allowed = (await section.innerText()).replace(/\(SVG only\)/g, '').replace(/Claude makes drawings \(SVG\) only\./g, '');
      expect(allowed).not.toMatch(/svg|vector|raster/i);
      await shoot(page, `settings-section-${language}`);

      // Choosing the service shows the save bar; saving keeps the choice, and Off puts it back.
      await service.selectOption('claude_code');
      await expect(page.locator('#settings-form')).toBeVisible();
      await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
      await expect(page.locator('#settings-form')).toBeHidden();
      expect((await saved(page)).illustration_provider).toBe('claude_code');
      await page.reload();
      await expect(page.locator('#settings-illustration-provider')).toHaveValue('claude_code');
      await shoot(page, `settings-section-${language}-on`);
      await page.locator('#settings-illustration-provider').selectOption('off');
      await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
      await expect(page.locator('#settings-form')).toBeHidden();
      expect((await saved(page)).illustration_provider).toBe('off');
    } finally {
      await put(page, {language: 'vi', illustration_provider: 'off'});
    }
  });
}

test('settings: a library that never touched the illustration choice stores nothing new when another setting is saved', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await open(page);
  await page.goto('/#settings/defaults');
  await expect(page.locator('#storage-details')).not.toBeEmpty();
  const level = await page.locator('#settings-level').inputValue();
  const sent = [];
  page.on('request', request => { if (request.method() === 'PUT' && request.url().endsWith('/api/settings')) sent.push(request.postDataJSON()); });
  await page.locator('#settings-level').selectOption(level === 'advanced' ? 'beginner' : 'advanced');
  await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
  await expect(page.locator('#settings-form')).toBeHidden();
  expect(sent).toHaveLength(1);
  expect(Object.keys(sent[0]).filter(key => key.startsWith('illustration_'))).toEqual([]);
  expect(Object.keys(await saved(page)).filter(key => key.startsWith('illustration_'))).toEqual(Object.keys(before).filter(key => key.startsWith('illustration_')));
  await page.locator('#settings-level').selectOption(level);
  await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
  await expect(page.locator('#settings-form')).toBeHidden();
});
