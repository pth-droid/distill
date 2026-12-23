/* Ask AI (change editor-finishing, M3): the workspace's side of the box in the deck editor and the page editor. The frame
   is sandboxed and only asks. This script makes the requests, takes the approval for a provider that may charge, follows
   the job and gives its answer to the frame. The answer stays in the job until Apply, so nothing is saved before that. */
const asking={phase:'',job:null,at:'',select:'',turn:0,paid:null};
const askRoute=part=>`/api/generations/${state.readerId}/ask${part}`;
const askEditing=()=>state.editing||pageEdit.on;
const askHolds=()=>asking.phase==='answer';
const tellAsk=message=>tellFrame({type:'distill-ask',...message});
const askStatus=()=>({running:'The AI is writing. Nothing is saved.',answer:'Read the new text, then choose Apply or Discard.',applying:'Applying the new text…'})[asking.phase]||'';
function askPhase(phase){asking.phase=phase;if(state.editing)editStatus();pageEditStatus();}
// What the editor holds and has not saved yet goes with the request.
const askWork=()=>{const edit=pageEdit.on?pageEdit.edit:state.edit;return pageEdit.on?{version:edit.version,changes:edit.changes,...(edit.toggled?{hidden:edit.hidden}:{})}:{version:edit.version,changes:edit.changes,removals:edit.removals||[],titles:edit.titles||{}};};
function askRefused(){
  const edit=pageEdit.on?pageEdit.edit:state.edit;
  if(asking.phase)return'The AI is already working on this piece.';
  if(state.adding)return'Slides are being added. Wait for them, or stop adding.';
  if(pic.phase==='running')return'A picture is being made. Wait for it, or stop it.';
  if(!edit.version||state.saving||state.structuring||pageEdit.busy)return'The editor is busy. Try again in a moment.';
  return edit.problem||edit.problems?.length?'Fix the text that the status line names first, then ask.':'';
}
// One request may charge: the person approves each one here, never in the frame.
function approveAsk(page){
  if(SUBSCRIPTION_PROVIDERS.includes(page?.provider)||state.settings?.preferences.allow_paid_llm)return Promise.resolve('free');
  $('ask-paid-text').textContent=`${page?.metadata?.provider_name||(page?providerName(page.provider):'The provider of this piece')} wrote this piece and will write the new text. The selected text and its source passages go to it, in at most three requests. Hosted providers may charge.`;
  $('ask-paid-dialog').returnValue='';$('ask-paid-dialog').showModal();
  return new Promise(resolve=>{asking.paid=resolve;});
}
// The box says what happens. A notice of earlier work (it stays 12 seconds) would lie over the status line; an error stays.
const quietNotice=()=>{if(!$('notice').classList.contains('error'))$('notice').hidden=true;};
async function startAsk(data){
  quietNotice();
  if(askHolds())asking.phase='';  // Try again: the answer that waited is dropped
  const refused=askRefused();if(refused){tellAsk({state:'refused',message:refused});return;}
  const turn=++asking.turn,mine=()=>turn===asking.turn;
  asking.at=String(data.at||'');asking.select=String(data.select||'');asking.job=null;asking.stop=false;askPhase('running');
  if(!deckPage())await loadRecent().catch(()=>{});  // a piece made a moment ago is not in the list yet
  if(!mine())return;const page=deckPage(),approved=await approveAsk(page);if(!mine())return;
  if(!approved||asking.stop){askPhase('');tellAsk({state:'stopped',quiet:!approved});return;}
  try{
    const {version,changes}=askWork();
    const {job}=await json(askRoute(''),{method:'POST',body:JSON.stringify({version,changes,fields:data.fields,paid_usage_approved:approved==='approved',...(data.quick?{quick:data.quick}:{request:data.request})})});
    if(!mine()){dropAsk(job.id);return;}
    asking.job=job.id;if(asking.stop)await stopAsk();
    for(let found=job;mine();found=await json(`/api/jobs/${asking.job}`)){
      if(found.state==='complete'&&!asking.stop){askPhase('answer');tellAsk({state:'answer',answer:found.progress?.answer||[]});return;}
      if(terminal.has(found.state)){askPhase('');tellAsk(found.state==='failed'&&!asking.stop?{state:'refused',message:found.error?.message||'The AI stopped. Nothing was changed.'}:{state:'stopped'});return;}
      tellAsk({state:'running',queued:found.state==='queued',paused:found.state==='waiting_for_quota'});
      await new Promise(wait=>setTimeout(wait,700));
    }
  }catch(error){if(mine()){if(asking.job)dropAsk(asking.job);askPhase('');tellAsk({state:'refused',message:error.message});}}
}
const dropAsk=job=>json(`/api/jobs/${job}/cancel`,{method:'POST'}).catch(()=>{});
async function stopAsk(){asking.stop=true;if(asking.job)await dropAsk(asking.job);}
async function applyAsk(){
  if(asking.phase!=='answer')return;const turn=asking.turn,work=askWork(),page=pageEdit.on,moved=Boolean(work.removals?.length);askPhase('applying');
  try{
    await json(askRoute('/apply'),{method:'POST',body:JSON.stringify({...work,job:asking.job})});
    if(turn!==asking.turn)return;asking.phase='';
    // A removal that went in too can change the place of the block, so the block is not selected again then.
    if(page){pageEdit.edit=blankPageEdit();swapFrame(`${pageRoute('edit')}?r=${Date.now()}`);pageEditStatus();pageNamed();}
    else editReload(asking.at,moved?'':asking.select);
    notice('AI text applied and saved. Undo takes it back.');
  }catch(error){if(turn===asking.turn){askPhase('');tellAsk({state:'refused',message:error.message});}}
}
async function acceptAsk(fields){
  const edit=pageEdit.on?pageEdit.edit:state.edit;
  if(asking.phase||!edit.version||state.saving||state.structuring||pageEdit.busy)return;
  try{const {version}=await json(askRoute('/accept'),{method:'POST',body:JSON.stringify({version:edit.version,fields})});edit.version=version;tellAsk({state:'accepted',version,fields});}
  catch(error){notice(error.message,true);}
}
// Edit mode ends or starts again: a request that still runs is stopped, and its answer is dropped.
function leaveAsk(){
  if(asking.phase==='running'&&asking.job)dropAsk(asking.job);
  asking.turn+=1;asking.phase='';asking.job=null;if($('ask-paid-dialog').open)$('ask-paid-dialog').close();
}
addEventListener('message',event=>{
  const data=event.data||{};if(event.source!==$('reader-frame').contentWindow||data.type!=='distill-ask'||!askEditing())return;
  if(data.act==='open')quietNotice();
  if(data.act==='ask'&&Array.isArray(data.fields))startAsk(data);
  if(data.act==='stop')stopAsk();
  if(data.act==='apply')applyAsk();
  if(data.act==='discard'&&asking.phase==='answer')askPhase('');
  if(data.act==='accept'&&Array.isArray(data.fields))acceptAsk(data.fields);
});
$('ask-paid-cancel').addEventListener('click',()=>$('ask-paid-dialog').close());
$('ask-paid-approve').addEventListener('click',()=>$('ask-paid-dialog').close('approved'));
$('ask-paid-dialog').addEventListener('close',()=>{const done=asking.paid;asking.paid=null;done?.($('ask-paid-dialog').returnValue);});
