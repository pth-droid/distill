// Shared by the tests of the page of a document (change paper-profile): makes a piece from a document through the form, as a person
// does, and removes it after the test.
const {expect} = require('@playwright/test');

const long = (word, times) => Array.from({length: times}, (_, at) => `${word} ${at + 1} loses water while the drum turns and the air grows warm.`).join(' ');
const made = [];

async function removeMade(page) {
  if (!made.length) return;
  await page.goto('/#new');
  await page.evaluate(async ids => { for (const id of ids) await fetch(`/api/generations/${id}`, {method: 'DELETE', headers: {'x-distill': token}}); }, made.splice(0));
}
function watch(page) {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  return errors;
}
/** Makes a piece from a document and gives its id. */
async function makePiece(page, {name = 'beans.md', text, title = '', language = 'en', named = 'unknown'}) {
  await page.goto('/#new');
  await expect(page.locator('#create-button')).toBeEnabled();
  const id = await page.evaluate(async ({name, text, title, language, named}) => {
    const form = new FormData();
    form.append('file', new File([text], name, {type: 'text/markdown'}));
    form.append('title', title);
    form.append('language', named);
    form.append('preference_json', JSON.stringify({language}));
    form.append('paid_usage_approved', 'true');
    const answer = await fetch('/api/import', {method: 'POST', headers: {'x-distill': token}, body: form});
    const made = await answer.json(), job = made.job;
    if (!answer.ok) throw new Error(JSON.stringify(made));
    let now = null;
    for (let turn = 0; turn < 100; turn++) {
      now = await (await fetch(`/api/jobs/${job.id}`)).json();
      if (now.state === 'complete') return now.generation_id || now.result?.generation_id;
      if (['failed', 'cancelled'].includes(now.state)) throw new Error(now.message);
      await new Promise(done => setTimeout(done, 200));
    }
    throw new Error(`the job did not finish: ${JSON.stringify(now).slice(0, 600)}`);
  }, {name, text, title, language, named});
  expect(id).toBeTruthy();
  made.push(id);
  return id;
}
const noSideways = page => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

module.exports = {long, makePiece, noSideways, removeMade, watch};
