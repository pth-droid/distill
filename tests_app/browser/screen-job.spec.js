const {test: base, expect} = require('@playwright/test');

// Task F4b of change video-analysis: the screen step inside a real YouTube job, driven through the real UI.
// Nothing leaves the machine and nothing is fetched: the test engine draws the video's pictures itself and
// answers every picture call itself. The job is made by POST /api/_test/screen-job (a YouTube job whose
// captions are already fixed, because the test engine cannot fetch captions); from there the real worker
// runs the real screen step, and the person answers the real cost card.

const CLAUDE = 'pic_claude';
const connections = {
  [CLAUDE]: {name: 'Claude Vision', endpoint: 'https://api.anthropic.com/v1', model: 'claude-haiku-5-5', protocol: 'anthropic'},
};

// The card that a job held before the question was removed (such a job can still be in a library).
const OLD = {old_card: {provider: CLAUDE, label: 'Claude Vision', model: 'claude-haiku-5-5', endpoint: 'https://api.anthropic.com/v1', frames: 4}};

const test = base.extend({
  lab: async ({page}, use) => {
    await page.goto('/');
    const api = (method, url, data) => page.evaluate(async ([method, url, data]) => {
      const token = document.querySelector('meta[name="distill-token"]').content;
      const response = await fetch(url, {method, headers: {'x-distill': token, 'content-type': 'application/json'}, body: data === undefined ? undefined : JSON.stringify(data)});
      const text = await response.text();
      let body = null;
      try { body = JSON.parse(text); } catch (error) { body = null; }
      return {status: response.status, ok: response.ok, body, text};
    }, [method, url, data]);
    const original = (await api('GET', '/api/settings')).body.preferences;
    const put = data => api('PUT', '/api/settings', data);
    const jobs = [];
    const lab = {
      api,
      put,
      async prepare(language) {
        expect((await put({language, api_connections: {...original.api_connections, ...connections}})).ok).toBeTruthy();
        expect((await put({picture_provider: CLAUDE})).ok).toBeTruthy();
      },
      async newJob(data = {}) {
        const response = await api('POST', '/api/_test/screen-job', data);
        expect(response.ok).toBeTruthy();
        jobs.push(response.body.id);
        return response.body.id;
      },
      async job(id) {
        return (await api('GET', `/api/jobs/${id}`)).body;
      },
      // The page of the piece that a finished job made (the library names the job of each piece).
      async piece(jobId) {
        const library = (await api('GET', '/api/library')).body.generations;
        const generation = library.find(item => item.job_id === jobId);
        expect(generation, 'the finished job made a piece').toBeTruthy();
        const page = await api('GET', `/api/generations/${generation.id}/page`);
        expect(page.ok).toBeTruthy();
        return page.text;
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
      await put({picture_provider: 'off', picture_price: {}, language: original.language});
      const current = (await api('GET', '/api/settings')).body.preferences;
      for (const id of Object.keys(connections)) {
        if (current.api_connections[id]) await api('DELETE', `/api/connections/${id}`);
      }
    }
  },
});

test('a YouTube job sends the pictures of its plan without a question, and finishes', async ({lab}) => {
  await lab.prepare('en');
  const id = await lab.newJob();
  await lab.waitFor(id, 'complete');
  const done = await lab.job(id);
  expect(done.error).toBeNull();
  expect(done.progress.stage).toBe('complete');
  expect(done.approval ?? {}).toEqual({});
  // The piece is ready and says nothing about a step that did not work.
  expect(await lab.piece(id)).not.toContain('Screen content was not used');
});

test('a yes on an older card sends the pictures, and the job finishes', async ({page, lab}) => {
  await lab.prepare('en');
  const id = await lab.newJob(OLD);
  await lab.openJob(page, id);
  const card = page.locator('#screen-approval');
  await expect(card).toBeVisible();
  await expect(page.locator('#screen-frames')).toHaveText('4');
  await expect(page.locator('#screen-provider')).toHaveText('Claude Vision · claude-haiku-5-5');
  await expect(page.locator('#screen-leave')).toHaveText('Pictures of this video leave this computer and go to Claude Vision.');
  // Nothing is sent and nothing ends the job while it waits.
  await page.waitForTimeout(1500);
  expect((await lab.job(id)).state).toBe('awaiting_approval');
  await card.getByRole('button', {name: 'Send the pictures'}).click();
  await lab.waitFor(id, 'complete');
  expect((await lab.job(id)).approval).toMatchObject({approved: true, frames: 4});
  expect(await lab.piece(id)).not.toContain('Screen content was not used');
});

test('a no on an older card finishes the job without screen content and the piece says why', async ({page, lab}) => {
  await lab.prepare('en');
  const id = await lab.newJob(OLD);
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await page.getByRole('button', {name: 'Do not send'}).click();
  await lab.waitFor(id, 'complete');
  const done = await lab.job(id);
  expect(done.error).toBeNull();
  expect(done.approval).toMatchObject({declined: true, approved: false});
  // The speech piece is delivered, with one line that says what was not done and why.
  const text = await lab.piece(id);
  const line = "Screen content was not used: sending the video&#39;s pictures was declined.";
  expect(text.includes(line) || text.includes(line.replace('&#39;', "'")) || text.includes(line.replace('&#39;', '&#x27;'))).toBeTruthy();
  expect(text).not.toContain('PIXELS-MARKER');
});

test('with the setting off a YouTube job never asks about pictures', async ({lab}) => {
  const id = await lab.newJob();
  await lab.waitFor(id, 'complete');
  const done = await lab.job(id);
  expect(done.approval ?? {}).toEqual({});
  expect(await lab.piece(id)).not.toContain('Screen content was not used');
});

test('an answer names the card the person saw, and a card that changed since is refused and shown again', async ({page, lab}) => {
  await lab.prepare('en');
  const id = await lab.newJob(OLD);
  await lab.waitFor(id, 'awaiting_approval');
  await lab.openJob(page, id);
  await expect(page.locator('#screen-frames')).toHaveText('4');
  const sent = [];
  page.on('request', request => { if (request.method() === 'POST' && request.url().endsWith(`/api/jobs/${id}/approve`)) sent.push(request.postDataJSON()); });
  // The question changes behind the card that is shown (three frames now); the page still shows four.
  expect((await lab.api('POST', '/api/_test/screen-card', {job_id: id, frames: 3})).ok).toBeTruthy();
  await page.getByRole('button', {name: 'Send the pictures'}).click();
  // The answer carried the card as shown, the engine refused it, and the person sees the current card.
  await expect(page.locator('#notice')).toContainText('The question changed since you saw it');
  await expect(page.locator('#screen-frames')).toHaveText('3');
  expect(sent).toEqual([{approved: true, provider: CLAUDE, model: 'claude-haiku-5-5', frames: 4}]);
  const waiting = await lab.job(id);
  expect(waiting.state).toBe('awaiting_approval');
  expect(waiting.approval).toMatchObject({approved: false, declined: false, frames: 3});
  // Answering the current card goes through, and carries the new number.
  await page.getByRole('button', {name: 'Do not send'}).click();
  await lab.waitFor(id, 'complete');
  expect(sent[1]).toEqual({approved: false, provider: CLAUDE, model: 'claude-haiku-5-5', frames: 3});
  expect((await lab.job(id)).approval).toMatchObject({declined: true, frames: 3});
});