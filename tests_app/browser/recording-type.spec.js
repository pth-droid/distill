const {test, expect} = require('@playwright/test');

// Owner, 2026-12-12 ("Có, ẩn đi"): on the Create view, with a local file, the row "Recording type" (Meeting, Lecture or talk) is
// hidden until an audio or video file is chosen. It is hidden when no file is chosen, hidden for a document and for a transcript,
// shown only for audio and video, and hidden again when the file is changed. The value (Meeting by default) and what is sent
// do not change. No file is sent here: a file is chosen, never created into a job.

async function fileTab(page) {
  await page.goto('/');
  await page.locator('[data-input="file"]').click();
  await expect(page.locator('#drop-zone')).toBeVisible();
}
const choose = (page, name, mimeType) => page.locator('#source-file').setInputFiles({name, mimeType, buffer: Buffer.from('not read before a job is made')});

test('the recording type is hidden with no file, shown for an audio or a video file, hidden for a document and a transcript, and hidden again after the file is changed', async ({page}) => {
  await fileTab(page);
  const row = page.locator('#recording-row');
  // No file chosen yet: the row is not there, and the help line under the drop zone still reads well without it.
  await expect(row).toBeHidden();
  await expect(page.locator('#import-help')).toBeVisible();
  await expect(page.locator('#import-help')).toHaveText(/^Audio up to 1 GB\. The file stays local until you approve sending it to [A-Za-z() -]+\.$/);
  await expect(page.locator('#import-help')).not.toContainText(/recording type|meeting|lecture/i);
  // An audio file: the row is shown, Meeting is the value, and the help line names the service of that type.
  await choose(page, 'talk.wav', 'audio/wav');
  await expect(page.locator('#chosen-name')).toHaveText('talk.wav');
  await expect(row).toBeVisible();
  await expect(row.getByRole('button', {name: 'Meeting', exact: true})).toHaveAttribute('aria-pressed', 'true');
  await expect(row.getByRole('button', {name: 'Lecture or talk', exact: true})).toHaveAttribute('aria-pressed', 'false');
  // The row works as before: the other type can be chosen.
  await row.getByRole('button', {name: 'Lecture or talk', exact: true}).click();
  await expect(row.getByRole('button', {name: 'Lecture or talk', exact: true})).toHaveAttribute('aria-pressed', 'true');
  // A video file: shown. A document (a PDF): hidden. A transcript (an SRT): hidden. Then audio again: shown.
  await choose(page, 'clip.mp4', 'video/mp4');
  await expect(page.locator('#chosen-name')).toHaveText('clip.mp4');
  await expect(row).toBeVisible();
  await choose(page, 'notes.pdf', 'application/pdf');
  await expect(page.locator('#chosen-name')).toHaveText('notes.pdf');
  await expect(row).toBeHidden();
  await choose(page, 'captions.srt', 'application/x-subrip');
  await expect(page.locator('#chosen-name')).toHaveText('captions.srt');
  await expect(row).toBeHidden();
  await choose(page, 'talk.mp3', 'audio/mpeg');
  await expect(row).toBeVisible();
  // "Change file": the file is cleared at once (the zone is back, the row is gone), before another file is picked.
  const picker = page.waitForEvent('filechooser');
  await page.locator('#change-file').click();
  await picker;
  await expect(page.locator('#drop-zone')).toBeVisible();
  await expect(row).toBeHidden();
  // A file that is refused leaves no row either.
  await choose(page, 'program.exe', 'application/octet-stream');
  await expect(page.locator('#drop-zone')).toBeVisible();
  await expect(row).toBeHidden();
});

test('the recording type is not part of the YouTube form, and coming back to a file keeps the rule', async ({page}) => {
  await fileTab(page);
  await choose(page, 'talk.wav', 'audio/wav');
  await expect(page.locator('#recording-row')).toBeVisible();
  await page.locator('[data-input="youtube"]').click();
  await expect(page.locator('#recording-row')).toBeHidden();
  await page.locator('[data-input="file"]').click();
  // The file is still the chosen one, so the row is back; with no file it is not.
  await expect(page.locator('#chosen-name')).toHaveText('talk.wav');
  await expect(page.locator('#recording-row')).toBeVisible();
});
