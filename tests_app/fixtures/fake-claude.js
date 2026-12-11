/* A stand-in for the Claude Code command, for the tests of the illustration routes and the browser tests of the
   editor (change `ai-illustrations`, task I3). It is started in place of the real tool, with the same arguments, and
   it speaks the same stream: one `init` event that lists only the structured-output tool, then the answer. No model
   is called and no network is used. The drawings are made by code, in the colours that the message names.

   What it does is chosen by a marker in the wish of the owner (the text of the message that it is given):
     (no marker)       one good drawing, a different one on each call
     FIXTURE:refuse    a drawing that the check of the app refuses, on every call
     FIXTURE:slow      the init event, then nothing for a minute (the app must stop it)
     FIXTURE:wait      one good drawing, after a pause of a second and a half
     FIXTURE:limit     the answer of a spent usage limit
     FIXTURE:login     the answer of a missing sign-in
   A file named `record` next to this script makes it write every call (its arguments and the text it was given)
   to `calls.jsonl` there; without that file it writes nothing next to itself. */
'use strict';
const fs = require('fs');
const os = require('os');
const path = require('path');

const emit = event => console.log(JSON.stringify(event));
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const INIT = {type: 'system', subtype: 'init', tools: ['StructuredOutput'], mcp_servers: [], model: 'claude-sonnet-5-5'};

let input = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', chunk => { input += chunk; });
process.stdin.on('end', () => { main().catch(() => process.exit(2)); });

function textOf(raw) {
  try { return JSON.parse(raw.split('\n')[0]).message.content[0].text; } catch { return ''; }
}

function colours(text) {
  const found = {};
  for (const match of text.matchAll(/\b([a-z][a-z0-9-]*) (#[0-9a-fA-F]{3,6})\b/g)) found[match[1]] = match[2];
  return found;
}

// A different drawing on each call, so that "make again" shows a change. The counter lives in the temporary folder.
function turn() {
  const file = path.join(os.tmpdir(), 'distill-fake-claude-count.txt');
  let count = 0;
  try { count = Number(fs.readFileSync(file, 'utf8')) || 0; } catch {}
  try { fs.writeFileSync(file, String(count + 1)); } catch {}
  return count;
}

function drawing(text) {
  const paint = colours(text), n = turn() % 3;
  const [paper, accent, feature] = [paint.paper || '#f6f5f1', paint.accent || '#205e5b', paint.feature || '#c0562b'];
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect x="0" y="0" width="1280" height="720" fill="${paper}"/>`
    + `<circle cx="${400 + n * 220}" cy="360" r="${170 + n * 40}" fill="${accent}"/>`
    + `<path d="M100 640 L640 ${120 + n * 60} L1180 640 Z" fill="${feature}"/></svg>`;
}

async function main() {
  const text = textOf(input);
  if (fs.existsSync(path.join(__dirname, 'record'))) {
    fs.appendFileSync(path.join(__dirname, 'calls.jsonl'), JSON.stringify({args: process.argv.slice(2), text}) + '\n');
  }
  emit(INIT);
  if (text.includes('FIXTURE:slow')) { await sleep(60000); return; }
  if (text.includes('FIXTURE:wait')) await sleep(1500);
  if (text.includes('FIXTURE:limit')) {
    emit({type: 'result', subtype: 'success', is_error: true, result: 'You have hit your limit', api_error_status: 429});
    process.exitCode = 1;
    return;
  }
  if (text.includes('FIXTURE:login')) {
    emit({type: 'result', subtype: 'success', is_error: true, result: 'Invalid API key. Please run /login', api_error_status: 401});
    process.exitCode = 1;
    return;
  }
  const svg = text.includes('FIXTURE:refuse')
    ? '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><script>window.fixture=1</script><rect x="0" y="0" width="1280" height="720" fill="#f6f5f1"/></svg>'
    : drawing(text);
  emit({type: 'assistant', message: {content: [{type: 'tool_use', name: 'StructuredOutput', input: {svg}}]}});
  emit({type: 'result', subtype: 'success', is_error: false, structured_output: {svg},
        usage: {input_tokens: 812, output_tokens: 1644}, modelUsage: {'claude-sonnet-5-5': {}}});
}
