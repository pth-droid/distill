/* Release copy and Reviewed (change editor-finishing, M4). A release copy leaves out the marks of the work on a piece;
   the engine draws it. Reviewed is a date that a person sets on a piece; the engine takes it away when the content changes. */
const blankRelease=()=>({release:false,reviewed:null,unfilled:[]});
let releaseState=blankRelease();
const reviewedDate=page=>page.metadata?.reviewed?.at||'';
function reviewedTag(page){const at=reviewedDate(page);return at?`<span class="tag reviewed">${icon('check')}Reviewed ${date(at)}</span>`:'';}
function reviewButton(page){const at=reviewedDate(page),label=at?`Take back Reviewed from ${page.title}`:`Mark ${page.title} as reviewed`;return`<button type="button" class="card-review" data-review="${page.id}" aria-pressed="${Boolean(at)}" aria-label="${escapeHTML(label)}" title="${at?'Reviewed. Click to take it back':'Mark as reviewed'}">${icon('check')}</button>`;}
const knownPieces=id=>[...state.library,...(state.recent||[])].filter(item=>item.id===id);
async function setReviewed(id,on){
  const {reviewed}=await json(`/api/generations/${id}/reviewed`,{method:'PUT',body:JSON.stringify({reviewed:on})});
  for(const page of knownPieces(id)){page.metadata={...page.metadata,reviewed};}
  return reviewed;
}
function paintReviewed(reviewed){
  const button=$('reader-reviewed');button.setAttribute('aria-pressed',String(Boolean(reviewed?.at)));
  button.title=reviewed?.at?'Click to take the reviewed state back':'Say that you checked this piece. A later change of its content ends the state';
  $('reader-reviewed-label').textContent=reviewed?.at?`Reviewed ${date(reviewed.at)}`:'Mark as reviewed';
}
// app.js and page-edit.js call this when a piece opens and when edit mode starts or ends. An edit can end the state, so it
// is read again.
async function reviewedShown(on){
  const id=state.readerId;$('reader-reviewed').hidden=!on;if(!on||!id)return;
  paintReviewed(knownPieces(id)[0]?.metadata?.reviewed);
  try{const {reviewed}=await json(`/api/generations/${id}/release`);if(state.readerId!==id)return;for(const page of knownPieces(id))page.metadata={...page.metadata,reviewed};paintReviewed(reviewed);}catch{}
}
$('reader-reviewed').addEventListener('click',async()=>{
  const button=$('reader-reviewed'),id=state.readerId;if(button.getAttribute('aria-busy'))return;button.setAttribute('aria-busy','true');
  try{const reviewed=await setReviewed(id,button.getAttribute('aria-pressed')!=='true');if(state.readerId===id)paintReviewed(reviewed);}
  catch(error){notice(error.message,true);}finally{button.removeAttribute('aria-busy');}
});
document.addEventListener('click',async event=>{
  const button=event.target.closest('[data-review]');if(!button||button.disabled)return;button.disabled=true;
  const id=button.dataset.review;
  try{
    await setReviewed(id,button.getAttribute('aria-pressed')!=='true');
    const page=knownPieces(id)[0],card=button.closest('.page-card');if(!page||!card)return;
    card.outerHTML=pageCard(page);const next=document.querySelector(`.page-card[data-card="${id}"]`);paintCovers(next);next.querySelector('[data-review]').focus();
  }catch(error){button.disabled=false;notice(error.message,true);}
});
// The export dialog. A page has one format, so the dialog then holds the switch alone.
const exportFormat=()=>state.readerDeck?radioValue('export-format'):'html';
async function askRelease(){
  const id=state.readerId;releaseState=blankRelease();
  // The last choice of this piece is known before the dialog opens, so the switch never changes under the hand.
  try{releaseState=await json(`/api/generations/${id}/release`);}catch{}
  if(state.readerId!==id||state.view!=='reader')return;
  $('export-release').checked=releaseState.release;
  openExportDialog();
}
function releaseSays(){
  const deck=state.readerDeck,format=exportFormat(),box=$('export-release-says');
  $('export-title').textContent=deck?'Export these slides':'Export this page';$('export-lede').hidden=!deck;$('export-format-group').hidden=!deck;
  $('export-release-hint').textContent=deck
    ?'Leaves out the marks “Added by the presenter” and the review notes. The limits slide and the status badges stay. Other notes stay in the presenter notes, which PDF and PNG do not have.'
    :'Leaves out the review notes. The limitations, the status badges and every other note stay.';
  const only=format!=='html'&&radioValue('export-slide')!=='all'?state.readerSlide||1:0,slides=new Map();
  for(const item of releaseState.unfilled)if(!only||item.slide===only)slides.set(item.slide,[...(slides.get(item.slide)||[]),`${item.what} “${item.text}”`]);
  const said=(releaseState.reviewed?.at?'':'<p>This piece is not marked as reviewed. You can still download it.</p>')
    +(slides.size?`<p>These texts of blank slides are not filled in, and they show in the copy:</p><ul>${[...slides].map(([slide,texts])=>`<li>Slide ${slide}: ${escapeHTML(texts.join(', '))}</li>`).join('')}</ul>`:'');
  box.innerHTML=said;box.hidden=!$('export-release').checked||!said;
}
async function saveRelease(){const response=await api(`/api/generations/${state.readerId}/export?release=true`);saveBlob(await response.blob(),response,'release.html');}
// The choice of a download is the one the dialog shows the next time for this piece. A choice that cannot be kept stops nothing.
function keepRelease(release){if(release!==releaseState.release)api(`/api/generations/${state.readerId}/release`,{method:'PUT',body:JSON.stringify({release})}).catch(()=>{});}
$('export-release').addEventListener('change',releaseSays);
