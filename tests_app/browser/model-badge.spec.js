const {test: base, expect} = require('@playwright/test');

// The settings that a test changes are put back, as in the other browser specs.
const test = base.extend({
  restorePreferences: [async ({request}, use) => {
    const saved = (await (await request.get('/api/settings')).json()).preferences;
    const html = await (await request.get('/')).text();
    const token = html.match(/name="distill-token" content="([^"]+)"/)[1];
    try { await use(); }
    finally {
      const response = await request.put('/api/settings', {data: saved, headers: {'x-distill': token}});
      expect(response.ok()).toBeTruthy();
    }
  }, {auto: true}],
});

const catalog = {
  codex: {
    default: 'gpt-6.1-terra',
    options: [
      {id: 'gpt-6.3-astra', name: 'GPT-6.3 Astra', class: 'Astra'},
      {id: 'gpt-6.2-sol', name: 'GPT-6.2 Sol', class: 'Sol'},
      {id: 'gpt-6.1-terra', name: 'GPT-6.1 Terra', class: 'Terra'},
    ],
  },
  claude_code: {
    default: 'sonnet',
    options: [
      {id: 'sonnet', name: 'Sonnet', class: 'Sonnet'},
      {id: 'opus', name: 'Opus', class: 'Opus'},
      {id: 'fable', name: 'Fable', class: 'Fable'},
      {id: 'haiku', name: 'Haiku', class: 'Haiku'},
    ],
  },
};

test('the engine lists the Claude classes and a Codex list', async ({request}) => {
  const models = await (await request.get('/api/models')).json();
  expect(models.claude_code.options.map(option => option.id)).toEqual(['sonnet', 'opus', 'fable', 'haiku']);
  expect(models.claude_code.default).toBe('sonnet');
  expect(Array.isArray(models.codex.options)).toBeTruthy();
  expect(typeof models.codex.default).toBe('string');
});

test('each subscription card shows its model and switches to another class', async ({page, request}) => {
  await page.route('**/api/models', route => route.fulfill({json: catalog}));
  await page.goto('/#settings/ai');
  const codex = page.locator('#codex-model-pick');
  const claude = page.locator('#claude-model-pick');
  await expect(claude).toHaveValue('sonnet');
  await expect(claude.locator('option:checked')).toHaveText('Sonnet · default');
  await expect(codex.locator('option')).toHaveText(['Astra', 'Sol', 'Terra · default', 'Other model…']);
  await expect(page.locator('#settings-form')).toBeHidden();

  await claude.selectOption('opus');
  await expect(page.locator('#claude-code-model')).toHaveValue('opus');
  await expect(page.locator('#settings-form')).toBeVisible();
  await codex.selectOption('gpt-6.3-astra');
  await expect(page.locator('#codex-model')).toHaveValue('gpt-6.3-astra');
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#notice')).toContainText('Preferences saved');
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  expect(saved).toMatchObject({claude_code_model: 'opus', codex_model: 'gpt-6.3-astra'});

  await page.reload();
  await expect(claude).toHaveValue('opus');
  await expect(codex).toHaveValue('gpt-6.3-astra');
  await claude.selectOption('sonnet');
  await expect(page.locator('#claude-code-model')).toHaveValue('');
});

test('Other model shows a name field, and the typed name is the one chosen', async ({page}) => {
  await page.route('**/api/models', route => route.fulfill({json: catalog}));
  await page.goto('/#settings/ai');
  await expect(page.locator('#claude-status')).not.toHaveText('Checking');
  await expect(page.locator('#claude-code-model')).toBeHidden();
  await page.locator('#claude-model-pick').selectOption({label: 'Other model…'});
  await page.locator('#claude-code-model').fill('claude-sonnet-5-5');
  await expect(page.locator('#claude-model-pick option:checked')).toHaveText('claude-sonnet-5-5');
  await expect(page.locator('#settings-form')).toBeVisible();
  await page.locator('#claude-model-pick').selectOption('opus');
  await expect(page.locator('#claude-code-model')).toBeHidden();
  await page.goto('/#settings/defaults');
  await expect(page.locator('#settings-defaults input[type="text"], #settings-defaults input:not([type])')).toHaveCount(0);
});

test('each subscription card keeps its reasoning level', async ({page, request}) => {
  await page.route('**/api/models', route => route.fulfill({json: catalog}));
  await page.goto('/#settings/ai');
  await expect(page.locator('#claude-status')).not.toHaveText('Checking');
  const codex = page.locator('#codex-effort-pick');
  const claude = page.locator('#claude-effort-pick');
  await expect(codex).toHaveValue('');
  await expect(claude.locator('option:checked')).toHaveText('Effort: Low · default');
  // The model and the effort of a card stand on one row, on the same line in both cards. All four are read at once,
  // so that the section's entrance does not move the page between two readings.
  const tops = await page.evaluate(() => ['codex-model', 'codex-effort', 'claude-model', 'claude-effort']
    .map(name => document.getElementById(`${name}-pick`).getBoundingClientRect().top));
  expect(Math.max(...tops) - Math.min(...tops)).toBeLessThan(2);
  await codex.selectOption('high');
  await claude.selectOption('medium');
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#settings-form')).toBeHidden();
  await page.reload();
  await expect(codex).toHaveValue('high');
  await expect(claude).toHaveValue('medium');
  await codex.selectOption('');
  await claude.selectOption('');
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#settings-form')).toBeHidden();
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  expect(saved).toMatchObject({codex_reasoning: '', claude_code_reasoning: ''});
});

test('a change made before the saved settings arrive stays, and can be saved', async ({page, request}) => {
  const before = (await (await request.get('/api/settings')).json()).preferences;
  const language = before.language === 'vi' ? 'en' : 'vi';
  let answer;
  const held = new Promise(resolve => { answer = resolve; });
  await page.route('**/api/models', route => route.fulfill({json: catalog}));
  await page.route('**/api/settings', async route => { if (route.request().method() === 'GET') await held; await route.continue(); });
  await page.goto('/#settings/ai');
  await page.locator('#claude-model-pick').selectOption('opus');
  await page.goto('/#settings/defaults');
  await page.locator('#settings-language').selectOption(language);
  await page.locator('#allow-paid').setChecked(!before.allow_paid_llm);
  await expect(page.locator('#claude-status')).toHaveText('Checking');
  answer();

  // The first answer fills every other control, and the save bar shows that the change is not saved yet.
  await expect(page.locator('#claude-status')).not.toHaveText('Checking');
  await expect(page.locator('#claude-code-model')).toHaveValue('opus');
  await expect(page.locator('#claude-model-pick')).toHaveValue('opus');
  await expect(page.locator('#settings-language')).toHaveValue(language);
  await expect(page.locator('#allow-paid')).toBeChecked({checked: !before.allow_paid_llm});
  await expect(page.locator('#settings-level')).toHaveValue(before.knowledge_level);
  await expect(page.locator('#settings-form')).toBeVisible();
  await page.getByRole('button', {name: 'Save preferences', exact: true}).click();
  await expect(page.locator('#notice')).toContainText('Preferences saved');
  const saved = (await (await request.get('/api/settings')).json()).preferences;
  expect(saved).toMatchObject({claude_code_model: 'opus', language, allow_paid_llm: !before.allow_paid_llm, knowledge_level: before.knowledge_level});
});
