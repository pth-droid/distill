// The Processing page reads its jobs again every 2.5 s (change processing-focus). A control that has the keyboard focus keeps
// it, in the list of jobs and in the details of the chosen job. The jobs are made here, so each change is exact.
const {test, expect} = require('@playwright/test');

const job = (id, state, message) => ({
  id, state, created_at: '2026-10-05T00:00:00Z', progress: {message},
  input: {title: `Job ${id}`, preferences: {provider: 'codex', language: 'vi', knowledge_level: 'balanced'}},
});
const focused = page => page.evaluate(() => { const active = document.activeElement; return active.dataset.job || active.textContent.trim().slice(0, 40); });
const refreshes = async (page, count) => { for (let i = 0; i < count; i++) await page.waitForResponse(answer => answer.url().endsWith('/api/jobs')); await page.waitForTimeout(200); };

async function openJobs(page, jobs) {
  const shown = {jobs};
  await page.route('**/api/jobs', route => route.fulfill({json: {jobs: shown.jobs}}));
  await page.goto('/#jobs');
  await expect(page.locator('[data-job]')).toHaveCount(jobs.length);
  await expect(page.locator('#job-detail')).toContainText('Job a');
  return shown;
}

test('a focused job in the list keeps the focus while the jobs are read again, also when it changes or moves', async ({page}) => {
  const shown = await openJobs(page, [job('a', 'analyzing', 'One'), job('b', 'queued', 'Waiting')]);
  const second = page.locator('[data-job="b"]');
  await second.focus();
  await second.evaluate(item => { window.kept = item; });
  await refreshes(page, 2);
  expect(await focused(page)).toBe('b');
  expect(await second.evaluate(item => window.kept === item)).toBe(true);

  const badge = await second.innerText();
  shown.jobs = [job('c', 'queued', 'New'), job('b', 'cancelled', 'Stopped'), job('a', 'analyzing', 'One')];
  await expect(page.locator('[data-job]')).toHaveCount(3);
  expect(await page.locator('[data-job]').evaluateAll(items => items.map(item => item.dataset.job))).toEqual(['c', 'b', 'a']);
  expect(await second.innerText()).not.toBe(badge);
  expect(await focused(page)).toBe('b');

  // The chosen job is marked at once and stays marked.
  await page.keyboard.press('Enter');
  await expect(second).toHaveClass(/selected/);
  await refreshes(page, 1);
  await expect(page.locator('[data-job].selected')).toHaveCount(1);
  await expect(second).toHaveClass(/selected/);
  await expect(page.locator('#job-detail')).toContainText('Job b');
  expect(await focused(page)).toBe('b');
});

test('Cancel in the details keeps the focus while the progress changes', async ({page}) => {
  const shown = await openJobs(page, [job('a', 'analyzing', 'Step 1')]);
  const cancel = page.getByRole('button', {name: 'Cancel processing'});
  await cancel.focus();
  for (const step of ['Step 2', 'Step 3']) {
    shown.jobs = [job('a', 'analyzing', step)];
    await expect(page.locator('#job-detail')).toContainText(step);
    await expect(cancel).toBeFocused();
  }
});

test('a fold in the details keeps the focus and stays open while the job changes', async ({page}) => {
  const failed = message => ({...job('a', 'failed', message), error: {message: 'Fixture error', diagnostics: {rule: 'literal_error'}}});
  const shown = await openJobs(page, [failed('First')]);
  const fold = page.locator('#job-detail summary').filter({hasText: 'Import a replacement transcript'});
  await fold.focus();
  await page.keyboard.press('Enter');
  await page.locator('#job-detail h2').evaluate(title => { window.oldTitle = title; });
  shown.jobs = [failed('Second')];
  await expect.poll(() => page.evaluate(() => window.oldTitle.isConnected)).toBe(false);
  await expect(fold).toBeFocused();
  await expect(page.locator('#job-detail details.recovery')).toHaveAttribute('open', '');
});
