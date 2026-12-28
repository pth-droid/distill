/* Keyboard shortcuts of the reading page (change back-and-forth reading). They are kept in this browser (the app has no other place
   for a setting of the window), apply at once, and are told to the reading page, which is in a sandbox and hears keys only when it
   has the focus. With the focus in the window of the app, this script hears the key and tells the page what to do. */
const KEY_ACTIONS=[
  {name:'back',label:'Back to where I was reading',key:{code:'Backspace',alt:true,ctrl:false,shift:false,meta:false}},
  {name:'forward',label:'Forward again',key:{code:'ArrowRight',alt:true,ctrl:false,shift:false,meta:false}},
  {name:'next',label:'Next section',key:{code:'ArrowDown',alt:true,ctrl:false,shift:false,meta:false}},
  {name:'prev',label:'Previous section',key:{code:'ArrowUp',alt:true,ctrl:false,shift:false,meta:false}},
  {name:'search',label:'Search the full text',key:{code:'KeyF',alt:true,ctrl:false,shift:false,meta:false}},
];
const KEY_DEFAULTS=Object.fromEntries(KEY_ACTIONS.map(item=>[item.name,item.key])),KEY_STORE='distill-keys';
// Keys that belong to Windows, the browser or the window, or that a person needs for typing and moving.
const KEY_TAKEN=['Alt+ArrowLeft','Alt+F4','Alt+Tab','Alt+Space','Alt+Home','Ctrl+KeyW','Ctrl+KeyT','Ctrl+KeyN','Ctrl+KeyR','Ctrl+KeyQ','Ctrl+KeyL','Ctrl+KeyC','Ctrl+KeyV','Ctrl+KeyX','Ctrl+KeyA','Ctrl+KeyZ','Ctrl+KeyY','Ctrl+KeyF','Ctrl+KeyS','Ctrl+KeyP','Ctrl+Tab','F5','F11','F12','F1'];
const comboId=key=>[key.ctrl&&'Ctrl',key.alt&&'Alt',key.shift&&'Shift',key.meta&&'Meta',key.code].filter(Boolean).join('+');
const comboName=key=>[key.ctrl&&'Ctrl',key.alt&&'Alt',key.shift&&'Shift',key.meta&&'Win',key.code.replace(/^Key|^Digit/,'').replace('Arrow','')].filter(Boolean).join('+');
const isModifierCode=code=>/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(code);
function keyOk(key){
  if(!key||typeof key.code!=='string'||['alt','ctrl','shift','meta'].some(name=>typeof key[name]!=='boolean'))return false;
  if(isModifierCode(key.code))return false;
  return (key.alt||key.ctrl||key.meta||/^F([1-9]|1[0-2])$/.test(key.code))&&!KEY_TAKEN.includes(comboId(key));
}
let keys=(()=>{
  const chosen={...KEY_DEFAULTS};
  try{const saved=JSON.parse(localStorage.getItem(KEY_STORE))||{};for(const name of Object.keys(chosen))if(keyOk(saved[name]))chosen[name]=saved[name];}catch{}
  // Two actions on one key would do only one of them.
  const seen=new Set();for(const name of Object.keys(chosen)){const id=comboId(chosen[name]);if(seen.has(id))chosen[name]=KEY_DEFAULTS[name];seen.add(id);}
  return chosen;
})();
// The right Alt key of many Windows keyboards is AltGr, which the browser reports as Ctrl+Alt: it counts as Alt here.
const pressedKey=event=>{const graph=Boolean(event.getModifierState?.('AltGraph'));return {code:event.code,alt:event.altKey||graph,ctrl:event.ctrlKey&&!graph,shift:event.shiftKey,meta:event.metaKey};};
const keyMatches=(event,key)=>comboId(pressedKey(event))===comboId(key);
function sendBackKey(target){(target||document.getElementById('reader-frame')?.contentWindow)?.postMessage({type:'distill-page-keys',keys},'*');}  // also called by page-edit.js when a page is ready
function saveKeys(){try{const changed=Object.fromEntries(Object.entries(keys).filter(([name,key])=>comboId(key)!==comboId(KEY_DEFAULTS[name])));if(Object.keys(changed).length)localStorage.setItem(KEY_STORE,JSON.stringify(changed));else localStorage.removeItem(KEY_STORE);}catch{}}
function setKey(name,key){keys={...keys,[name]:key};saveKeys();paintKeys();sendBackKey();}
const keyHint='Choose the button, then press the keys you want. It needs Alt, Ctrl or the Windows key (or is a function key), so it does not act while you type. Escape cancels.';
function paintKeys(){for(const {name} of KEY_ACTIONS){const button=document.getElementById(`key-${name}`);if(button&&button.getAttribute('aria-pressed')!=='true')button.textContent=comboName(keys[name]);}}
{
  const list=document.getElementById('keys-list');
  if(list)for(const {name,label} of KEY_ACTIONS){
    const row=document.createElement('div');
    row.innerHTML=`<label for="key-${name}"></label><div class="button-row"><button id="key-${name}" type="button" class="button secondary" aria-describedby="key-${name}-hint"></button><button id="key-${name}-reset" type="button" class="button quiet"></button></div><p id="key-${name}-hint" class="hint" aria-live="polite"></p>`;
    list.append(row);
    const button=row.querySelector(`#key-${name}`),hint=row.querySelector('.hint'),reset=row.querySelector(`#key-${name}-reset`);let listening=false;
    row.querySelector('label').textContent=label;hint.textContent=keyHint;reset.textContent=`Use ${comboName(KEY_DEFAULTS[name])}`;
    const say=text=>{hint.textContent=text;};
    const stop=()=>{listening=false;button.removeAttribute('aria-pressed');paintKeys();};
    button.addEventListener('click',()=>{listening=true;button.setAttribute('aria-pressed','true');button.textContent='Press the keys…';say('Press the keys you want now. Escape cancels.');});
    button.addEventListener('blur',()=>{if(listening){stop();say(keyHint);}});
    button.addEventListener('keydown',event=>{
      if(!listening||isModifierCode(event.code))return;  // wait for the key itself
      event.preventDefault();event.stopPropagation();
      if(event.code==='Escape'){stop();say(keyHint);return;}
      const key=pressedKey(event);
      if(!keyOk(key)){say(`${comboName(key)} cannot be used: it needs Alt, Ctrl or the Windows key, and Windows or the browser may already use it. Press other keys.`);return;}
      const other=KEY_ACTIONS.find(item=>item.name!==name&&comboId(keys[item.name])===comboId(key));
      if(other){say(`${comboName(key)} is already used for "${other.label}". Press other keys.`);return;}
      stop();setKey(name,key);say(`The shortcut is now ${comboName(key)}.`);
    });
    reset.addEventListener('click',()=>{stop();const other=KEY_ACTIONS.find(item=>item.name!==name&&comboId(keys[item.name])===comboId(KEY_DEFAULTS[name]));if(other){say(`${comboName(KEY_DEFAULTS[name])} is used for "${other.label}" now.`);return;}setKey(name,KEY_DEFAULTS[name]);say(`The shortcut is ${comboName(KEY_DEFAULTS[name])} again.`);});
  }
  paintKeys();
}
// With the focus in the window of the app, outside the reading frame, the key goes to the page, which keeps the places.
document.addEventListener('keydown',event=>{
  const view=document.getElementById('view-reader'),capturing=document.querySelector('#keys-list [aria-pressed="true"]');
  if(capturing||state.readerDeck||state.editing||!view||view.hidden)return;
  // Alt+Left and Alt+Right would leave the piece (they are the browser's back and forward): while it is read they walk the places
  // kept by the page instead. Alt+Left goes back beside the key chosen for it.
  const sideways=['Alt+ArrowLeft','Alt+ArrowRight'].includes(comboId(pressedKey(event)));
  if(sideways)event.preventDefault();
  const action=KEY_ACTIONS.find(item=>keyMatches(event,keys[item.name]))||(comboId(pressedKey(event))==='Alt+ArrowLeft'?KEY_ACTIONS[0]:null);if(!action)return;
  // Typing keeps the key. Alt with an arrow types nothing, so in a text box it still moves.
  const moves=/^Alt\+Arrow/.test(comboId(pressedKey(event)));
  if(event.target.closest?.(moves?'select, [contenteditable]:not([contenteditable=false])':'input, textarea, select, [contenteditable]:not([contenteditable=false])'))return;
  event.preventDefault();document.getElementById('reader-frame').contentWindow?.postMessage({type:'distill-page-act',action:action.name},'*');
});
