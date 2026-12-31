const {test, expect} = require('@playwright/test');
const {answer} = require('./app-dialog');

// Part B of change local-sources-r2 (B1): the services of "Illustration Image" and the styles they make. The list shows Off,
// Claude (SVG only), Codex and each saved Gemini and OpenAI-compatible connection; a tool or a key that is missing is marked
// and the service cannot be chosen. "Realistic picture" can be chosen only with a service that makes pictures; with Claude it
// says why not. Nothing here calls a service: the connections point at an address that nothing answers.

async function api(page, method, url, data) {
  return page.evaluate(async ([method, url, data]) => {
    const token = document.querySelector('meta[name="distill-token"]').content;
    const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
    let body = null;
    try { body = await response.json(); } catch { body = null; }
    return {status: response.status, ok: response.ok, body};
  }, [method, url, data]);
}
const saved = async page => (await (await page.request.get('/api/settings')).json()).preferences;

const connection = (name, protocol, extra = {}) => ({name, endpoint: 'http://127.0.0.1:9/v1', model: 'image-model', protocol, ...extra});

// A library with a connection of each kind, and the settings page of the illustrations in English.
async function withConnections(page, use) {
  await page.goto('/');
  const before = await saved(page);
  const ids = [];
  const add = async body => {
    const created = await api(page, 'POST', '/api/connections', body);
    expect(created.status, JSON.stringify(created.body)).toBe(201);
    ids.push(created.body.id);
    return created.body.id;
  };
  try {
    const found = {
      gemini: await add(connection('Gemini Test', 'gemini', {api_key: 'test-key-a', price_per_picture: 0.04})),
      images: await add(connection('Images Test', 'openai', {api_key: 'test-key-b'})),
      keyless: await add(connection('No Key Test', 'openai')),
      claude: await add(connection('Anthropic Test', 'anthropic', {api_key: 'test-key-c'})),
    };
    expect((await api(page, 'PUT', '/api/settings', {language: 'en'})).ok).toBe(true);
    await use(found);
  } finally {
    await page.goto('/');
    await api(page, 'PUT', '/api/settings', {illustration_provider: 'off', illustration_style: 'illustration', language: before.language});
    for (const id of ids) await api(page, 'DELETE', `/api/connections/${id}`);
  }
}

async function open(page) {
  await page.goto('/#settings/illustrations');
  await page.reload();
  await expect(page.locator('#storage-details')).not.toBeEmpty();
  await expect(page.locator('#settings-illustrations')).toBeVisible();
}

const optionsOf = async page => page.locator('#settings-illustration-provider option').evaluateAll(nodes => nodes.map(node => ({value: node.value, text: node.textContent, disabled: node.disabled})));

test('services: Claude (SVG only), Codex and each saved Gemini and OpenAI-compatible connection are listed, and what is missing is marked', async ({page}) => {
  await withConnections(page, async ids => {
    await open(page);
    const options = await optionsOf(page);
    const by = value => options.find(option => option.value === value);
    expect(options[0]).toMatchObject({value: 'off', text: 'Off (default)', disabled: false});
    // The two tools: found in the test build, so they can be chosen.
    expect(by('claude_code').text).toMatch(/^Claude ·.*\(SVG only\)$/);
    expect(by('codex').text).toMatch(/^Codex/);
    expect(by('claude_code').disabled || by('codex').disabled).toBe(false);
    // The saved connections that make pictures: a Gemini one by its name, an OpenAI-compatible one as such; a key that is
    // not saved is marked, and that service cannot be chosen.
    expect(by(ids.gemini)).toMatchObject({text: 'Gemini · Gemini Test · image-model', disabled: false});
    expect(by(ids.images)).toMatchObject({text: 'OpenAI compatible · Images Test · image-model', disabled: false});
    expect(by(ids.keyless)).toMatchObject({text: 'OpenAI compatible · No Key Test · image-model · key missing', disabled: true});
    // A connection of the Anthropic protocol is not a service that makes pictures.
    expect(by(ids.claude)).toBeUndefined();
    expect(options.map(option => option.value)).toEqual(['off', 'claude_code', 'codex', ids.gemini, ids.images, ids.keyless]);
    // Choosing the paid ones says that each picture is billed to the account.
    await expect(page.locator('#settings-illustration-bill')).toBeHidden();
    await page.locator('#settings-illustration-provider').selectOption(ids.gemini);
    await expect(page.locator('#settings-illustration-bill')).toBeVisible();
    await expect(page.locator('#settings-illustration-bill')).toContainText('billed to your account');
    await page.locator('#settings-illustration-provider').selectOption('codex');
    await expect(page.locator('#settings-illustration-bill')).toBeHidden();
  });
});

test('services: with Claude only "Illustration" can be chosen and "Realistic picture" says why not; Codex, Gemini and OpenAI-compatible make both', async ({page}) => {
  await withConnections(page, async ids => {
    await open(page);
    const realistic = page.locator('input[name="settings-illustration-style"][value="realistic"]');
    const illustration = page.locator('input[name="settings-illustration-style"][value="illustration"]');
    const reason = page.locator('#settings-realistic-reason');
    const service = page.locator('#settings-illustration-provider');
    const save = async () => {
      await page.locator('#settings-form').getByRole('button', {name: 'Save preferences'}).click();
      await expect(page.locator('#settings-form')).toBeHidden();
    };
    // No service chosen: the picture style needs one.
    await expect(realistic).toBeDisabled();
    await expect(reason).toHaveText('A lifelike, photo-like picture. Needs Codex, Gemini or an OpenAI-compatible service.');
    // Claude: the drawing only, with the reason in words.
    await service.selectOption('claude_code');
    await expect(realistic).toBeDisabled();
    await expect(illustration).toBeChecked();
    await expect(reason).toHaveText('A lifelike, photo-like picture. Claude cannot make one; choose Codex, Gemini or an OpenAI-compatible service.');
    // The three that make pictures: both styles can be chosen, and the choice is saved with the service.
    for (const id of ['codex', ids.gemini, ids.images]) {
      await service.selectOption(id);
      await expect(realistic, id).toBeEnabled();
      await expect(reason, id).not.toHaveText('A lifelike, photo-like picture. Claude cannot make one; choose Codex, Gemini or an OpenAI-compatible service.');
    }
    await service.selectOption(ids.gemini);
    await realistic.check();
    await save();
    expect(await saved(page)).toMatchObject({illustration_provider: ids.gemini, illustration_style: 'realistic'});
    await page.reload();
    await expect(page.locator('#settings-illustration-provider')).toHaveValue(ids.gemini);
    await expect(realistic).toBeChecked();
    await expect(realistic).toBeEnabled();
    // Turning to Claude puts the style back to Illustration (the engine refuses the other pair), and the pair is saved.
    await service.selectOption('claude_code');
    await expect(illustration).toBeChecked();
    await expect(realistic).toBeDisabled();
    await save();
    expect(await saved(page)).toMatchObject({illustration_provider: 'claude_code', illustration_style: 'illustration'});
    // A service whose key is missing is listed, marked, and not offered for choosing.
    await expect(service.locator(`option[value="${ids.keyless}"]`)).toBeDisabled();
  });
});

test('connection editor: the price per picture is an optional field of a Gemini or OpenAI-compatible connection, and is saved and shown again', async ({page}) => {
  await page.goto('/');
  const before = await saved(page);
  await page.goto('/#settings/ai');
  await page.reload();
  await expect(page.getByRole('heading', {name: 'AI Analyzer', exact: true})).toBeVisible();
  await page.getByRole('button', {name: 'Add connection'}).click();
  const price = page.locator('#connection-picture-price');
  await page.locator('#connection-name').fill('Priced Test');
  await page.locator('#connection-endpoint').fill('http://127.0.0.1:9/v1');
  await page.locator('#connection-model').fill('image-model');
  await page.locator('#connection-key').fill('test-key-price');
  await page.locator('summary', {hasText: 'Connection options'}).click();
  await expect(page.getByLabel('Price per picture, USD', {exact: false})).toBeVisible();
  await expect(price).toHaveValue('');
  // The Anthropic protocol makes no picture: no price field.
  await page.locator('[data-connection-kind="anthropic"]').click();
  await expect(price).toBeHidden();
  await page.locator('[data-connection-kind="openai"]').click();
  await expect(price).toBeVisible();
  await price.fill('0.05');
  await page.getByRole('button', {name: 'Save connection', exact: true}).click();
  await expect(page.locator('#connection-editor')).toBeHidden();
  const after = await saved(page);
  const id = Object.keys(after.api_connections).find(key => after.api_connections[key].name === 'Priced Test');
  try {
    expect(after.api_connections[id].price_per_picture).toBe(0.05);
    // Open it again: the price is there; empty it: the price is gone.
    await page.locator('.api-connection').filter({hasText: 'Priced Test'}).locator('summary').click();
    await page.locator('.api-connection').filter({hasText: 'Priced Test'}).getByRole('button', {name: /Edit/}).click();
    await expect(price).toHaveValue('0.05');
    await price.fill('');
    await page.getByRole('button', {name: 'Save connection', exact: true}).click();
    await expect(page.locator('#connection-editor')).toBeHidden();
    expect((await saved(page)).api_connections[id].price_per_picture).toBeUndefined();
  } finally {
    await api(page, 'DELETE', `/api/connections/${id}`);
    await api(page, 'PUT', '/api/settings', {provider: before.provider});
  }
});

// Owner, 2026-12-12 (the click path of the lead): the hint under the service list follows the service that is chosen, at once and
// before anything is saved, in the English words of the section whatever the language of the Settings.
const HINTS = {
  off: 'When off, the app makes no pictures.',
  claude_code: 'Claude draws the picture as an SVG drawing. It uses your Claude subscription.',
  codex: 'Codex makes the picture with its image tool. It uses your Codex subscription.',
  paid: 'The picture is made through the API of this connection, with the key saved in it.',
};
const VIETNAMESE_LETTER = /[ạảãàáâậầấẩẫăặằắẳẵẹẻẽèéêệềếểễịỉĩìíọỏõòóôộồốổỗơợờớởỡụủũùúưựừứửữỵỷỹỳýđ]/i;

for (const language of ['vi', 'en']) {
  test(`services ${language}: the hint under the list follows the chosen service at once, and is in English`, async ({page}) => {
    await withConnections(page, async ids => {
      await api(page, 'PUT', '/api/settings', {language});
      await open(page);
      const service = page.locator('#settings-illustration-provider');
      const hint = page.locator('#settings-illustration-provider-hint');
      await expect(service).toHaveValue('off');
      await expect(hint).toHaveText(HINTS.off);
      for (const [choice, expected] of [['claude_code', HINTS.claude_code], ['codex', HINTS.codex], [ids.gemini, HINTS.paid], [ids.images, HINTS.paid], ['off', HINTS.off], ['codex', HINTS.codex]]) {
        await service.selectOption(choice);
        // Nothing was saved: the hint is the one of the service now chosen.
        await expect(hint, `${choice}`).toHaveText(expected);
        expect(await hint.innerText()).not.toMatch(VIETNAMESE_LETTER);
      }
      await expect(page.locator('#settings-form')).toBeVisible();
      expect((await saved(page)).illustration_provider ?? 'off').toBe('off');
    });
  });
}

// Owner, 2026-12-12 ("Có, thêm gợi ý"): the list always shows Gemini and OpenAI compatible. With no saved connection of a protocol
// there is one hint row for it, disabled, that says where to add one; with one or more, the hint row is gone and the real
// connections are listed. The order is Off, Claude Code, Codex, the Gemini rows, the OpenAI-compatible rows. The words are English
// whatever the language of the Settings.
const GEMINI_HINT = 'Gemini – add a connection in Services API Key';
const OPENAI_HINT = 'OpenAI compatible – add a connection in Services API Key';

// A library with only these connections (in this order), and the Settings in this language.
async function withSaved(page, language, definitions, use) {
  await page.goto('/');
  const before = await saved(page);
  const ids = {};
  try {
    for (const [key, body] of definitions) {
      const created = await api(page, 'POST', '/api/connections', body);
      expect(created.status, JSON.stringify(created.body)).toBe(201);
      ids[key] = created.body.id;
    }
    expect((await api(page, 'PUT', '/api/settings', {language})).ok).toBe(true);
    await use(ids);
  } finally {
    await page.goto('/');
    await api(page, 'PUT', '/api/settings', {illustration_provider: 'off', illustration_style: 'illustration', language: before.language});
    for (const id of Object.values(ids)) await api(page, 'DELETE', `/api/connections/${id}`);
  }
}

for (const language of ['vi', 'en']) {
  test(`services ${language}: with no saved Gemini or OpenAI-compatible connection, the list shows one disabled hint row for each`, async ({page}) => {
    await withSaved(page, language, [], async () => {
      await open(page);
      const options = await optionsOf(page);
      expect(options.map(option => option.text)).toEqual([
        'Off (default)', expect.stringMatching(/^Claude/), expect.stringMatching(/^Codex/), GEMINI_HINT, OPENAI_HINT,
      ]);
      expect(options.map(option => option.disabled)).toEqual([false, false, false, true, true]);
      const [gemini, openai] = options.slice(3);
      // The hint rows are not connections: no row has the value of a service that could be saved.
      expect([gemini.value, openai.value].every(value => /^hint:/.test(value))).toBe(true);
      await expect(page.locator('#settings-illustration-provider')).toHaveValue('off');
      // The hint rows cannot be chosen by a click or the keyboard: a choice forced by a script is put back at once.
      const service = page.locator('#settings-illustration-provider');
      await service.evaluate((select, value) => { select.value = value; select.dispatchEvent(new Event('change', {bubbles: true})); }, gemini.value);
      await expect(service).toHaveValue('off');
      await expect(page.locator('#settings-illustration-provider-hint')).toHaveText('When off, the app makes no pictures.');
      await expect(page.locator('#settings-form')).toBeHidden();
      // And the engine does not take such a value, nor the name of a protocol, as the service.
      for (const value of [gemini.value, openai.value, 'gemini', 'openai']) {
        const response = await api(page, 'PUT', '/api/settings', {illustration_provider: value});
        expect([409, 422], `${value}: ${JSON.stringify(response.body)}`).toContain(response.status);
      }
      expect((await saved(page)).illustration_provider ?? 'off').toBe('off');
      expect(await page.locator('#settings-illustrations').innerText()).not.toMatch(VIETNAMESE_LETTER);
    });
  });
}

test('services: a saved connection of a protocol takes the place of its hint row, and the rows keep the order Gemini then OpenAI compatible', async ({page}) => {
  // The OpenAI-compatible connection is saved first: the list still puts the Gemini rows before it.
  await withSaved(page, 'en', [['images', connection('Images Test', 'openai', {api_key: 'k1'})], ['gemini', connection('Gemini Test', 'gemini', {api_key: 'k2'})]], async ids => {
    await open(page);
    expect((await optionsOf(page)).map(option => option.value)).toEqual(['off', 'claude_code', 'codex', ids.gemini, ids.images]);
    expect((await optionsOf(page)).map(option => option.text).join('|')).not.toContain('add a connection in Services API Key');
  });
  // Only a Gemini connection: the OpenAI hint row stays, after it.
  await withSaved(page, 'en', [['gemini', connection('Gemini Test', 'gemini', {api_key: 'k2'})]], async ids => {
    await open(page);
    const options = await optionsOf(page);
    expect(options.map(option => option.text.replace(/ · .*/, ''))).toEqual(['Off (default)', 'Claude', 'Codex', 'Gemini', OPENAI_HINT]);
    expect(options[3]).toMatchObject({value: ids.gemini, disabled: false});
    expect(options[4].disabled).toBe(true);
  });
  // Only an OpenAI-compatible connection (two of them) and one of the Anthropic protocol (no service): the Gemini hint row stays.
  await withSaved(page, 'en', [['claude', connection('Anthropic Test', 'anthropic', {api_key: 'k3'})], ['one', connection('One', 'openai', {api_key: 'k4'})], ['two', connection('Two', 'openai', {api_key: 'k5'})]], async ids => {
    await open(page);
    const options = await optionsOf(page);
    expect(options.map(option => option.text.replace(/ · .*/, ''))).toEqual(['Off (default)', 'Claude', 'Codex', GEMINI_HINT, 'OpenAI compatible', 'OpenAI compatible']);
    expect(options.map(option => option.value).slice(4)).toEqual([ids.one, ids.two]);
    expect(options[3].disabled).toBe(true);
  });
});

test('services: a hint row is no ready service, so the hint under the list still says that none is ready', async ({page}) => {
  await withSaved(page, 'en', [], async () => {
    await open(page);
    // The two tools are not found (a list made by hand, as the engine makes it when they are missing).
    await page.evaluate(() => {
      const tool = (id, label) => ({id, kind: id, label, model: 'm', can_make: false, reason: 'tool_missing', styles: ['illustration'], billed: false, price_per_picture: null});
      renderIllustrationSettings({preferences: {...state.settings.preferences, illustration_provider: 'off'}, illustration_providers: [tool('claude_code', 'Claude'), tool('codex', 'Codex')]});
    });
    const options = await optionsOf(page);
    expect(options.map(option => option.text).slice(-2)).toEqual([GEMINI_HINT, OPENAI_HINT]);
    await expect(page.locator('#settings-illustration-provider-hint')).toHaveText(/^No picture service is ready\./);
  });
});

// Owner, 2026-12-12: a Gemini or OpenAI-compatible connection that is saved in AI Analyzer is in the list of Illustration Image at
// once, without a reload of the page; a connection that is removed is gone from it, and its hint row is back.
for (const [protocol, kindButton, label, hint] of [
  ['gemini', 'Google Gemini', 'Gemini · Live Gemini · image-model', GEMINI_HINT],
  ['openai', 'OpenAI-compatible', 'OpenAI compatible · Live Images · image-model', OPENAI_HINT],
]) {
  test(`services: a ${protocol} connection saved in AI Analyzer is listed in Illustration Image without a reload, and removed from it when it is removed`, async ({page}) => {
    await withSaved(page, 'en', [], async () => {
      await page.goto('/#settings/ai');
      await page.reload();
      await expect(page.getByRole('heading', {name: 'AI Analyzer', exact: true})).toBeVisible();
      await expect(page.locator('#storage-details')).not.toBeEmpty();
      const service = page.locator('#settings-illustration-provider');
      // Before: the hint row of this protocol, disabled.
      expect((await optionsOf(page)).map(option => option.text)).toContain(hint);
      await page.getByRole('button', {name: 'Add connection'}).click();
      await page.getByRole('group', {name: 'Connection type'}).getByRole('button', {name: kindButton}).click();
      await page.locator('#connection-name').fill(protocol === 'gemini' ? 'Live Gemini' : 'Live Images');
      await page.locator('#connection-endpoint').fill('http://127.0.0.1:9/v1');
      await page.locator('#connection-model').fill('image-model');
      await page.locator('#connection-key').fill('test-key-live');
      await page.getByRole('button', {name: 'Save connection', exact: true}).click();
      await expect(page.locator('#connection-editor')).toBeHidden();
      // The other tab, by its link and with no reload: the connection is listed and can be chosen, and its hint row is gone.
      await page.locator('.settings-nav a[data-section="illustrations"]').click();
      await expect(page.locator('#settings-illustrations')).toBeVisible();
      await expect(service.locator('option', {hasText: label})).toBeEnabled();
      const listed = await optionsOf(page);
      expect(listed.map(option => option.text)).not.toContain(hint);
      const id = listed.find(option => option.text === label).value;
      await service.selectOption(id);
      await expect(service).toHaveValue(id);
      await expect(page.locator('#settings-illustration-provider-hint')).toHaveText('The picture is made through the API of this connection, with the key saved in it.');
      // Remove it in AI Analyzer (the choice that was not saved is put back to Off), and look again, with no reload.
      await page.locator('.settings-nav a[data-section="ai"]').click();
      const card = page.locator('.api-connection').filter({hasText: protocol === 'gemini' ? 'Live Gemini' : 'Live Images'});
      await card.locator('summary').click();
      await card.getByRole('button', {name: 'Remove connection', exact: true}).click();
      await answer(page, true);
      await expect(card).toHaveCount(0);
      await page.locator('.settings-nav a[data-section="illustrations"]').click();
      await expect(page.locator('#settings-illustrations')).toBeVisible();
      const after = await optionsOf(page);
      expect(after.map(option => option.text)).toContain(hint);
      expect(after.map(option => option.text).join('|')).not.toContain('Live');
      expect(after.find(option => option.text === hint).disabled).toBe(true);
    });
  });
}
