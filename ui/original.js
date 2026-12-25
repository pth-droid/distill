/* "Open the original" (change paper-profile, T5): the panel beside an open piece that was made from a PDF. It shows a page of
   the original as a picture, with the passages marked. In the app window only: the route of the engine is closed to a browser.
   The reader's frame only says which passages are meant (reader-original.js); this script checks the message, asks the engine
   and draws. The place of the marks is set by script, because the policy of the app has no styles in the markup. */
'use strict';
// Every word exists in English and in Vietnamese and is shown in the language of the interface (INTERFACE_LANGUAGE in app.js).
const ORIGINAL_TEXT={
  en:{title:'Original',page:(page,pages)=>`Original, page ${page} of ${pages}`,back:'Back to the page',close:'Close the original',previous:'Previous page',next:'Next page',
    loading:'The page of the original is being drawn…',picture:(page,name)=>`Page ${page} of ${name||'the original'}`,
    marked:pages=>pages.length>1?`The passage is on pages ${pages.join(', ')}.`:`The passage is on page ${pages[0]}.`,unmarked:'The passage is on this page. Its exact place is not known, so it is not marked.',
    saved:'The passage that is saved with this piece',
    not_kept:'The original PDF was not kept with this piece. A piece made from a PDF keeps it from this version of Distill on.',
    too_large:'The original PDF is over 50 MB, so no copy of it was kept.',
    gone:'The original PDF is not there any more. It was moved or deleted.',
    changed:'The PDF was changed after this piece was made, so its pages are not shown.',
    unreadable:'This page of the original PDF could not be drawn.',
    reader_missing:'The PDF reader is missing, so the original cannot be shown. Reinstall Distill.'},
  vi:{title:'Bản gốc',page:(page,pages)=>`Bản gốc, trang ${page} trên ${pages}`,back:'Quay lại bài',close:'Đóng bản gốc',previous:'Trang trước',next:'Trang sau',
    loading:'Đang vẽ trang của bản gốc…',picture:(page,name)=>`Trang ${page} của ${name||'bản gốc'}`,
    marked:pages=>pages.length>1?`Đoạn này nằm ở các trang ${pages.join(', ')}.`:`Đoạn này nằm ở trang ${pages[0]}.`,unmarked:'Đoạn này nằm ở trang này. Không rõ vị trí chính xác nên không đánh dấu được.',
    saved:'Đoạn đã lưu cùng bài',
    not_kept:'Tệp PDF gốc không được giữ cùng bài này. Bài làm từ PDF kể từ phiên bản này của Distill mới giữ tệp gốc.',
    too_large:'Tệp PDF gốc lớn hơn 50 MB nên không có bản sao nào được giữ.',
    gone:'Tệp PDF gốc không còn ở chỗ cũ. Tệp đã bị chuyển đi hoặc bị xóa.',
    changed:'Tệp PDF đã thay đổi sau khi làm bài này nên không hiển thị trang gốc.',
    unreadable:'Không vẽ được trang này của tệp PDF gốc.',
    reader_missing:'Thiếu bộ đọc PDF nên không hiển thị được bản gốc. Hãy cài lại Distill.'},
};
const originalWords=()=>ORIGINAL_TEXT[INTERFACE_LANGUAGE];
const ORIGINAL_ID=/^s\d{1,9}(\.p\d{3,})?$/,ORIGINAL_IDS=400;
// The panel covers the window up to this width (app.css has the same number).
const originalCovers=matchMedia('(max-width:1100px)');
const original={open:false,ids:[],token:0,page:0,pages:0};
const originalShown=()=>original.open;
const originalReader=()=>Boolean(window.distillDesktop&&state.readerId&&!state.readerDeck&&state.view==='reader'&&!pageEdit.on);

/** Shows a page of the original: the page of the first passage, or the given one. */
async function loadOriginal(page){
  const words=originalWords(),id=state.readerId,token=++original.token;
  const query=new URLSearchParams({ids:original.ids.join(','),language:INTERFACE_LANGUAGE,...(page?{page}:{})});
  $('original-panel').setAttribute('aria-busy','true');originalSteps();
  $('original-status').textContent=words.loading;
  let answer=null,problem='';
  try{answer=await json(`/api/generations/${id}/original?${query}`);}catch(error){problem=error.message;}
  // The person closed the panel, or asked for another page or passage, while this one was drawn.
  if(token!==original.token||!original.open)return;
  $('original-panel').removeAttribute('aria-busy');
  if(!answer){originalSteps();$('original-status').textContent='';$('original-problem').textContent=problem;$('original-problem').hidden=false;return;}
  paintOriginal(answer);
}
function originalSteps(){
  const busy=$('original-panel').hasAttribute('aria-busy');
  $('original-steps').hidden=!original.pages;
  // A button that is only busy keeps the focus: it is marked, not disabled.
  for(const [button,end] of [['original-previous',original.page<=1],['original-next',original.page>=original.pages]]){$(button).disabled=end&&!busy;$(button).setAttribute('aria-disabled',String(end||busy));}
}
function paintOriginal(answer){
  const words=originalWords(),ready=answer.state==='ready',sheet=$('original-sheet'),paper=$('original-paper');
  original.page=ready?answer.page:0;original.pages=ready?answer.pages:0;
  $('original-title').textContent=ready?words.page(answer.page,answer.pages):words.title;
  $('original-problem').hidden=ready;$('original-problem').textContent=ready?'':words[answer.state]||words.unreadable;
  const here=ready&&answer.marked.includes(answer.page);
  $('original-status').textContent=!ready||!answer.marked.length?'':here&&!answer.marks.length?words.unmarked:words.marked(answer.marked);
  $('original-saved').hidden=ready;
  $('original-passages').replaceChildren(...answer.passages.map(passage=>{
    const item=document.createElement('div'),place=document.createElement('p'),text=document.createElement('blockquote');
    place.className='hint';place.textContent=passage.place;text.textContent=passage.text;item.append(...(passage.place?[place]:[]),text);return item;}));
  sheet.hidden=!ready;paper.replaceChildren();originalSteps();
  if(!ready)return;
  const picture=new Image(answer.width,answer.height);picture.alt=words.picture(answer.page,answer.name);picture.src=answer.picture;
  paper.append(picture,...answer.marks.map(mark=>{
    const box=document.createElement('div');box.className='original-mark';
    for(const side of ['left','top','width','height'])box.style[side]=`${mark[side]*100}%`;
    return box;}));
  const first=paper.querySelector('.original-mark');
  sheet.scrollTop=first?Math.max(0,first.offsetTop-sheet.clientHeight/4):0;
  sheet.scrollLeft=first?Math.max(0,first.offsetLeft-16):0;
}
function openOriginal(ids){
  const words=originalWords();original.open=true;original.ids=ids;original.page=0;original.pages=0;
  $('original-panel').lang=INTERFACE_LANGUAGE;$('original-back-text').textContent=words.back;$('original-title').textContent=words.title;$('original-saved').textContent=words.saved;
  for(const [button,name] of [['original-close','close'],['original-previous','previous'],['original-next','next']])$(button).setAttribute('aria-label',words[name]);
  $('original-problem').hidden=true;$('original-saved').hidden=true;$('original-sheet').hidden=true;$('original-passages').replaceChildren();
  $('original-panel').hidden=false;$('reader-body').classList.add('with-original');document.body.classList.add('original-open');paintVideoPanel();
  $('original-title').focus({preventScroll:true});
  loadOriginal();
}
/** Closes the panel. `focus`: the person closed it, so the focus goes back to the button in the page that opened it. */
function closeOriginal(focus){
  if(!original.open)return;
  original.open=false;original.token+=1;original.ids=[];
  $('original-panel').hidden=true;$('original-panel').removeAttribute('aria-busy');$('original-paper').replaceChildren();$('original-passages').replaceChildren();
  $('reader-body').classList.remove('with-original');document.body.classList.remove('original-open');paintVideoPanel();
  if(focus)$('reader-frame').focus({preventScroll:true});
  tellFrame({type:'distill-original-closed',focus});
}
addEventListener('message',event=>{
  if(event.source!==$('reader-frame').contentWindow||!originalReader())return;const data=event.data||{};
  if(data.type==='distill-original-ready')tellFrame({type:'distill-original-on'});
  if(data.type==='distill-original-close')closeOriginal(true);
  if(data.type==='distill-original'&&Array.isArray(data.ids)&&data.ids.length&&data.ids.length<=ORIGINAL_IDS&&data.ids.every(id=>typeof id==='string'&&ORIGINAL_ID.test(id)))openOriginal(data.ids);
});
$('original-close').addEventListener('click',()=>closeOriginal(true));
$('original-back').addEventListener('click',()=>closeOriginal(true));
for(const [button,step] of [['original-previous',-1],['original-next',1]])$(button).addEventListener('click',()=>{const page=original.page+step;if(!$('original-panel').hasAttribute('aria-busy')&&page>=1&&page<=original.pages)loadOriginal(page);});
// The panel of the summary video and this one share a place: who asks for the video has it. The button opens a video panel
// that is closed (video.js), so it is closed when that click arrives there.
$('reader-video').addEventListener('click',()=>{if(original.open){video.open.set(state.readerId,false);closeOriginal(false);}},{capture:true});
document.addEventListener('keydown',event=>{
  if(!original.open||document.querySelector('dialog[open]'))return;
  if(event.key==='Escape'){event.preventDefault();closeOriginal(true);return;}
  // While the panel covers the window, the keyboard stays in it.
  if(event.key!=='Tab'||!originalCovers.matches)return;
  const stops=[...$('original-panel').querySelectorAll('button:not(:disabled),[tabindex="0"]')].filter(item=>item.offsetParent),at=stops.indexOf(document.activeElement);
  if(event.shiftKey?at<=0:at===stops.length-1){event.preventDefault();stops[event.shiftKey?stops.length-1:0].focus();}
});
