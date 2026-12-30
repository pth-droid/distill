// Change local-sources-r2 (T4): the card of a PDF whose pages are read as pictures. No picture leaves the machine: the
// jobs are made by a test-only route (POST /api/_test/pdf-pages-job), the card is the one the real worker sets, and the
// decline path draws nothing and sends nothing.
const {test: base, expect} = require('@playwright/test');

const CLAUDE = 'pic_claude';
const connections = {
  [CLAUDE]: {name: 'Claude Vision', endpoint: 'https://api.anthropic.com/v1', model: 'claude-haiku-5-5', protocol: 'anthropic'},
};

// Only a PDF with more than 100 pages to read asks; up to 100 pages are read without a card.
const pages = count => Array.from({length: count}, (_, index) => index);
const MANY = {total: 101, failed: pages(101)};

const test = base.extend({
  lab: async ({page}, use) => {
    await page.goto('/');
    const api = (method, url, data) => page.evaluate(async ([method, url, data]) => {
      const token = document.querySelector('meta[name="distill-token"]').content;
      const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
      let body = null;
      try { body = await response.json(); } catch (error) { body = null; }
      return {status: response.status, ok: response.ok, body};
    }, [method, url, data]);
    const original = (await api('GET', '/api/settings')).body.preferences;
    const jobs = [];
    const lab = {
      api,
      async prepare(language) {
        expect((await api('PUT', '/api/settings', {language, api_connections: {...original.api_connections, ...connections}})).ok).toBeTruthy();
      },
      async choose(id) {
        expect((await api('PUT', '/api/settings', {picture_provider: id})).ok).toBeTruthy();
      },
      async newJob(data) {
        const response = await api('POST', '/api/_test/pdf-pages-job', data);
        expect(response.ok).toBeTruthy();
        jobs.push(response.body.id);
        return response.body.id;
      },
      async job(id) {
        return (await api('GET', `/api/jobs/${id}`)).body;
      },
      async waitFor(id, state) {
        await expect.poll(async () => (await lab.job(id)).state, {timeout: 25000, intervals: [300]}).toBe(state);
      },
      async openJob(page, id) {
        await page.goto('about:blank');
        await page.goto('/#jobs');
        await page.locator(`[data-job="${id}"]`).click();
      },
    };
    try {
      await use(lab);
    } finally {
      await page.goto('/');
      for (const id of jobs) {
        const job = await lab.job(id);
        if (!['complete', 'failed', 'cancelled'].includes(job.state)) await api('POST', `/api/jobs/${id}/cancel`, {});
      }
      await api('PUT', '/api/settings', {picture_provider: 'off', picture_price: {}, language: original.language});
      const current = (await api('GET', '/api/settings')).body.preferences;
      for (const id of Object.keys(connections)) {
        if (current.api_connections[id]) await api('DELETE', `/api/connections/${id}`);
      }
    }
  },
});

test('AC-D10: the card names the provider, the page count and the estimate, says the pictures leave the computer, and a no sends nothing', async ({page, lab}) => {
  // The words are English whatever the explanation language is (the new words of this change).
  await lab.prepare('vi');
  await lab.choose(CLAUDE);
  const id = await lab.newJob({total: 103, failed: pages(101), name: 'bản quét.pdf', faults: 'scan'});
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  const card = page.locator('#screen-approval');
  await expect(card).toBeVisible();
  await expect(page.locator('#pdf-card-title')).toHaveText('Read 101 pages as pictures with Claude Vision?');
  // Why: the failed pages are scans. And the first stop of the step line is the document, not captions.
  await expect(page.locator('#pdf-card-headline')).toHaveText('This PDF is a scan: its pages are pictures, not text.');
  await expect(page.locator('#job-detail .stop-name').first()).toHaveText('Document');
  await expect(page.locator('#screen-leave')).toContainText('The pictures of 101 pages of bản quét.pdf leave this computer and go to Claude Vision.');
  await expect(page.locator('#screen-leave')).toContainText('The other 2 pages keep the text that was read from the file.');
  await expect(page.locator('#screen-frames')).toHaveText('101 of 103');
  await expect(page.locator('#screen-provider')).toHaveText('Claude Vision · claude-haiku-5-5');
  await expect(page.locator('#screen-cost')).toHaveText('The cost cannot be estimated');
  await expect(page.locator('#approve-pictures')).toBeDisabled();
  await expect(card.getByLabel('Do not ask again')).toHaveCount(0);
  // The audio card and the transcript import are not shown for this job (the card of pictures is the only question).
  await expect(page.getByRole('heading', {name: 'Approve audio transcription'})).toHaveCount(0);
  await expect(page.locator('#recover-form')).toHaveCount(0);
  // Nothing was sent or drawn before the answer: the job holds the card and no picture folder exists.
  expect((await lab.job(id)).approval).toMatchObject({kind: 'screen_pictures', source: 'pdf_pages', pages: 101, frames: 101, total_pages: 103, provider: CLAUDE});
  await page.locator('#decline-pictures').click();
  await lab.waitFor(id, 'cancelled');
  const ended = await lab.job(id);
  expect(ended.progress.message).toContain('Nothing was sent');
  expect(ended.approval).toMatchObject({approved: false, declined: true});
  await expect(page.locator('#screen-approval')).toHaveCount(0);
});

test('AC-D10: more than 100 pages need the second tick before the yes can be given', async ({page, lab}) => {
  await lab.prepare('en');
  await lab.choose(CLAUDE);
  const id = await lab.newJob({total: 102, failed: Array.from({length: 101}, (_, index) => index + 1), name: 'long.pdf'});
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await expect(page.locator('#pdf-card-title')).toHaveText('Read 101 pages as pictures with Claude Vision?');
  await expect(page.locator('#pdf-many-warning')).toContainText('more than 100 pages');
  const yes = page.locator('#approve-pictures');
  await expect(yes).toBeDisabled();
  await page.locator('#pdf-many-confirm').check();
  await expect(yes).toBeEnabled();
  await page.locator('#pdf-many-confirm').uncheck();
  await expect(yes).toBeDisabled();
  // The engine does not rely on the page: a yes without the second tick is refused.
  const card = (await lab.job(id)).approval;
  const refused = await lab.api('POST', `/api/jobs/${id}/approve`, {approved: true, provider: card.provider, model: card.model, frames: card.frames});
  expect(refused.status).toBe(422);
  expect((await lab.job(id)).state).toBe('awaiting_approval');
  await page.locator('#decline-pictures').click();
  await lab.waitFor(id, 'cancelled');
});

test('AC-D10: with no picture provider the card says to choose one, and nothing can be sent', async ({page, lab}) => {
  await lab.prepare('en');
  await lab.choose('off');
  const id = await lab.newJob(MANY);
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await expect(page.locator('#pdf-setup-message')).toHaveText('Choose a picture provider in Settings to read this PDF.');
  await expect(page.locator('#approve-pictures')).toHaveCount(0);
  await expect(page.getByRole('heading', {name: 'Approve audio transcription'})).toHaveCount(0);
  await expect(page.locator('#pdf-setup button[data-view="settings/defaults"]')).toBeVisible();
  // After a provider is chosen, "Check again" makes the job ask its question.
  await lab.choose(CLAUDE);
  await page.locator('#pdf-check-again').click();
  await expect(page.locator('#pdf-card-title')).toHaveText('Read 101 pages as pictures with Claude Vision?');
  expect((await lab.job(id)).approval).toMatchObject({kind: 'screen_pictures', approved: false});
  await page.locator('#decline-pictures').click();
  await lab.waitFor(id, 'cancelled');
});

test('the cards say why by the faults of the pages: scans, an unreadable font, both, and a record that does not know', async ({page, lab}) => {
  await lab.prepare('en');
  await lab.choose(CLAUDE);
  const cases = [
    ['scan', 'This PDF is a scan: its pages are pictures, not text.'],
    ['font', 'This PDF has text, but its font cannot be read (the font has no character map).'],
    ['mixed', 'Some pages of this PDF are scans, and some use a font that cannot be read.'],
    [undefined, 'This PDF has no readable text.'],
  ];
  for (const [faults, headline] of cases) {
    const id = await lab.newJob({...MANY, name: 'a.pdf', faults});
    await lab.waitFor(id, 'awaiting_approval');
    await lab.openJob(page, id);
    await expect(page.locator('#pdf-card-headline'), String(faults)).toHaveText(headline);
    expect((await lab.job(id)).approval.headline).toBe(headline);
    await page.locator('#decline-pictures').click();
    await lab.waitFor(id, 'cancelled');
  }
  // The card that says to choose a provider has the same headline, as its title.
  await lab.choose('off');
  const id = await lab.newJob({...MANY, name: 'a.pdf', faults: 'font'});
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await expect(page.locator('#pdf-setup h3')).toHaveText('This PDF has text, but its font cannot be read (the font has no character map).');
  await expect(page.locator('#pdf-setup-message')).toHaveText('Choose a picture provider in Settings to read this PDF.');
  await expect(page.locator('#pdf-setup .hint')).toContainText('press Check again to send them.');
});

test('the first stop of a document job is "Document"; the job of a transcript keeps its own', async ({page, lab}) => {
  await lab.prepare('en');
  await page.goto('/');
  const made = [];
  for (const [name, text] of [['notes.md', '# Title\n\nA paragraph of a document.\n'], ['talk.txt', 'A paragraph of a talk.\n']]) {
    const response = await page.evaluate(async ([name, text]) => {
      const token = document.querySelector('meta[name="distill-token"]').content;
      const body = new FormData();
      body.append('file', new Blob([text]), name);
      const answer = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body});
      return {status: answer.status, body: await answer.json()};
    }, [name, text]);
    expect(response.status).toBe(201);
    made.push(response.body.job.id);
  }
  await page.goto('about:blank');
  await page.goto('/#jobs');
  await page.locator(`[data-job="${made[0]}"]`).click();
  await expect(page.locator('#job-detail .stop-name').first()).toHaveText('Document');
  await page.locator(`[data-job="${made[1]}"]`).click();
  await expect(page.locator('#job-detail .stop-name').first()).toHaveText('Captions');
  for (const id of made) await lab.api('POST', `/api/jobs/${id}/cancel`, {});
});
