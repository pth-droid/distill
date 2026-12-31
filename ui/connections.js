/* User-named connections. API keys are never returned in saved settings. */
'use strict';

// Local CLIs on the user's own subscription: no saved key and no paid-use approval.
const SUBSCRIPTION_PROVIDERS=['codex','claude_code'];

function providerName(id, connections=state.settings?.preferences.api_connections||{}) {
  if(id==='codex')return 'Codex';
  if(id==='claude_code')return 'Claude';
  if(id==='deepseek')return 'DeepSeek';
  return connections[id]?.name||(id.startsWith('api_')?'Saved API connection':id.replaceAll('_',' '));
}

const NEEDS_KEY=' – add a key in Services API Key';
// A saved connection (or DeepSeek) that asks for a key and has none. It is listed, marked, and cannot be newly chosen.
function lacksKey(id, preferences=state.settings?.preferences, credentials=state.settings?.credentials) {
  const connection=preferences?.api_connections?.[id];
  if(!connection&&id!=='deepseek')return false;
  return (connection?.requires_key??id!=='selfhost')&&!credentials?.[id]?.configured;
}

function providerOptions(selected='') {
  const connections=state.settings?.preferences.api_connections||{};
  const options=[['codex','Codex subscription'],['claude_code','Claude subscription']];
  if(selected==='deepseek'||state.settings?.preferences.provider==='deepseek'||state.settings?.credentials?.deepseek?.configured)options.push(['deepseek','DeepSeek · saved connection']);
  Object.entries(connections).forEach(([id,value])=>options.push([id,`${providerName(id,connections)} · ${value.model||'Set a model'}`]));
  if(selected&&!options.some(([id])=>id===selected))options.push([selected,`${providerName(selected)} · unavailable`]);
  return options.map(([id,label])=>{const lacks=lacksKey(id);return`<option value="${escapeHTML(id)}" ${id===selected?'selected':lacks?'disabled':''}>${escapeHTML(label)}${lacks?NEEDS_KEY:''}</option>`;}).join('');
}

function renderConnections(preferences, credentials) {
  const current=$('new-provider').value;
  const selected=SUBSCRIPTION_PROVIDERS.includes(current)||current==='deepseek'||preferences.api_connections?.[current]?current:preferences.provider;
  $('new-provider').innerHTML=providerOptions(selected);
  $('settings-provider').innerHTML=providerOptions(preferences.provider);
  const expanded=new Set([...$('api-connection-list').querySelectorAll('details[open]')].map(item=>item.dataset.connection));
  const connections=Object.entries(preferences.api_connections||{});
  $('api-connection-list').innerHTML=connections.map(([id,value])=>{
    const key=credentials?.[id]?.configured;
    const requiresKey=value.requires_key??id!=='selfhost';
    return `<details class="api-connection" data-connection="${id}" ${expanded.has(id)?'open':''}><summary><span>${escapeHTML(providerName(id))}</span><span class="badge">${preferences.provider===id?'Default':key?'Key saved':requiresKey?'Add a key':'No key needed'}</span><small>${escapeHTML(value.model)} · ${escapeHTML(value.endpoint)}</small></summary><div class="connection-actions"><button type="button" class="button secondary" data-edit-connection="${id}">Edit</button><button type="button" class="button secondary" data-default-connection="${id}" ${preferences.provider===id?'disabled':''}>Use as default</button><button type="button" class="button quiet" data-remove-key="${id}" ${key?'':'hidden'}>Remove saved key</button><button type="button" class="button quiet" data-delete-connection="${id}">Remove connection</button></div></details>`;
  }).join('');
  const legacy=Boolean(credentials?.deepseek?.configured||preferences.provider==='deepseek');
  $('legacy-deepseek').hidden=!legacy;
  // The section lists what is saved; with nothing saved it is left out.
  $('your-connections').hidden=!connections.length&&!legacy;
  paidRow();
}

// Each connection type: what choosing it fills in. Only values the type filled in are cleared when the type
// changes, so a name, address or model the person typed stays.
const CONNECTION_KINDS={
  openai:{name:'',endpoint:'',model:'The exact model name from your provider',key:'Enter an API key, if required',hint:'Enter the base URL or the full request URL. Examples: DeepSeek https://api.deepseek.com (model deepseek-flash), OpenAI https://api.openai.com/v1, OpenRouter https://openrouter.ai/api/v1.'},
  gemini:{name:'Google Gemini',endpoint:'https://generativelanguage.googleapis.com/v1beta',model:'For example: gemini-3.5-flash-lite',key:'Your Gemini API key from Google AI Studio',hint:'Google\'s API address is filled in. Change it only for a Gemini-compatible gateway.'},
  anthropic:{name:'',endpoint:'',model:'For example: claude-sonnet-4-5',key:'Enter an API key, if required',hint:'Enter the base URL or the full request URL.'},
};

function connectionKind(kind, editing=false) {
  const before=CONNECTION_KINDS[$('connection-protocol').value]||CONNECTION_KINDS.openai, after=CONNECTION_KINDS[kind]||CONNECTION_KINDS.openai;
  $('connection-protocol').value=kind;
  document.querySelectorAll('[data-connection-kind]').forEach(button=>button.setAttribute('aria-pressed',String(button.dataset.connectionKind===kind)));
  if(!editing){
    for(const field of ['name','endpoint']){const input=$(`connection-${field}`);if(!input.value.trim()||input.value.trim()===before[field])input.value=after[field];}
    $('connection-key').placeholder=after.key;
  }
  $('connection-model').placeholder=after.model;
  $('connection-endpoint-hint').textContent=after.hint;
  // JSON mode applies to OpenAI-compatible and Gemini; the output limit field only to OpenAI-compatible chat.
  $('connection-compatible-options').hidden=kind==='anthropic';
  $('connection-token-row').hidden=kind!=='openai';
  $('connection-key-optional').hidden=kind==='gemini';
}

function openConnectionEditor(id='') {
  const value=state.settings?.preferences.api_connections?.[id]||{};
  const form=$('connection-editor');
  form.reset();form.dataset.connection=id;
  $('connection-editor-title').textContent=id?'Edit connection':'Add a connection';
  $('connection-name').value=value.name|| (id?providerName(id):'');
  $('connection-endpoint').value=value.endpoint||'';
  $('connection-model').value=value.model||'';
  $('connection-protocol').value='openai';
  connectionKind(value.protocol||'openai',Boolean(id));
  $('connection-json-mode').checked=value.json_mode!==false;
  $('connection-token-parameter').value=value.token_parameter||'max_tokens';
  $('connection-no-key').checked=value.requires_key===false||id==='selfhost'&&value.requires_key===undefined;
  $('connection-picture-price').value=value.price_per_picture??'';
  if(id)$('connection-key').placeholder='Leave blank to keep the saved key';
  $('connection-error').hidden=true;
  form.hidden=false;$('add-connection').hidden=true;
  $('connection-name').focus();
}

function closeConnectionEditor() {
  $('connection-editor').reset();$('connection-editor').hidden=true;$('add-connection').hidden=false;$('add-connection').focus();
}

async function saveConnection() {
  const button=$('save-connection');
  if(button.disabled)return;
  button.disabled=true;$('connection-error').hidden=true;
  const id=$('connection-editor').dataset.connection;
  const value={name:$('connection-name').value.trim(),endpoint:$('connection-endpoint').value.trim(),model:$('connection-model').value.trim(),protocol:$('connection-protocol').value,api_key:$('connection-key').value.trim(),requires_key:!$('connection-no-key').checked,json_mode:$('connection-json-mode').checked,token_parameter:$('connection-token-parameter').value,price_per_picture:$('connection-picture-price').value===''||$('connection-protocol').value==='anthropic'?null:Number($('connection-picture-price').value)};
  try {
    await json(id?`/api/connections/${id}`:'/api/connections',{method:id?'PUT':'POST',body:JSON.stringify(value)});
    $('connection-key').value='';
    await loadSettings(false);
    closeConnectionEditor();
    notice('Connection saved. You can select it for a page or use it as your default.');
  } catch(error) {
    $('connection-error').textContent=error.message;$('connection-error').hidden=false;
  } finally {button.disabled=false;}
}

async function connectionAction(button) {
  if(button.id==='add-connection')openConnectionEditor();
  else if(button.id==='cancel-connection')closeConnectionEditor();
  else if(button.dataset.editConnection)openConnectionEditor(button.dataset.editConnection);
  else if(button.dataset.defaultConnection){
    await json('/api/settings',{method:'PUT',body:JSON.stringify({provider:button.dataset.defaultConnection})});
    await loadSettings();notice('Default connection saved. Your next page will use it.');
  } else if(button.dataset.deleteConnection){
    const id=button.dataset.deleteConnection;
    if(!await askSure(`Remove ${providerName(id)}?`,'Its saved key is removed too. Saved learning pages will stay in your library.','Remove connection'))return;
    await json(`/api/connections/${id}`,{method:'DELETE'});
    await loadSettings();
    if($('connection-editor').dataset.connection===id)closeConnectionEditor();
    notice('Connection removed.');
  }
}
