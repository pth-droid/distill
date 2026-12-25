/* Edit page: the interactive page in edit mode, in the reader's frame (change editor-finishing, M2). It uses the edit
   bar of the deck editor and nothing else of it: state.editing stays false, so the deck's handlers do nothing here.
   The frame is sandboxed; it reports its changes and its reading place, and this script makes the requests. */
// The last stop of a document. The sandboxed page cannot keep it, and the app has a new address at each start, so the library
// keeps it with the piece (last_stop.rs). While the person scrolls there is at most one write a second, with the newest stop.
const stopWaits=new Map(),stopRoute=id=>`/api/generations/${id}/last-stop`;
let stopWriting=false;
const writeStop=(id,stop,more)=>json(stopRoute(id),{method:'PUT',body:JSON.stringify({stop}),...more}).catch(()=>{});  // a lost place is no reason to disturb the person
async function keepStop(id,stop){
  stopWaits.set(id,stop);if(stopWriting)return;stopWriting=true;
  while(stopWaits.size){const [piece,newest]=stopWaits.entries().next().value;stopWaits.delete(piece);const pause=new Promise(done=>setTimeout(done,1000));await writeStop(piece,newest);await pause;}
  stopWriting=false;
}
// The window closes: what still waits goes now.
addEventListener('pagehide',()=>{for(const [id,stop] of stopWaits)writeStop(id,stop,{keepalive:true});stopWaits.clear();});
// Only a page that is opened anew offers its last stop; one that is drawn again goes back to its place.
async function offerStop(frame){
  const id=state.readerId;let stop=null;
  const kept=await json(stopRoute(id)).catch(()=>({})),level=levelKept.get(id)??kept.level??null;
  if(!pageEdit.place)stop=stopWaits.get(id)??kept.stop??null;
  if(state.readerId===id&&!state.readerDeck)frame.postMessage({type:'distill-page-last',stop,...(level?{level}:{})},'*');
}
// The reading level of a paper with a digest is kept beside the last stop. The newest choice also stands here, for a page that
// is drawn again before it is written.
const levelKept=new Map();
function keepLevel(id,level){levelKept.set(id,level);json(stopRoute(id),{method:'PUT',body:JSON.stringify({level}),keepalive:true}).catch(()=>{});}
const pageEdit={on:false,edit:null,place:null,busy:false};
const blankPageEdit=()=>({version:'',changes:[],hidden:null,toggled:0,problem:null});
const pageChanges=()=>pageEdit.on?pageEdit.edit.changes.length+pageEdit.edit.toggled:0;
const pageRoute=part=>`/api/generations/${state.readerId}/page/${part}`;
// app.js calls this when it opens a saved page or deck.
function pageOpened(){closeOriginal(false);leaveAsk();pageEdit.on=false;pageEdit.edit=null;pageEdit.place=null;$('page-edit').hidden=Boolean(state.readerDeck);}
function pageEditMode(on){
  closeOriginal(false);leaveAsk();pageEdit.on=on;pageEdit.edit=blankPageEdit();state.edit=blankEdit(1);
  $('edit-bar').hidden=!on;$('edit-add-stop').hidden=true;$('page-edit').hidden=on;$('reader-export').hidden=on;reviewedShown(!on);paintVideoPanel();if(!on)loadPieceVideo();
  $('reader-frame').src=`${pageRoute(on?'edit':'reading')}?r=${Date.now()}`;pageEditStatus();
}
async function editPage(){
  const button=$('page-edit');button.disabled=true;
  // A page whose records are gone answers with a message; it then stays open for reading.
  try{await api(pageRoute('edit'));pageEditMode(true);}catch(error){notice(error.message,true);}finally{button.disabled=false;}
}
function pageEditStatus(){
  if(!pageEdit.on)return;const {problem}=pageEdit.edit,count=pageChanges();
  $('edit-status').textContent=askStatus()?askStatus():problem?`${problem.where}: ${problem.problem==='empty'?'a text is empty. Type it, or press Esc in it to put it back.':`a text is too long, ${problem.length} of ${problem.limit} characters.`}`
    :count?`${count} ${count===1?'change':'changes'} not saved yet.`:'Click a text to change it, or hide a part with its eye button. Select an idea to change its texts.';
  $('edit-status').classList.toggle('error',Boolean(problem));
  $('edit-save').disabled=!count||Boolean(problem)||pageEdit.busy||Boolean(asking.phase);
}
function leavePageEdit(){
  if(!pageEdit.on)return true;
  if((pageChanges()||askHolds())&&!confirm(askHolds()?'Discard the new text of the AI and your changes that are not saved?':'Discard your changes to this page?')){history.replaceState(null,'','#reader');return false;}
  pageEditMode(false);return true;
}
// The library names a page by the page's own title, so a save or a step can change the name in the reader's header.
async function pageNamed(){
  const id=state.readerId;await loadRecent();const saved=(state.recent||[]).find(item=>item.id===id);if(!saved)return;
  state.library.forEach(item=>{if(item.id===id)item.title=saved.title;});
  if(state.readerId===id)$('reader-title').textContent=saved.title;
}
async function savePageEdit(){
  const {edit}=pageEdit;if(!pageEdit.on||!pageChanges()||edit.problem||pageEdit.busy||asking.phase)return;
  pageEdit.busy=true;pageEditStatus();
  try{await json(pageRoute('edits'),{method:'PUT',body:JSON.stringify({version:edit.version,changes:edit.changes,...(edit.toggled?{hidden:edit.hidden}:{})})});pageEditMode(false);notice('Page saved.');pageNamed();}
  catch(error){notice(error.message,true);}finally{pageEdit.busy=false;pageEditStatus();}
}
async function stepPageEdit(step){
  const {edit}=pageEdit,count=pageChanges();if(pageEdit.busy||asking.phase||!edit.version)return;
  if(count&&!confirm(`${step==='undo'?'Undo':'Redo'} drops the ${count} ${count===1?'change':'changes'} you have not saved. Continue?`))return;
  pageEdit.busy=true;pageEditStatus();
  try{await json(pageRoute('step'),{method:'POST',body:JSON.stringify({version:edit.version,step})});pageEdit.edit=blankPageEdit();swapFrame(`${pageRoute('edit')}?r=${Date.now()}`);notice(step==='undo'?'Undone.':'Redone.');pageNamed();}
  catch(error){notice(error.message,true);}finally{pageEdit.busy=false;pageEditStatus();}
}
addEventListener('message',event=>{
  if(event.source!==$('reader-frame').contentWindow||state.readerDeck)return;const data=event.data||{};
  if(data.type==='distill-page-ready')offerStop(event.source);
  if(data.type==='distill-page-stop'&&Number.isInteger(data.stop)&&data.stop>0&&data.stop<100)keepStop(state.readerId,data.stop);
  if(data.type==='distill-page-level'&&['essence','main','detail'].includes(data.level))keepLevel(state.readerId,data.level);
  if(data.type==='distill-page-ready'&&pageEdit.place)event.source.postMessage({type:'distill-page-go',place:pageEdit.place},'*');
  if(data.type==='distill-page-place'&&data.place)pageEdit.place=data.place;
  if(!pageEdit.on)return;
  if(data.type==='distill-page-edit'&&Array.isArray(data.changes)){pageEdit.edit={version:String(data.version||''),changes:data.changes,hidden:Array.isArray(data.hidden)?data.hidden:null,toggled:Array.isArray(data.hidden)?Number(data.toggled)||0:0,problem:data.problem||null};pageEditStatus();}
  if(data.type==='distill-page-note')notice(String(data.message||''),true);
  if(data.type==='distill-page-step'&&['undo','redo'].includes(data.step))stepPageEdit(data.step);
});
$('page-edit').addEventListener('click',editPage);
$('edit-cancel').addEventListener('click',leavePageEdit);
$('edit-save').addEventListener('click',savePageEdit);
addEventListener('beforeunload',event=>{if(pageChanges())event.preventDefault();});
// Back-and-forth reading: Alt+B with the focus in the window of the app goes to the page, which keeps the places (reader-route.js).
document.addEventListener('keydown',event=>{if(event.code!=='KeyB'||!event.altKey||event.ctrlKey||event.metaKey||event.shiftKey||state.readerDeck||state.editing||!document.getElementById('view-reader')||document.getElementById('view-reader').hidden)return;event.preventDefault();$('reader-frame').contentWindow?.postMessage({type:'distill-page-back'},'*');});
