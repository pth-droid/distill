/* Keyboard shortcuts of the reading page (change back-and-forth reading). One shortcut for now: back to the place being read. It is
   kept in this browser (the app has no other place for a setting of the window), applies at once, and is told to the reading page,
   which is in a sandbox and hears keys only when it has the focus. With the focus in the window of the app, this script hears the key
   and tells the page. */
const BACK_DEFAULT={code:'Backspace',alt:true,ctrl:false,shift:false,meta:false},BACK_STORE='distill-key-back';
// Keys that belong to Windows, the browser or the window, or that a person needs for typing and moving.
const BACK_TAKEN=['Alt+ArrowLeft','Alt+ArrowRight','Alt+F4','Alt+Tab','Alt+Space','Alt+Home','Ctrl+KeyW','Ctrl+KeyT','Ctrl+KeyN','Ctrl+KeyR','Ctrl+KeyQ','Ctrl+KeyL','Ctrl+KeyC','Ctrl+KeyV','Ctrl+KeyX','Ctrl+KeyA','Ctrl+KeyZ','Ctrl+KeyY','Ctrl+KeyF','Ctrl+KeyS','Ctrl+KeyP','Ctrl+Tab','F5','F11','F12','F1'];
const comboId=key=>[key.ctrl&&'Ctrl',key.alt&&'Alt',key.shift&&'Shift',key.meta&&'Meta',key.code].filter(Boolean).join('+');
const comboName=key=>[key.ctrl&&'Ctrl',key.alt&&'Alt',key.shift&&'Shift',key.meta&&'Win',key.code.replace(/^Key|^Digit/,'').replace('Arrow','')].filter(Boolean).join('+');
function backKeyOk(key){
  if(!key||typeof key.code!=='string'||['alt','ctrl','shift','meta'].some(name=>typeof key[name]!=='boolean'))return false;
  if(/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(key.code))return false;
  return (key.alt||key.ctrl||key.meta||/^F([1-9]|1[0-2])$/.test(key.code))&&!BACK_TAKEN.includes(comboId(key));
}
let backKey=(()=>{try{const saved=JSON.parse(localStorage.getItem(BACK_STORE));if(backKeyOk(saved))return saved;}catch{}return BACK_DEFAULT;})();
function sendBackKey(target){(target||document.getElementById('reader-frame')?.contentWindow)?.postMessage({type:'distill-page-keys',back:backKey},'*');}
function paintBackKey(){const button=document.getElementById('key-back');if(button)button.textContent=comboName(backKey);}
function setBackKey(key){
  backKey=key;try{if(key===BACK_DEFAULT)localStorage.removeItem(BACK_STORE);else localStorage.setItem(BACK_STORE,JSON.stringify(key));}catch{}
  paintBackKey();sendBackKey();
}
{
  const button=document.getElementById('key-back'),hint=document.getElementById('key-back-hint');let listening=false;
  const say=text=>{hint.textContent=text;};
  const idle='Choose the button, then press the keys you want. It needs Alt, Ctrl or the Windows key (or is a function key), so it does not act while you type. Escape cancels.';
  const stop=()=>{listening=false;button.removeAttribute('aria-pressed');paintBackKey();};
  button?.addEventListener('click',()=>{listening=true;button.setAttribute('aria-pressed','true');button.textContent='Press the keys…';say('Press the keys you want now. Escape cancels.');});
  button?.addEventListener('blur',()=>{if(listening){stop();say(idle);}});
  button?.addEventListener('keydown',event=>{
    if(!listening)return;
    if(/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(event.code))return;  // wait for the key itself
    event.preventDefault();event.stopPropagation();
    if(event.code==='Escape'){stop();say(idle);return;}
    const key={code:event.code,alt:event.altKey,ctrl:event.ctrlKey,shift:event.shiftKey,meta:event.metaKey};
    if(!backKeyOk(key)){say(`${comboName(key)} cannot be used: it needs Alt, Ctrl or the Windows key, and Windows or the browser may already use it. Press other keys.`);return;}
    stop();setBackKey(key);say(`The shortcut is now ${comboName(key)}.`);
  });
  document.getElementById('key-back-reset')?.addEventListener('click',()=>{stop();setBackKey(BACK_DEFAULT);say('The shortcut is Alt+Backspace again.');});
  paintBackKey();
}
// With the focus in the window of the app, outside the reading frame, the key goes to the page, which keeps the places.
document.addEventListener('keydown',event=>{
  const view=document.getElementById('view-reader');
  if(document.activeElement?.id==='key-back'&&document.getElementById('key-back').getAttribute('aria-pressed')==='true')return;
  if(event.code!==backKey.code||event.altKey!==backKey.alt||event.ctrlKey!==backKey.ctrl||event.shiftKey!==backKey.shift||event.metaKey!==backKey.meta)return;
  if(state.readerDeck||state.editing||!view||view.hidden)return;
  event.preventDefault();document.getElementById('reader-frame').contentWindow?.postMessage({type:'distill-page-back'},'*');
});
