/* Local workspace. The saved reader is a separate, sandboxed document. */
'use strict';
const $ = (id) => document.getElementById(id);
const token = document.querySelector('meta[name="distill-token"]').content;
const state = {queue:[], view:'new', input:'youtube', output:'page', look:'forest', recording:'meeting', paper:'auto', jobs:[], library:[], selectedJob:null, settings:null, busy:false, noticeTimer:null,generationInfo:{}};
const labels = {queued:'Queued',retrieving:'Retrieving captions',awaiting_approval:'Needs approval',transcribing:'Transcribing audio',analyzing:'Analyzing ideas',selecting_visuals:'Choosing visuals',validating:'Checking evidence',rendering:'Saving page',complete:'Ready',waiting_for_quota:'Waiting to retry',failed:'Stopped',cancelled:'Cancelled',joined_wait:'Waiting for the other files',joined:'Joined into one page'};
const terminal = new Set(['complete','failed','cancelled','joined']);
const active = new Set(['queued','retrieving','transcribing','analyzing','selecting_visuals','validating','rendering','waiting_for_quota']);
const escapeHTML = (value) => String(value ?? '').replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
const date = (value) => new Date(value).toLocaleDateString(undefined,{month:'short',day:'numeric',year:'numeric'});
// Adding slides to a deck runs in the same queue, in fewer steps of its own.
const ADD_LABELS = {retrieving:'Starting',analyzing:'Reading the slides',validating:'Checking slides',rendering:'Writing slides',complete:'Slides added'};
const isSlideAdd = job => job.input?.kind === 'slide_add';
// Ask AI on a selection (ask-ai.js) runs there too. Its answer is read in the editor, so the server lists only a request
// that waits, runs or failed.
const ASK_LABELS = {retrieving:'Starting',analyzing:'Writing the new text',validating:'Checking the new text'};
const isAsk = job => job.input?.kind === 'text_ask';
const jobLabel = job => (isDocumentJob(job) && DOCUMENT_LABELS[job.state]) || (isVideoJob(job) ? videoLabel(job) : (isSlideAdd(job) && ADD_LABELS[job.state]) || (isAsk(job) && ASK_LABELS[job.state]) || labels[job.state] || job.state);
const stageBadge = (job) => `<span class="badge ${job.state === 'failed' ? 'error' : ['awaiting_approval','waiting_for_quota','joined_wait'].includes(job.state) ? 'warning' : job.state === 'complete' ? 'ok' : active.has(job.state) ? 'live' : ''}">${escapeHTML(jobLabel(job))}</span>`;
// Icons come from the sprite in index.html. Covers give each source its own patch of the terrain in one of six tints,
// chosen from its id; the CSP blocks style attributes in markup, so the offsets are set through the CSSOM.
const icon = (name) => `<svg aria-hidden="true"><use href="#i-${name}"/></svg>`;
function seed(text){let hash=2166136261;for(const char of String(text))hash=Math.imul(hash^char.charCodeAt(0),16777619);return hash>>>0;}
const coverTint = (id) => `cover t${seed(id)%6}`;
function paintCovers(root){root.querySelectorAll('[data-seed]').forEach(item=>{const hash=seed(item.dataset.seed);item.style.setProperty('--mx',`${hash%100}%`);item.style.setProperty('--my',`${(hash>>>7)%100}%`);item.style.setProperty('--gx',`${20+(hash>>>14)%60}%`);item.style.setProperty('--gy',`${(hash>>>20)%50}%`);});}

async function api(path, options={}) {
  const headers = {'x-distill':token, ...options.headers};
  if (options.body && !(options.body instanceof FormData)) headers['Content-Type']='application/json';
  const response=await fetch(path,{...options,headers});
  if(!response.ok){let message='The request could not finish. Try again.',fields=null,code='';try{const body=await response.json();message=typeof body.detail==='string'?body.detail:message;fields=body.fields||null;code=typeof body.code==='string'?body.code:'';}catch{}const error=new Error(message);error.status=response.status;error.fields=fields;error.code=code;throw error;}
  return response;
}
async function json(path,options){return(await api(path,options)).json();}
function notice(message,error=false){clearTimeout(state.noticeTimer);$('notice').textContent=message;$('notice').classList.toggle('error',error);$('notice').hidden=false;state.noticeTimer=setTimeout(()=>$('notice').hidden=true,12000);}
function formError(message){$('new-error').textContent=message;$('new-error').hidden=!message;if(!message)$('video-url').removeAttribute('aria-invalid');}
// Settings has sub-routes: #settings/looks shows that section's card alone, #settings/looks/forest opens that look's editor (looks.js).
// The app's own yes-or-no question (the box of confirm() is drawn by Windows). One at a time; Esc means no.
let sureAnswer=null;
function settleSure(yes){const answer=sureAnswer;sureAnswer=null;if($('confirm-dialog').open)$('confirm-dialog').close();answer?.(yes);}
function askSure(title,text,yes,no='Cancel'){settleSure(false);$('confirm-title').textContent=title;$('confirm-text').textContent=text;$('confirm-yes').textContent=yes;$('confirm-no').textContent=no;$('confirm-dialog').showModal();$('confirm-no').focus();return new Promise(resolve=>{sureAnswer=resolve;});}
$('confirm-yes').addEventListener('click',()=>settleSure(true));
$('confirm-no').addEventListener('click',()=>settleSure(false));
// The close event comes late: it must not answer a question that was opened after it.
$('confirm-dialog').addEventListener('close',()=>{if(!$('confirm-dialog').open)settleSure(false);});
function setView(route,updateHash=true){const [name,part,look]=String(route||'').split('/');const view=['library','new','jobs','reader','settings'].includes(name)?name:'new';const editing=view==='settings'&&part==='looks'&&Boolean(look);const again=()=>setView(route);if(!editing&&typeof leaveLook==='function'&&!leaveLook(again))return;if(view!=='reader'&&!leaveEdit(again))return;if(view!=='reader'&&typeof leavePageEdit==='function'&&!leavePageEdit(again))return;state.view=view;if(view!=='reader'){$('video-player').pause();if(typeof closeOriginal==='function')closeOriginal(false);}document.querySelectorAll('.view').forEach(item=>item.hidden=item.id!==`view-${editing?'look':view}`);document.querySelectorAll('[data-view].nav-item').forEach(item=>{const on=item.dataset.view===view;item.classList.toggle('active',on);if(on)item.setAttribute('aria-current','page');else item.removeAttribute('aria-current');});if(updateHash)keepAddress(`#${editing?`settings/looks/${look}`:view==='settings'&&part?`settings/${part}`:view==='reader'&&state.readerId?`reader/${state.readerId}`:view}`);if(view==='library')loadLibrary().catch(error=>notice(error.message,true));if(view==='new'){loadRecent();if(state.settings)loadVideoInfo();}if(view==='jobs')refreshJobs().catch(error=>notice(error.message,true));if(view==='settings'&&!editing)showSection(part);scrollTo({top:0});if(view==='new'&&state.input==='youtube')$('video-url').focus({preventScroll:true});if(editing&&typeof openLookEditor==='function')openLookEditor(look);}
function inputMode(mode){state.input=mode==='youtube'?'youtube':'file';renderLobe();document.querySelectorAll('[data-input]').forEach(item=>{item.classList.toggle('active',item.dataset.input===state.input);item.setAttribute('aria-pressed',String(item.dataset.input===state.input));});$('youtube-fields').hidden=state.input!=='youtube';$('import-fields').hidden=state.input==='youtube';$('video-url').required=state.input==='youtube';$('source-file').required=state.input!=='youtube';$('source-file').accept=acceptOf();fileFields();$('existing-result').hidden=true;formError('');}
// The kinds of local file come from the engine's one format list (GET /api/formats, change local-sources).
const acceptOf=()=>(state.formats||[]).map(item=>item.ext).join(',');
let formatsReady;
async function loadFormats(){try{const list=await json('/api/formats');state.formats=list.formats;state.refused=list.refused||[];}catch(error){state.formats=[];state.refused=[];}$('source-file').accept=acceptOf();renderColumns();}
// Change local-sources: words of the local-file parts (drop zone, audio track), in the language of the Settings like the
// picture card. Language names are shown with the code the file gives (ISO 639-2), so an unknown code still reads.
const LOCAL_TEXT={
  en:{tabYoutube:'YouTube link',tabFile:'File',zoneTitle:'Drop files here, or choose them',zoneOver:'Drop to choose',zoneNote:'Add several files: one page each, or join recordings into one.',limitDesktop_audio:'Up to 6 hours',limitDesktop_video:'Up to 6 hours',limitDesktop_document:'Up to 300 MB',limitBrowser_audio:'Up to 1 GB',limitBrowser_video:'Up to 1 GB',limitBrowser_document:'Up to 20 MB',column_audio:'Audio',column_video:'Video',column_document:'Documents',kind_audio:'Audio',kind_video:'Video',kind_transcript:'Transcript',kind_document:'Document',helpDocumentDesktop:'PDF, Word (.docx), web page (.html, .htm) or Markdown file, up to 300 MB (50 MB for a web page or Markdown). Only the text is read: pictures and charts are left out. A document has no timestamps.',helpDocumentBrowser:'PDF, Word (.docx), web page (.html, .htm) or Markdown file, up to 20 MB. Only the text is read: pictures and charts are left out. A document has no timestamps.',changeFile:'Change file',chosenLabel:'Chosen file',unsupported:list=>`This kind of file is not supported. Choose one of these: ${list}.`,batchTitle:n=>`${n} files`,batchRemove:name=>`Remove ${name}`,batchTooMany:max=>`Up to ${max} files at a time. Choose fewer files.`,batchSkipped:names=>`Skipped, because the kind is not supported: ${names}.`,batchNote:n=>`Each file becomes its own page, made one after another in the background. Your answer on AI usage applies to all ${n}.`,batchEstimate:(n,time)=>`${n} files · ${time} in all until the pages are ready`,dropFailed:'The dropped file could not be read. Choose it with the picker instead.',chooseFirst:'Choose a source file.',
   joinLabel:'Join into one page (one chapter for each file)',joinNote:n=>`The ${n} files become one page, one chapter for each, in the order below. Nothing is analysed until the last file is ready.`,joinNamed:'The order follows the numbers in the file names. Check it before you start.',joinUnsure:'The file names do not say which comes first, so they are sorted by name. Check the order before you start.',joinNeeds:'Only recordings, videos and transcripts with times can be joined, 2 to 12 files.',joinUp:name=>`Move ${name} up`,joinDown:name=>`Move ${name} down`,joinExists:name=>`${name} is already in your library as a page of its own, so the files cannot be joined. Remove it from the list, or turn off joining.`,joinStopped:'Joining stopped before the page was made. The files that were saved were cancelled.',joinSaved:n=>`1 page from ${n} files is being made. Completed work will be kept if processing stops.`,track:'Audio track',trackNumber:n=>`Track ${n}`,noLanguage:'no language named in the file',mono:'mono',stereo:'stereo',channels:n=>`${n} channels`,isDefault:'default',trackHint:'The transcript is made from this track only.'},
  vi:{tabYoutube:'Liên kết YouTube',tabFile:'Tệp',zoneTitle:'Thả tệp vào đây, hoặc bấm để chọn',zoneOver:'Thả tệp để chọn',zoneNote:'Nhiều tệp: mỗi tệp một trang, hoặc gộp các bản ghi thành một.',limitDesktop_audio:'Tối đa 6 giờ',limitDesktop_video:'Tối đa 6 giờ',limitDesktop_document:'Tối đa 300 MB',limitBrowser_audio:'Tối đa 1 GB',limitBrowser_video:'Tối đa 1 GB',limitBrowser_document:'Tối đa 20 MB',column_audio:'Âm thanh',column_video:'Video',column_document:'Tài liệu',kind_audio:'Âm thanh',kind_video:'Video',kind_transcript:'Bản chép lời',kind_document:'Tài liệu',helpDocumentDesktop:'Tệp PDF, Word (.docx), trang web (.html, .htm) hoặc Markdown, tối đa 300 MB (trang web và Markdown tối đa 50 MB). Chỉ đọc phần chữ: hình ảnh và biểu đồ bị bỏ qua. Tài liệu không có mốc thời gian.',helpDocumentBrowser:'Tệp PDF, Word (.docx), trang web (.html, .htm) hoặc Markdown, tối đa 20 MB. Chỉ đọc phần chữ: hình ảnh và biểu đồ bị bỏ qua. Tài liệu không có mốc thời gian.',changeFile:'Đổi tệp',chosenLabel:'Tệp đã chọn',unsupported:list=>`Loại tệp này chưa được hỗ trợ. Hãy chọn một trong các loại: ${list}.`,batchTitle:n=>`${n} tệp`,batchRemove:name=>`Bỏ ${name}`,batchTooMany:max=>`Mỗi lần tối đa ${max} tệp. Hãy chọn ít tệp hơn.`,batchSkipped:names=>`Đã bỏ qua vì chưa hỗ trợ loại tệp này: ${names}.`,batchNote:n=>`Mỗi tệp thành một trang riêng, làm lần lượt ở nền. Lựa chọn về dùng AI của bạn áp dụng cho cả ${n} tệp.`,batchEstimate:(n,time)=>`${n} tệp · tổng cộng ${time} cho đến khi các trang sẵn sàng`,dropFailed:'Không đọc được tệp vừa thả. Hãy chọn tệp bằng nút chọn tệp.',chooseFirst:'Hãy chọn một tệp nguồn.',
   joinLabel:'Gộp thành một trang (mỗi tệp là một chương)',joinNote:n=>`${n} tệp thành một trang, mỗi tệp một chương, theo thứ tự bên dưới. Chưa phân tích gì cho đến khi tệp cuối sẵn sàng.`,joinNamed:'Thứ tự theo số trong tên tệp. Hãy kiểm tra trước khi bắt đầu.',joinUnsure:'Tên tệp không cho biết tệp nào đứng trước, nên đang xếp theo tên. Hãy kiểm tra thứ tự trước khi bắt đầu.',joinNeeds:'Chỉ gộp được ghi âm, video và bản chép lời có mốc thời gian, từ 2 đến 12 tệp.',joinUp:name=>`Đưa ${name} lên`,joinDown:name=>`Đưa ${name} xuống`,joinExists:name=>`${name} đã có trong thư viện thành một trang riêng nên chưa gộp được. Hãy bỏ tệp này khỏi danh sách, hoặc tắt gộp.`,joinStopped:'Việc gộp dừng lại trước khi tạo trang. Các tệp đã lưu đã được hủy.',joinSaved:n=>`Đang tạo 1 trang từ ${n} tệp. Công việc đã xong sẽ được giữ nếu xử lý bị dừng.`,track:'Bản âm thanh',trackNumber:n=>`Bản ${n}`,noLanguage:'tệp không ghi ngôn ngữ',mono:'mono',stereo:'stereo',channels:n=>`${n} kênh`,isDefault:'mặc định',trackHint:'Bản chép lời chỉ được làm từ bản âm thanh này.'},
};
// Owner decision Q-01 (2026-12-11): the interface stays in English like the rest of the page; the Settings language is the
// language of the explanations, not of the interface. The vi words stay here for a later interface-language setting.
const INTERFACE_LANGUAGE='en';
const localText=key=>LOCAL_TEXT[INTERFACE_LANGUAGE][key];
const LANGUAGE_NAMES={vie:['Vietnamese','Tiếng Việt'],eng:['English','Tiếng Anh'],fra:['French','Tiếng Pháp'],fre:['French','Tiếng Pháp'],deu:['German','Tiếng Đức'],ger:['German','Tiếng Đức'],spa:['Spanish','Tiếng Tây Ban Nha'],jpn:['Japanese','Tiếng Nhật'],kor:['Korean','Tiếng Hàn'],zho:['Chinese','Tiếng Trung'],chi:['Chinese','Tiếng Trung'],rus:['Russian','Tiếng Nga'],tha:['Thai','Tiếng Thái']};
function trackLabel(track){const english=INTERFACE_LANGUAGE==='en';const code=track.language;const name=code&&LANGUAGE_NAMES[String(code).toLowerCase()];const language=code?`${name?name[english?0:1]:code} (${code})`:localText('noLanguage');const layout=track.layout==='mono'||track.channels===1?localText('mono'):track.layout==='stereo'||track.channels===2?localText('stereo'):track.channels?localText('channels')(track.channels):'';return [language,layout].filter(Boolean).join(', ')+(track.title?` · ${track.title}`:'');}
// One track: one line. Two or more: one choice, the track the file marks default chosen first (the engine sends it).
function trackMarkup(job){const tracks=job.input?.audio_tracks||[];if(!tracks.length)return'';if(tracks.length===1)return`<p class="track-line">${escapeHTML(localText('track'))}: ${escapeHTML(trackLabel(tracks[0]))}</p>`;const chosen=Number(job.input.audio_track)||0;return`<div class="track-choice"><label for="audio-track">${escapeHTML(localText('track'))}</label><select id="audio-track" aria-describedby="audio-track-hint">${tracks.map(track=>`<option value="${Number(track.index)}"${Number(track.index)===chosen?' selected':''}>${escapeHTML(localText('trackNumber')(Number(track.index)+1))} · ${escapeHTML(trackLabel(track))}${track.default?` · ${escapeHTML(localText('isDefault'))}`:''}</option>`).join('')}</select><p id="audio-track-hint" class="hint">${escapeHTML(localText('trackHint'))}</p></div>`;}
// The drop zone (change local-sources, spec 4 points 1 to 3). In the Distill window the engine opens the picker and
// the shell passes a dropped file to the engine; the page only ever holds a handle. In an ordinary browser the page's
// own file field and the upload of today are used. Two or more files, or a kind not in the list, send nothing.
const BATCH_MAX=20;
const batchRoutes=()=>state.queue.map(item=>item.route);
const sourceRoute=(item=state.chosen||state.queue[0])=>state.input==='youtube'?'youtube':item?.route==='transcript'?'transcript':item?.route==='document'?'document':'audio';
function applyLocalText(){document.querySelectorAll('[data-local-text]').forEach(item=>{item.textContent=localText(item.dataset.localText);});$('drop-zone-limit').textContent=localText('zoneNote');renderColumns();showChosen();}
function renderColumns(){const list=state.formats||[];$('drop-zone-kinds').innerHTML=['audio','video','document'].map(column=>`<span class="drop-column" data-column="${column}"><span class="drop-column-head"><span class="drop-column-name">${escapeHTML(localText('column_'+column))}</span><span class="drop-column-limit">${escapeHTML(localText((window.distillDesktop?'limitDesktop_':'limitBrowser_')+column))}</span></span><span class="drop-kinds">${escapeHTML(list.filter(item=>item.column===column&&item.ext!=='.htm').map(item=>item.ext).join(' '))}</span></span>`).join('');}
const refusedMessage=name=>{const ext=(String(name).match(/\.[^.\\/]+$/)||[''])[0].toLowerCase();return((state.refused||[]).find(item=>item.ext===ext)||{}).message;};
const formatOf=name=>{const ext=(String(name).match(/\.[^.\\/]+$/)||[''])[0].toLowerCase();return(state.formats||[]).find(item=>item.ext===ext);};
const sizeText=bytes=>bytes>=1e9?`${(bytes/1e9).toFixed(2)} GB`:bytes>=1e6?`${(bytes/1e6).toFixed(1)} MB`:`${Math.max(1,Math.round(bytes/1e3))} KB`;
function refuseFile(message){state.chosen=null;state.queue=[];$('source-file').value='';showChosen();formError(message);}
const unsupportedMessage=()=>localText('unsupported')((state.formats||[]).map(item=>item.ext).join(', '));
// A file can be chosen before the list of kinds is there; it is judged when the list arrives.
async function chooseUpload(file){if(!state.formats)await formatsReady;const format=formatOf(file.name);if(!format)return refuseFile(refusedMessage(file.name)||unsupportedMessage());state.queue=[];state.chosen={name:file.name,size:file.size,kind:format.kind,route:format.route,file};showChosen();formError('');}
function chooseHandle(info){if(!info.route)return refuseFile(refusedMessage(info.name)||unsupportedMessage());state.queue=[];state.chosen={name:info.name,size:info.size,kind:info.kind,route:info.route,handle:info.id};showChosen();formError('');}
// Several files at once: each supported one waits in the queue and becomes its own page. One file left is the ordinary single choice.
function chooseMany(items,skipped){const seen=new Set();items=items.filter(item=>{const key=item.handle||`${item.name}|${item.size}`;if(seen.has(key))return false;seen.add(key);return true;});if(!items.length)return refuseFile(refusedMessage(skipped[0])||unsupportedMessage());if(items.length>BATCH_MAX)return refuseFile(localText('batchTooMany')(BATCH_MAX));if(items.length===1){state.queue=[];state.chosen=items[0];}else{state.chosen=null;state.queue=items;}showChosen();formError(skipped.length?localText('batchSkipped')(skipped.join(', ')):'');}
async function chooseUploads(files){if(files.length===1)return chooseUpload(files[0]);if(!state.formats)await formatsReady;const items=[],skipped=[];for(const file of files){const format=formatOf(file.name);if(format)items.push({name:file.name,size:file.size,kind:format.kind,route:format.route,file});else skipped.push(file.name);}chooseMany(items,skipped);}
async function chooseHandles(ids){const items=[],skipped=[];for(const id of ids){if(!/^[0-9a-f]{32}$/.test(String(id)))return refuseFile(localText('dropFailed'));let info=null;for(let attempt=0;attempt<40&&!info;attempt++){const response=await fetch(`/api/local-files/${id}`,{method:'POST',headers:{'x-distill':token,'Content-Type':'application/json'},body:'{}'}).catch(()=>null);if(response&&response.ok)info=await response.json();else if(response&&response.status!==404){let detail=localText('dropFailed');try{detail=(await response.json()).detail||detail;}catch{}return refuseFile(detail);}else await new Promise(done=>setTimeout(done,50));}if(!info)return refuseFile(localText('dropFailed'));if(info.route)items.push({name:info.name,size:info.size,kind:info.kind,route:info.route,handle:info.id});else skipped.push(info.name);}chooseMany(items,skipped);}
function showChosen(){const chosen=state.chosen,queue=state.queue,any=Boolean(chosen)||queue.length>0;$('drop-zone').hidden=any;$('chosen-file').hidden=!any;renderBatchList();if(chosen){$('chosen-name').textContent=chosen.name;$('chosen-facts').textContent=`${sizeText(chosen.size)} · ${localText('kind_'+chosen.kind)}`;}else if(queue.length){$('chosen-name').textContent=localText('batchTitle')(queue.length);$('chosen-facts').textContent=sizeText(queue.reduce((sum,item)=>sum+item.size,0));}else paperMode('auto');fileFields();}
const JOIN_MAX=12;
const joinable=()=>state.queue.length>=2&&state.queue.length<=JOIN_MAX&&state.queue.every(item=>item.route==='audio'||item.route==='transcript');
const byName=(a,b)=>a.name.localeCompare(b.name,undefined,{numeric:true,sensitivity:'base'});
const numbersOf=item=>(item.name.match(/\d+/g)||[]).map(Number);
// When the numbers in the names tell the order (every name has numbers, all different) they decide; a letter before the number does not.
const byNumber=(a,b)=>{const x=numbersOf(a),y=numbersOf(b);for(let i=0;i<Math.max(x.length,y.length);i++){const d=(x[i]??-1)-(y[i]??-1);if(d)return d;}return byName(a,b);};
// Honest about the order: only a number in every name, all different, counts as the names saying it.
const namesSayOrder=()=>{const numbers=state.queue.map(item=>(item.name.match(/\d+/g)||[]).join('-'));return numbers.every(Boolean)&&new Set(numbers).size===numbers.length;};
function renderJoin(){const box=$('join-box'),on=$('join-on'),count=state.queue.length;box.hidden=count<2||state.input!=='file';if(box.hidden){state.join=false;return;}const can=joinable();if(!can)state.join=false;on.disabled=!can;on.checked=Boolean(state.join);const hint=!can?localText('joinNeeds'):state.join?localText(namesSayOrder()?'joinNamed':'joinUnsure'):'';$('join-hint').textContent=hint;$('join-hint').hidden=!hint;}
function renderBatchList(){const list=$('batch-list'),queue=state.queue;list.hidden=!queue.length;list.innerHTML=queue.map((item,index)=>`<li>${state.join?`<span class="batch-order">${index+1}</span>`:''}<span class="batch-name">${escapeHTML(item.name)}</span><span class="chosen-facts">${escapeHTML(sizeText(item.size))} · ${escapeHTML(localText('kind_'+item.kind))}</span>${state.join?`<button type="button" class="button quiet" data-batch-move="${index}:-1" aria-label="${escapeHTML(localText('joinUp')(item.name))}"${index===0?' disabled':''}>↑</button><button type="button" class="button quiet" data-batch-move="${index}:1" aria-label="${escapeHTML(localText('joinDown')(item.name))}"${index===queue.length-1?' disabled':''}>↓</button>`:''}<button type="button" class="button quiet" data-batch-remove="${index}" aria-label="${escapeHTML(localText('batchRemove')(item.name))}">×</button></li>`).join('');$('batch-note').hidden=!queue.length;$('batch-note').textContent=queue.length?localText(state.join?'joinNote':'batchNote')(queue.length):'';renderJoin();}
// The recording type (meeting, lecture or talk) is asked only for an audio or video file: not before a file is chosen, not for a document or a transcript (owner, 2026-12-12).
function fileFields(){if(state.input==='youtube')return;const routes=state.queue.length?batchRoutes():[state.chosen?.route];$('recording-row').hidden=!routes.includes('audio');$('paper-row').hidden=!routes.includes('document');$('import-url-row').hidden=state.queue.length>0||routes[0]!=='transcript';importHelp();renderLobe();}
async function openPicker(){if(!window.distillDesktop){$('source-file').click();return;}try{const answer=await json('/api/local-files/pick',{method:'POST',body:'{}'});if(answer.files)chooseMany(answer.files.map(info=>({name:info.name,size:info.size,kind:info.kind,route:info.route,handle:info.id})).filter(item=>item.route),answer.files.filter(info=>!info.route).map(info=>info.name));else if(!answer.cancelled)chooseHandle(answer);}catch(error){formError(error.message);}}
function dropOver(on){$('drop-zone').classList.toggle('is-over',on);$('drop-zone-title').textContent=localText(on?'zoneOver':'zoneTitle');}
// Called by the desktop shell (webview.eval): {type:'over'|'leave'} while a file is dragged over the window, then
// {type:'drop', id} for one file (the engine already holds its path), {type:'drop', count} for several, or an error.
window.distillDrop=async message=>{if(message.type==='over'){if(state.view!=='new')setView('new');if(state.input!=='file')inputMode('file');$('drop-zone').hidden=false;$('chosen-file').hidden=true;dropOver(true);return;}dropOver(false);if(message.type!=='drop'){showChosen();return;}if(state.view!=='new')setView('new');if(state.input!=='file')inputMode('file');if(Array.isArray(message.ids))return chooseHandles(message.ids);if(message.count>1||message.error||!/^[0-9a-f]{32}$/.test(String(message.id)))return refuseFile(localText('dropFailed'));for(let attempt=0;attempt<40;attempt++){const response=await fetch(`/api/local-files/${message.id}`,{method:'POST',headers:{'x-distill':token,'Content-Type':'application/json'},body:'{}'}).catch(()=>null);if(response&&response.ok)return chooseHandle(await response.json());if(response&&response.status!==404){let detail=localText('dropFailed');try{detail=(await response.json()).detail||detail;}catch{}return refuseFile(detail);}await new Promise(done=>setTimeout(done,50));}refuseFile(localText('dropFailed'));};
const transcriptionName=provider=>({soniox:'Soniox',groq:'Groq',local:'Local'})[provider]||'Soniox';
const SPEECH_MODELS={'cohere-transcribe-2.0-q8':'Cohere Transcribe 2.0','qwen3-asr-1.7b-q8':'Qwen3-ASR'};
const localModelName=id=>SPEECH_MODELS[id]||SPEECH_MODELS['cohere-transcribe-2.0-q8'];
const workflowNames={video:'YouTube video',meeting:'Meeting recording',lecture:'Lecture or talk'};
function pressed(name,value){document.querySelectorAll(`[data-${name}]`).forEach(item=>{const on=item.dataset[name]===value;item.classList.toggle('active',on);item.setAttribute('aria-pressed',String(on));});}
function createLabel(){$('create-button').innerHTML=`${state.output==='lecture'?'Create lecture slides':'Create interactive page'}${icon('arrow-right')}`;}
function outputMode(format){state.output=format==='lecture'?'lecture':'page';pressed('output',state.output);$('look-row').hidden=state.output!=='lecture';paintVideoNote();renderLobe();if(!state.busy)createLabel();renderDefaults();}
// The tab under the start sheet: the stops this source and format will pass, drawn as a route like a job's.
function renderLobe(){scheduleEstimate();const stops=[...(sourceRoute()==='audio'?['Audio','Transcript']:[state.input==='youtube'?'Captions':sourceRoute()==='document'?'Document':'Transcript']),'Ideas',...(state.output==='lecture'?['Slide plan','Deck']:['Page'])];const last=stops.length-1;const xs=stops.map((_,index)=>index*60+30),ys=stops.map((_,index)=>index===last?22:index%2?12:32);$('lobe').dataset.stops=stops.length;$('lobe-route').setAttribute('viewBox',`0 0 ${stops.length*60} 44`);$('lobe-route').innerHTML=`<path class="route-line" d="M${xs[0]} ${ys[0]}${xs.slice(1).map((x,index)=>{const mid=(xs[index]+x)/2;return`C${mid} ${ys[index]} ${mid} ${ys[index+1]} ${x} ${ys[index+1]}`;}).join('')}"/>`+xs.map((x,index)=>`<circle class="${index===last?'route-end':'route-stop'}" cx="${x}" cy="${ys[index]}" r="${index===last?6:4}"/>`).join('');$('lobe-stops').innerHTML=stops.map(stop=>`<span>${stop}</span>`).join('');$('lobe-count').textContent=`${stops.length} stops`;$('lobe-note').textContent=sourceRoute()==='audio'?'Asks before transcribing':'Saved as it goes';$('lobe').setAttribute('aria-label',`How it works: ${stops.join(', ')}`);}
// The type of a written document chooses the form of its digest (change paper-profile, T8). It is asked only for a document and is
// Automatic again for the next one.
function paperMode(kind){state.paper=kind;pressed('paper',kind);}
function recordingMode(kind){state.recording=kind;pressed('recording',kind);importHelp();scheduleEstimate();}
// One answer, at Start, for every recording of a batch: which service gets the audio, and (for a hosted one) the billing check
// that the single-file card asks. The same flags are sent with each file's approval, so the engine still enforces its rules; if a
// file needs something else (another service), its own card waits on the Jobs page.
function audioPlan(){const preferences=state.settings?.preferences||{};const service=preferences.transcription_providers?.[state.recording]||'soniox';const local=service==='local';return{service,local,free:!local&&service!=='soniox'&&preferences.groq_free_only!==false,name:transcriptionName(service)};}
function renderBatchConsent(){const count=state.queue.filter(item=>item.route==='audio').length,box=$('batch-consent');box.hidden=!count||state.input!=='file';if(box.hidden)return;const plan=audioPlan();$('batch-audio-consent-text').textContent=plan.local?`I approve transcribing these ${count} recordings on this computer. Nothing is uploaded.`:`I approve sending these ${count} recordings to ${plan.name} for transcription.`;$('batch-audio-extra-row').hidden=plan.local;$('batch-audio-extra-text').textContent=plan.free?`I checked ${plan.name}: this key uses a Free account with no paid billing.`:`I approve paid ${plan.name} transcription for these recordings.`;}
function importHelp(){renderBatchConsent();const service=state.settings?.preferences.transcription_providers?.[state.recording];const limit=window.distillDesktop?'':'Audio up to 1 GB. ';$('import-help').textContent=sourceRoute()==='audio'?(service==='local'?limit+'After you approve, it is transcribed on this computer with '+localModelName(state.settings?.preferences.local_speech_model)+'; nothing is uploaded.':limit):sourceRoute()==='document'?localText(window.distillDesktop?'helpDocumentDesktop':'helpDocumentBrowser'):'TXT, SRT, VTT, or transcript JSON up to 20 MB. Plain text has no verified timestamps.';}
// The server lists the deck looks with each one's light colours and title type, so a swatch is a small slide in that look.
const lookName=id=>(state.settings?.looks||[]).find(look=>look.id===id)?.name||'Forest green';
const lookSwatch='<span class="look-preview" aria-hidden="true"><b>Aa</b><i class="eyebrow"></i><i class="feature"><i></i></i><span class="bars"><i></i><i></i><i></i><i></i><i></i></span></span>';
// Token counts run to six digits, so they are shortened (186K); the exact number stays in the tooltip.
const compactNumber=new Intl.NumberFormat('en-US',{notation:'compact',maximumFractionDigits:1});
function tokenCount(value,missing='—'){if(value===null||value===undefined)return missing;return `<span title="${escapeHTML(Number(value).toLocaleString('en-US'))} tokens">${escapeHTML(compactNumber.format(value))}</span>`;}
// The engine names its steps for itself (synthesis_00_0001); a reader is told what each one does.
const stepNames={extraction:'Reading the source and noting its ideas',synthesis:'Combining the ideas into one overview',grounding:'Checking the text against the source',headline_review:'Checking the main conclusion',presentation:'Choosing how to show the ideas visually',figures:'Planning diagrams and charts',lecture:'Writing the lecture slides',digest:'Writing the document digest',screen:'Adding what was shown on screen'};
function stepKey(name){return Object.keys(stepNames).find(key=>name===key||name.startsWith(key+'_'))||'';}
const stepName=name=>stepNames[stepKey(name)]||name;
function reusedWork(names){const counts=new Map();for(const name of names){if(name.endsWith('_split'))continue;const label=stepNames[stepKey(name)]||'Other saved work';counts.set(label,(counts.get(label)||0)+1);}if(!counts.size)return '';const items=[...counts].map(([label,count])=>`<li>${escapeHTML(label)}${count>1?` (${count} parts)`:''}</li>`).join('');return `<div class="reused-work"><h4>Reused from an earlier try</h4><p class="hint">Distill had saved these results, so it did not ask the AI again. They used no new tokens and are not counted above.</p><ul>${items}</ul><p class="hint">Saved work is reused only while the source, language, knowledge level, learning goal and AI model stay the same. An app update can also make Distill do it again.</p></div>`;}
function stageTable(info){const rows=info.stages||[];const reused=reusedWork(info.reused_stages||[]);if(!rows.length)return reused;const body=rows.map(row=>`<tr><th scope="row">${escapeHTML(stepName(row.stage))}</th><td>${row.calls===null||row.calls===undefined?'—':escapeHTML(row.calls)}</td><td>${tokenCount(row.input_tokens)}</td><td>${tokenCount(row.output_tokens)}</td><td>${tokenCount(row.total_tokens)}</td></tr>`).join('');return `<table class="stage-usage"><thead><tr><th scope="col">Step</th><th scope="col">AI requests</th><th scope="col">Sent to AI</th><th scope="col">Written by AI</th><th scope="col">Total</th></tr></thead><tbody>${body}</tbody></table>${reused}`;}
function paintSwatches(container,looks){container.querySelectorAll('.look-preview').forEach((preview,index)=>Object.entries(looks[index].tokens).forEach(([key,value])=>preview.style.setProperty('--look-'+key,value)));}
function renderLooks(looks){$('look-options').innerHTML=looks.map(look=>`<button type="button" data-look="${escapeHTML(look.id)}" class="look-option" aria-pressed="false" aria-labelledby="look-name-${escapeHTML(look.id)}" aria-describedby="look-hint-${escapeHTML(look.id)}">${lookSwatch}<span id="look-name-${escapeHTML(look.id)}" class="look-name">${escapeHTML(look.name)}</span><span id="look-hint-${escapeHTML(look.id)}" class="look-hint">${escapeHTML(look.hint)}</span></button>`).join('');paintSwatches($('look-options'),looks);pressed('look',state.look);
  const chosen=radioValue('settings-look');$('settings-look-grid').innerHTML=looks.map(look=>`<div class="look-card"><label class="look-pick plain"><input type="radio" name="settings-look" value="${escapeHTML(look.id)}" form="settings-form">${lookSwatch}<span class="look-name">${escapeHTML(look.name)}</span><span class="look-hint">${escapeHTML(look.hint)}</span></label><div class="look-card-foot"><span class="look-tags"><span class="look-default">Default</span>${look.custom?'<span class="badge">Customized</span>':''}</span><a class="look-customize" href="#settings/looks/${escapeHTML(look.id)}">Customize<span class="sr-only"> ${escapeHTML(look.name)}</span>${icon('arrow-right')}</a></div></div>`).join('');paintSwatches($('settings-look-grid'),looks);if(chosen)checkRadio('settings-look',chosen);}
const radioValue=name=>document.querySelector(`input[name="${name}"]:checked`)?.value;
function checkRadio(name,value){document.querySelectorAll(`input[name="${name}"]`).forEach(input=>input.checked=input.value===value);}
function lookMode(look){state.look=(state.settings?.looks||[]).some(item=>item.id===look)?look:'forest';pressed('look',state.look);renderDefaults();}
function pagePreferences(item){return{output_format:state.output,...(state.output==='lecture'?{slide_theme:state.look}:{}),language:$('new-language').value,knowledge_level:$('new-level').value,learning_goal:$('learning-goal').value.trim(),source_language:$('source-language').value.trim(),provider:$('new-provider').value,...(sourceRoute(item)==='document'?{document_type:state.paper}:{})};}
function renderDefaults(){if(!state.settings)return;scheduleEstimate();const selected=pagePreferences();const defaults=state.settings.preferences;const usingDefaults=Object.entries(selected).every(([key,value])=>value===(defaults[key]||''));$('defaults-label').textContent=usingDefaults?'Using your saved defaults':'Using options for this page';document.querySelectorAll('.make-default').forEach(tag=>{tag.hidden=tag.closest('[data-output]').dataset.output!==(defaults.output_format||'page');});const pick=(key,label,options,value)=>`<span class="chip chip-pick"><small>${label}</small><select data-pick="${key}" aria-label="${label}">${options.map(([id,name])=>`<option value="${escapeHTML(id)}"${id===value?' selected':''}>${escapeHTML(name)}</option>`).join('')}</select><svg aria-hidden="true"><use href="#i-chevron"/></svg></span>`;
  const open=(field,label,value)=>`<button type="button" class="chip chip-pick" data-open="${field}"><small>${label}</small>${escapeHTML(value)}</button>`;
  const chips=[pick('language','Language',[['vi','Vietnamese'],['en','English']],selected.language),pick('knowledge_level','Level',['beginner','balanced','advanced'].map(id=>[id,id.charAt(0).toUpperCase()+id.slice(1)]),selected.knowledge_level),pick('provider','AI',[...$('new-provider').options].map(option=>[option.value,providerName(option.value)]),selected.provider)];
  if(selected.slide_theme)chips.push(pick('slide_theme','Look',(state.settings.looks||[]).map(look=>[look.id,look.name+' slides']),selected.slide_theme));if(selected.learning_goal)chips.push(open('learning-goal','Goal','Learning goal set'));if(selected.source_language)chips.push(open('source-language','Captions',selected.source_language));$('defaults-summary').innerHTML=chips.join('');}
function paidRow(){videoConsent($('new-provider').value);if($('new-paid-row').hidden)$('new-paid').checked=false;renderDefaults();}
// Create can be used before the first settings answer. What is chosen there by then is noted, and put over that answer once, so
// the saved defaults do not replace it. The look and the AI provider are not here: their choices arrive with that answer.
const EARLY_PAGE_FIELDS={'new-language':'language','new-level':'knowledge_level','learning-goal':'learning_goal','source-language':'source_language'};
let earlyPage={};
$('new-form').addEventListener('input',event=>{const key=EARLY_PAGE_FIELDS[event.target.id];if(key&&!state.settings)earlyPage[key]=event.target.value;});
document.querySelector('.make-choice').addEventListener('click',event=>{const option=event.target.closest('[data-output]');if(option&&!state.settings)earlyPage.output_format=option.dataset.output;});
function applyDefaults(saved){const preferences={...saved,...earlyPage};earlyPage={};lookMode(preferences.slide_theme);outputMode(preferences.output_format);$('new-language').value=preferences.language;$('new-level').value=preferences.knowledge_level;$('new-provider').value=preferences.provider;$('learning-goal').value=preferences.learning_goal||'';$('source-language').value=preferences.source_language||'';paidRow();$('create-button').disabled=state.busy;}
// An empty model field means the default model of its tool (change local-sources-r2, task A). The engine names that model
// (`default_models` of the settings); the field shows it as its placeholder, and one hint tells what an empty field does.
// The model badge of each subscription card: the model in use (the saved field, or the tool's default), and the newest model of
// each class to switch to. Choosing one fills the model field of Defaults and shows the save bar; the default is saved as empty.
const OTHER_MODEL='__other__';
const MODEL_TOOLS=[['codex-model','codex','codex-model-pick'],['claude-code-model','claude_code','claude-model-pick']];
async function loadModels(){try{state.models=await json('/api/models');}catch{state.models=null;}renderModelPicks();paintFeatureModels();}
// Both cards name a model by its class alone ("Sonnet", "Terra"): Claude's names have no version, so Codex's show none.
// A second version of a class that the list already has is told apart by its number.
function modelName(value,options){const listed=options.find(option=>option.id.toLowerCase()===value.toLowerCase());if(listed)return listed.class||listed.name;const gpt=/^gpt-([\d.]+)-([a-z]+)$/i.exec(value);const word=gpt?gpt[2]:/^[a-z]+$/.test(value)?value:'';if(!word)return value;const name=word[0].toUpperCase()+word.slice(1);return gpt&&options.some(option=>option.class===name)?`${name} ${gpt[1]}`:name;}
function renderModelPicks(){for(const[field,tool,id]of MODEL_TOOLS){const info=state.models?.[tool]||state.settings?.default_models&&{default:state.settings.default_models[tool],options:[]}||{default:'',options:[]};const fallback=info.default||'';const current=$(field).value.trim()||fallback;const named=value=>[value,modelName(value,info.options)];const options=info.options.map(option=>named(option.id));if(fallback&&!options.some(([value])=>value.toLowerCase()===fallback.toLowerCase()))options.unshift(named(fallback));if(current&&!options.some(([value])=>value.toLowerCase()===current.toLowerCase()))options.unshift(named(current));const chosen=options.find(([value])=>value.toLowerCase()===current.toLowerCase())?.[0];$(id).innerHTML=options.map(([value,name])=>`<option value="${escapeHTML(value)}"${value===chosen?' selected':''}>${escapeHTML(name)}${value.toLowerCase()===fallback.toLowerCase()?' · default':''}</option>`).join('')+`<option value="${OTHER_MODEL}">Other model…</option>`;}}
// "Other model…" shows the name field of that card, for a model that the list does not offer.
for(const[field,tool,id]of MODEL_TOOLS){$(id).addEventListener('change',event=>{event.stopPropagation();const custom=$(field).closest('.model-custom');const value=$(id).value;custom.hidden=value!==OTHER_MODEL;if(value===OTHER_MODEL){renderModelPicks();$(field).focus();return;}const info=state.models?.[tool];$(field).value=info&&value.toLowerCase()===String(info.default).toLowerCase()?'':value;$(field).dispatchEvent(new Event('input',{bubbles:true}));renderModelPicks();});$(field).addEventListener('input',renderModelPicks);}
function renderModelDefaults(){renderModelPicks();const names=state.settings?.default_models||{};for(const[field,tool]of[['codex-model','codex'],['claude-code-model','claude_code']]){const name=names[tool]||'';$(field).placeholder=name;$(`${field}-hint`).textContent=name?`Empty uses ${name}. Type CLI default to use the tool's own default.`:''}}
// Settings had a choice that let paid API requests run without a yes for each page. It is gone: a library that still has
// it on is turned off once, here, so that every paid request is asked for.
async function dropStandingApproval(preferences){if(!preferences.allow_paid_llm)return;await json('/api/settings',{method:'PUT',body:JSON.stringify({allow_paid_llm:false})});preferences.allow_paid_llm=false;}
async function loadSettings(apply=true){const result=await json('/api/settings');state.settings=result;await dropStandingApproval(result.preferences);applyLocalText();const prefs=result.preferences;renderLooks(result.looks);renderConnections(prefs,result.credentials);if(apply)applyDefaults(prefs);$('local-speech-model').value=prefs.local_speech_model;$('settings-language').value=prefs.language;$('settings-level').value=prefs.knowledge_level;$('settings-provider').value=prefs.provider;$('codex-model').value=prefs.codex_model||'';$('claude-code-model').value=prefs.claude_code_model||'';$('codex-effort-pick').value=prefs.codex_reasoning||'';$('claude-effort-pick').value=prefs.claude_code_reasoning||'';renderModelDefaults();$('deepseek-model').value=prefs.deepseek_model||'';checkRadio('settings-output',prefs.output_format||'page');checkRadio('settings-look',prefs.slide_theme||'forest');checkRadio('settings-voice-service',prefs.voice_service||'gemini');document.querySelectorAll('[data-workflow]').forEach(select=>select.value=prefs.transcription_providers?.[select.dataset.workflow]||'soniox');$('groq-model').value=prefs.groq_model;$('local-whisper-model').value=prefs.local_whisper_model||'large-v3-turbo';$('local-whisper-status').textContent='A model on this computer downloads only when a transcription needs it. Remove it any time under Library and tools.';$('groq-free').checked=prefs.groq_free_only;importHelp();$('retain-audio').checked=prefs.retain_audio;['codex','claude'].forEach(tool=>{$(tool+'-status').textContent=result.tools[tool]?'CLI available':'CLI not found';$(tool+'-status').classList.toggle('ok',Boolean(result.tools[tool]));});['deepseek','groq','soniox'].forEach(provider=>{const value=result.credentials?.[provider];const configured=typeof value==='boolean'?value:Boolean(value?.configured);$(provider+'-status').textContent=configured?'Key available':'No key';$(provider+'-status').classList.toggle('ok',configured);});const storage=result.storage;$('library-folder').value=storage.path;$('storage-details').textContent=`${storage.path} · ${(storage.size_bytes/1024/1024).toFixed(1)} MB`;renderPictureSettings(result);paintTranscriptionChoices();renderIllustrationSettings(result);for(const feature of FEATURES){paintFeatureModels(feature,prefs[`${feature}_model`]||'',prefs[`${feature}_effort`]||'');}paintVideo();loadVideoInfo();state.savedSettings=JSON.stringify(settingsPreferences());settingsChanged();return result;}
// Preferences on the Settings page. The save bar shows while they differ from what is saved.
// Each feature that draws on a subscription tool has its own model and effort, kept in `{feature}_model` and
// `{feature}_effort`. An empty model is the model of the analysis. A saved connection has its model in the connection.
const FEATURES=['picture','illustration'];
// The levels of the chosen service, the default one first and saved as empty.
const EFFORT_NAMES={low:'Low',medium:'Medium',high:'High'};
function paintEffort(feature,value,levels,standard,thinking){
  const effort=$(`settings-${feature}-effort`);$(`${feature}-effort-row`).hidden=!levels.length;
  if(!levels.length){effort.value='';return;}
  effort.innerHTML=`<option value="">${EFFORT_NAMES[standard]} · default</option>`+levels.filter(level=>level!==standard).map(level=>`<option value="${level}">${EFFORT_NAMES[level]}</option>`).join('');
  effort.value=value!==standard&&levels.includes(value)?value:'';
  if(feature==='illustration')$('illustration-effort-hint').textContent=thinking?'How long Gemini thinks before it draws. A higher level is slower and can cost a little more.':'For the picture service above, whatever the picture style.';
}
function paintFeatureModels(only,value,effortValue){for(const feature of only?[only]:FEATURES){
  const tool=$(`settings-${feature}-provider`).value,field=MODEL_TOOLS.find(entry=>entry[1]===tool),select=$(`settings-${feature}-model`);
  // A Gemini connection at Google has picture models to choose from, and some of them have effort levels.
  const images=feature==='illustration'&&(state.illustrationServices||[]).find(option=>option.id===tool)||{};
  const effort=$(`settings-${feature}-effort`),level=effortValue??effort.value;
  $(`${feature}-model-row`).hidden=!field&&!images.image_models;if(feature==='picture')$('picture-effort-hint').hidden=!field;
  const current=value??select.value;
  if(images.image_models){
    const priced=model=>`${model.name} · about USD ${model.price} a picture`,standard=images.image_models.find(model=>model.id===images.default_model);
    select.innerHTML=`<option value="">Default · ${escapeHTML(standard?`${standard.name} · USD ${standard.price}`:images.default_model)}</option>`+images.image_models.map(model=>`<option value="${escapeHTML(model.id)}">${escapeHTML(priced(model))}</option>`).join('');
    select.value=images.image_models.some(model=>model.id===current)?current:'';
    const model=images.image_models.find(entry=>entry.id===(select.value||images.default_model));
    paintEffort(feature,level,model?.efforts||[],model?.default_effort,true);continue;
  }
  paintEffort(feature,level,field?['low','medium','high']:[],'low',false);
  const options=field&&state.models?.[tool]?.options||[],fallback=field?$(field[0]).value.trim()||state.settings?.default_models?.[tool]||'':'';
  const rows=options.map(option=>[option.id,modelName(option.id,options)]);
  if(current&&!rows.some(([id])=>id===current))rows.push([current,modelName(current,options)]);
  select.innerHTML=`<option value="">Same as analysis${fallback?` (${escapeHTML(modelName(fallback,options))})`:''}</option>`+rows.map(([id,label])=>`<option value="${escapeHTML(id)}">${escapeHTML(label)}</option>`).join('');
  select.value=current;
}}
// Another service has other models: the choice goes back to "Same as analysis".
for(const feature of FEATURES)$(`settings-${feature}-provider`).addEventListener('change',()=>{paintFeatureModels(feature,'','');settingsChanged();});
$('settings-illustration-model').addEventListener('change',()=>paintFeatureModels('illustration'));
for(const[field]of MODEL_TOOLS)$(field).addEventListener('input',()=>paintFeatureModels());
function settingsPreferences(){return{picture_model:$('settings-picture-model').value,picture_effort:$('settings-picture-effort').value,illustration_model:$('settings-illustration-model').value,illustration_effort:$('settings-illustration-effort').value,language:$('settings-language').value,knowledge_level:$('settings-level').value,provider:$('settings-provider').value,codex_model:$('codex-model').value.trim(),claude_code_model:$('claude-code-model').value.trim(),local_speech_model:$('local-speech-model').value,codex_reasoning:$('codex-effort-pick').value,claude_code_reasoning:$('claude-effort-pick').value,deepseek_model:$('deepseek-model').value.trim(),output_format:radioValue('settings-output')||'page',slide_theme:radioValue('settings-look')||'forest',voice_service:radioValue('settings-voice-service')||'gemini',transcription_providers:Object.fromEntries([...document.querySelectorAll('[data-workflow]')].map(select=>[select.dataset.workflow,select.value])),groq_model:$('groq-model').value,local_whisper_model:$('local-whisper-model').value,groq_free_only:$('groq-free').checked,retain_audio:$('retain-audio').checked,picture_provider:$('settings-picture-provider').value,illustration_provider:$('settings-illustration-provider').value,illustration_style:radioValue('settings-illustration-style')||'illustration'};}
// The picture choice, its question and the voice service are sent only when they changed, so a library that never used them stores nothing new.
function savedPreferences(){const body=settingsPreferences();const saved=state.settings.preferences;for(const key of['codex_reasoning','claude_code_reasoning','picture_model','picture_effort','illustration_model','illustration_effort'])if(body[key]===(saved[key]||''))delete body[key];if(body.picture_provider===(saved.picture_provider||'off'))delete body.picture_provider;if(body.voice_service===(saved.voice_service||'gemini'))delete body.voice_service;if(body.illustration_provider===(saved.illustration_provider||'off'))delete body.illustration_provider;if(body.illustration_style===(saved.illustration_style||'illustration'))delete body.illustration_style;return body;}
function settingsChanged(){keepEarlyChanges();$('settings-form').hidden=!state.savedSettings||JSON.stringify(settingsPreferences())===state.savedSettings;}
// The first settings answer fills every control (loadSettings). A change made before it arrives is noted, and put back over
// that answer, so the save bar shows it. Only the controls that wait for a button: the others act at once.
const earlyChanges=new Map();
const changedPart=control=>['checkbox','radio'].includes(control.type)?'checked':'value';
function noteEarlyChange(event){const control=event.target;if(state.savedSettings||!['settings-form','library-folder-form'].includes(control.form?.id))return;earlyChanges.delete(control);earlyChanges.set(control,control[changedPart(control)]);}
function keepEarlyChanges(){if(!state.savedSettings||!earlyChanges.size)return;for(const[control,value]of earlyChanges)control[changedPart(control)]=value;earlyChanges.clear();renderModelPicks();paintIllustrationChoice();}
// The section links follow the section in view; at the end of the page, the last section.
const settingsSections=[...document.querySelectorAll('.settings-section')];
// One card at a time; the save bar sits outside the cards, so a change in a hidden card can still be saved or discarded.
function showSection(part){const current=settingsSections.find(section=>section.id==='settings-'+part)||settingsSections[0];settingsSections.forEach(section=>section.hidden=section!==current);if(['settings-defaults','settings-illustrations'].includes(current.id))loadModels();if(current.id==='settings-library'){speechStatus();modelStatus();}document.querySelectorAll('.settings-nav a').forEach(link=>{const on='settings-'+link.dataset.section===current.id;link.classList.toggle('active',on);if(!on)return link.removeAttribute('aria-current');link.setAttribute('aria-current','page');link.scrollIntoView({block:'nearest',inline:'nearest'});});}
const isDeck=page=>page.metadata?.output_format==='lecture';
function pageCard(page){const deck=isDeck(page);return`<article class="page-card" data-card="${page.id}" data-deck="${deck}"><div class="${coverTint(page.id)}" data-seed="${escapeHTML(page.id)}"><span class="cover-pin">${icon(deck?'slides':'page')}</span><span class="cover-tags"><span class="tag">${deck?'Slides':'Page'}</span><span class="tag">${page.language==='vi'?'Vietnamese':'English'}</span>${reviewedTag(page)}</span></div><div class="card-body"><h2>${escapeHTML(page.title)}</h2><p>${escapeHTML(page.summary)}</p></div><div class="card-footer"><small class="card-meta"><span>${date(page.created_at)}</span><span>${escapeHTML(page.metadata?.provider_name||providerName(page.provider))}</span></small><div class="card-buttons">${reviewButton(page)}<button type="button" class="card-delete" data-delete="${page.id}" aria-label="Delete ${escapeHTML(page.title)}" title="Delete">${icon('trash')}</button><button type="button" class="button secondary" data-open="${page.id}" data-deck="${deck}">${deck?'Present':'Explore'}${icon('arrow-right')}</button></div></div></article>`;}
// The start view's trail: the three newest pages, from the whole library whatever the library view is filtered by.
const libraryCount=pages=>{const decks=pages.filter(isDeck).length,count=pages.length-decks;return[count&&`${count} ${count===1?'page':'pages'}`,decks&&`${decks} ${decks===1?'deck':'decks'}`].filter(Boolean).join(' · ');};
function renderRecent(pages){state.recent=pages;$('new-lede').textContent=pages.length?`${libraryCount(pages)} in your library. Add a source, then choose what to make from it.`:'Add a source, then choose what to make from it. Your saved settings apply unless you change them.';const recent=pages.slice(0,3);$('recent').hidden=!recent.length;$('recent-list').innerHTML=recent.map(page=>`<li><button type="button" class="recent-item" data-open="${page.id}" data-deck="${isDeck(page)}"><span class="recent-thumb ${coverTint(page.id)}" data-seed="${escapeHTML(page.id)}">${icon(isDeck(page)?'slides':'page')}</span><span><span class="recent-title">${escapeHTML(page.title)}</span><span class="recent-meta">${isDeck(page)?'Slides':'Page'} · ${date(page.created_at)}</span></span></button></li>`).join('');paintCovers($('recent-list'));}
async function loadRecent(){try{renderRecent((await json('/api/library')).generations);if(state.view==='jobs')renderJob();}catch{}}
// The library and the jobs are read again every 2.5 s (poll). An item that did not change stays the same element, so the
// keyboard focus and a selected text stay too. When the items do change, the control that had the focus gets it back.
// `items` is [id, html] for each element; `key` is the data attribute that holds the id.
const drawnItems=new WeakMap();
function drawList(list,key,items){
  const shown=[...list.children],byId=new Map(shown.map(item=>[item.dataset[key],item]));
  const next=items.map(([id,html])=>{const known=byId.get(id);if(known&&drawnItems.get(known)===html)return known;const holder=document.createElement('template');holder.innerHTML=html;const item=holder.content.firstElementChild;paintCovers(item);drawnItems.set(item,html);return item;});
  if(next.length===shown.length&&next.every((item,index)=>item===shown[index]))return;
  const active=document.activeElement,held=shown.find(item=>item.contains(active)),control=held&&held!==active&&['review','delete','open'].find(name=>name in active.dataset);
  list.replaceChildren(...next);
  const again=held&&next.find(item=>item.dataset[key]===held.dataset[key]);
  if(again)(held===active?again:control&&again.querySelector(`[data-${control}]`))?.focus({preventScroll:true});
}
async function loadLibrary(){const query=new URLSearchParams({q:$('library-search').value,language:$('library-language').value});const result=await json('/api/library?'+query);state.library=result.generations;if(!$('library-search').value&&!$('library-language').value)renderRecent(result.generations);$('library-total').textContent=result.generations.length?`${libraryCount(result.generations)} saved. `:'';$('library-empty').hidden=result.generations.length>0;drawList($('library-grid'),'card',result.generations.map(page=>[page.id,pageCard(page)]));const filtered=Boolean($('library-search').value||$('library-language').value),empty=$('library-empty'),action=$('library-empty-action');empty.querySelector('h2').textContent=filtered?'No matching pages':'Your next idea starts here';empty.querySelector('p').textContent=filtered?'Try another search or clear the language filter.':'Paste a video link. Get a visual overview, useful connections, and source evidence you can explore.';action.textContent=filtered?'Clear search and filter':'Create your first page';if(filtered)delete action.dataset.view;else action.dataset.view='new';}
// The address says which screen is in view, and each screen is a step of the history: Back and Forward move between screens,
// and a reload opens the same piece again (change reader-design-fixes).
function keepAddress(hash){if(location.hash!==hash)history.pushState(null,'',hash);}
// The slide in view is kept for this tab only, so that a reload of a deck does not go back to the first one.
function keepSlide(){try{sessionStorage.setItem('distill-slide',JSON.stringify([state.readerId,state.readerSlide]));}catch{}}
function keptSlide(id){try{const [piece,slide]=JSON.parse(sessionStorage.getItem('distill-slide'))||[];return piece===id&&Number.isInteger(slide)&&slide>0?slide:1;}catch{return 1;}}
// The same piece drawn another way (to edit it, or back): the frame goes to the new address in place of the old one, so the
// history gets no step. The old page stays until the new one is there, and what it still says (the reading place) is heard.
function moveFrame(frame,src){frame.contentWindow.location.replace(new URL(src,location.href).href);}
function reloadFrame(src){document.querySelectorAll('.frame-wrap iframe:not(#reader-frame)').forEach(frame=>frame.remove());moveFrame($('reader-frame'),src);}
function showFrame(src){const old=$('reader-frame'),next=old.cloneNode(false);document.querySelectorAll('.frame-wrap iframe:not(#reader-frame)').forEach(frame=>frame.remove());next.addEventListener('load',frameLoaded);next.src=src;old.replaceWith(next);}
let addressTurn=0;
async function followAddress(){
  const turn=++addressTurn,hash=location.hash.slice(1),[name,id]=hash.split('/');
  document.querySelectorAll('dialog[open]').forEach(dialog=>dialog.close());
  if(name!=='reader'){setView(hash||'new',false);return;}
  if(state.readerId&&(!id||id===state.readerId)){history.replaceState(null,'',`#reader/${state.readerId}`);setView('reader',false);return;}
  const again=()=>{keepAddress(`#${hash}`);followAddress();};
  if(!leaveEdit(again)||(typeof leavePageEdit==='function'&&!leavePageEdit(again)))return;
  let page=null,failure='';
  if(id){try{const {generations}=await json('/api/library');page=generations.find(item=>item.id===id)||null;if(page)state.recent=generations;}catch(error){failure=error.message;}}
  if(turn!==addressTurn)return;
  if(page){openPage(id,undefined,page.metadata?.output_format==='lecture'?keptSlide(id):1);return;}
  history.replaceState(null,'','#library');setView('library',false);
  if(failure||id)notice(failure||'This page is no longer in your library.',true);
}
function openPage(id,deck,slide=1){const page=[...state.library,...(state.recent||[])].find(item=>item.id===id);state.readerId=id;state.readerDeck=deck??page?.metadata?.output_format==='lecture';state.readerSlide=slide;state.readerSummary=0;state.editing=false;$('edit-bar').hidden=true;$('reader-export').hidden=false;$('reader-look').hidden=!state.readerDeck;$('reader-edit').hidden=!state.readerDeck;$('reader-title').textContent=page?.title||'Learning page';$('reader-export').href=`/api/generations/${id}/export`;$('reader-export-label').textContent=state.readerDeck?'Export':'Export HTML';showFrame(`/api/generations/${id}/page${state.readerDeck?(slide>1?`#slide-${slide}`:''):'/reading'}`);if(typeof pageOpened==='function')pageOpened();reviewedShown(true);setView('reader');openPieceVideo();}

async function createPage(regenerate=false){if(state.busy||!state.settings)return;const chosenBefore=state.input==='file'?state.chosen:null;if(state.input==='youtube'){const link=$('video-url'),value=link.value.trim();if(!value||link.validity.typeMismatch){formError(value?'Enter a YouTube watch, short, or shared video link.':'Paste a YouTube link first.');link.setAttribute('aria-invalid','true');link.focus();return;}}if(videoYesMissing())return;const summaryVideo=videoChoice();state.busy=true;$('create-button').disabled=true;$('create-button').textContent='Saving your request…';formError('');try{let result;if(state.input==='file'&&state.queue.length){await createBatch(summaryVideo);return;}if(state.input==='youtube'){result=await json('/api/jobs',{method:'POST',body:JSON.stringify({url:$('video-url').value.trim(),preferences:pagePreferences(),paid_usage_approved:$('new-paid').checked,regenerate,...(summaryVideo?{video:summaryVideo}:{})})});}else{const chosen=state.chosen;if(!chosen)throw new Error(localText('chooseFirst'));const route=chosen.route;if(chosen.handle){const body={handle:chosen.handle,title:$('import-title').value.trim(),preferences:pagePreferences(),paid_usage_approved:$('new-paid').checked};if(route==='audio')body.recording_type=state.recording;else if(route==='transcript'){body.url=$('import-url').value.trim();body.language=$('source-language').value.trim()||'unknown';}if(summaryVideo)body.video=summaryVideo;result=await json('/api/local-import',{method:'POST',body:JSON.stringify(body)});state.chosen=null;showChosen();}else{const file=chosen.file;const form=new FormData();form.append('file',file);form.append('title',$('import-title').value.trim());form.append('preference_json',JSON.stringify(pagePreferences()));form.append('paid_usage_approved',String($('new-paid').checked));if(route==='audio')form.append('recording_type',state.recording);if(route==='transcript'){form.append('url',$('import-url').value.trim());form.append('language',$('source-language').value.trim()||'unknown');}if(summaryVideo)form.append('video_json',JSON.stringify(summaryVideo));result=await json(route==='audio'?'/api/audio-import':'/api/import',{method:'POST',body:form});}}if(result.existing?.length){const existing=result.existing[0];const madeAs=values=>(values?.output_format||'page')==='lecture'?'lecture:'+(values?.slide_theme||'forest'):'page';const switching=!result.existing.some(item=>madeAs(item.metadata)===madeAs(pagePreferences()));const otherLook=state.output==='lecture'&&result.existing.some(item=>item.metadata?.output_format==='lecture');$('existing-result').hidden=false;$('existing-result').innerHTML=`<strong>This source is already in your library.</strong><p>${escapeHTML(existing.title)}</p><div class="button-row"><button type="button" class="button secondary" data-open="${existing.id}" data-deck="${existing.metadata?.output_format==='lecture'}">${existing.metadata?.output_format==='lecture'?'Open saved slides':'Open saved page'}</button><button type="button" class="button quiet" id="regenerate-button">${switching?(state.output==='lecture'?(otherLook?'Make slides in this look':'Make lecture slides from it'):'Make an interactive page from it'):'Create a new version'}</button><button type="button" class="button quiet" id="existing-video" data-piece="${existing.id}" lang="${videoLanguage()}"${summaryVideo?'':' hidden'}>${escapeHTML(videoWords().make)}</button></div>${switching?'<p class="hint">The saved analysis is reused when the language, level, goal, provider and model match.</p>':''}`;if(!state.library.some(page=>page.id===existing.id))state.library.push(existing);$('existing-result').scrollIntoView({block:'nearest'});}else{state.selectedJob=result.job.id;videoRowDone();await refreshJobs();setView('jobs');notice('Your request is saved. Completed work will be kept if processing stops.');}}catch(error){const videoRefusal=summaryVideo&&isVideoCode(error.code);if(videoRefusal)loadVideoInfo();if(!videoRefusal&&chosenBefore&&state.chosen===chosenBefore&&await fileRefused(chosenBefore,error)){state.chosen=null;$('source-file').value='';showChosen();}formError(videoRefusal?videoError(error.code,error.message):error.message);}finally{state.busy=false;$('create-button').disabled=false;createLabel();}}
// Whether a failed import refused the file itself (so the person must choose again): a handle that the engine no
// longer holds, or an upload refused without a form field (no audio track, too long, too large, wrong kind).
async function fileRefused(chosen,error){if(chosen.handle){const answer=await fetch(`/api/local-files/${chosen.handle}`,{method:'POST',headers:{'x-distill':token,'Content-Type':'application/json'},body:'{}'}).catch(()=>null);return Boolean(answer&&answer.status===404);}return !error.fields&&[409,413,422].includes(error.status);}
function jobTitle(job){if(isSlideAdd(job)||isAsk(job))return job.input.title||'Adding slides';const page=[...state.library,...(state.recent||[])].find(item=>item.id===job.generation_id);return job.input.title||page?.title||(job.input.video_id?`YouTube video ${job.input.video_id}`:job.input.url)||'Imported source';}
// Several files at once: one request per file, each its own job in the background queue. The one answer on AI usage (the box above Create)
// is sent with every request. A file the engine refuses stays in the list with its reason; the others go on.
async function createBatch(summaryVideo){
  const items=[...state.queue],failed=[],toApprove=[];let made=0,saved=0,lastJob=null;
  // Joining: every file carries the same group in a header; one that cannot be made stops the whole group.
  const joined=Boolean(state.join)&&joinable(),group=joined?crypto.randomUUID().replace(/-/g,''):'',madeIds=[];let abort='';
  const joinHeaders=(item,index)=>joined?{'x-distill-join':encodeURIComponent(JSON.stringify({group,index,total:items.length,part:item.name.replace(/\.[^.]+$/,'').replace(/_/g,' ')}))}:{};
  const recordings=items.filter(item=>item.route==='audio').length,plan=audioPlan();
  if(recordings){if(!$('batch-audio-consent').checked)throw new Error(plan.local?'Tick the box to approve transcribing the recordings on this computer.':`Tick the box to approve sending the recordings to ${plan.name}.`);if(!plan.local&&!$('batch-audio-extra').checked)throw new Error(plan.free?`Tick the box to confirm that your ${plan.name} key uses a Free account.`:`Tick the box to approve paid ${plan.name} transcription.`);}
  for(const [index,item] of items.entries()){
    if(abort)break;
    try{
      const preferences=pagePreferences(item);let result;
      if(item.handle){const body={handle:item.handle,title:'',preferences,paid_usage_approved:$('new-paid').checked};if(item.route==='audio')body.recording_type=state.recording;else if(item.route==='transcript'){body.url='';body.language='unknown';}if(summaryVideo)body.video=summaryVideo;result=await json('/api/local-import',{method:'POST',body:JSON.stringify(body),headers:joinHeaders(item,index)});}
      else{const form=new FormData();form.append('file',item.file);form.append('title','');form.append('preference_json',JSON.stringify(preferences));form.append('paid_usage_approved',String($('new-paid').checked));if(item.route==='audio')form.append('recording_type',state.recording);if(item.route==='transcript'){form.append('url','');form.append('language','unknown');}if(summaryVideo)form.append('video_json',JSON.stringify(summaryVideo));result=await json(item.route==='audio'?'/api/audio-import':'/api/import',{method:'POST',body:form,headers:joinHeaders(item,index)});}
      if(joined&&result.existing?.length){abort=localText('joinExists')(item.name);break;}
      if(result.existing?.length)saved++;else{made++;if(result.job?.id)madeIds.push(result.job.id);lastJob=result.job?.id||lastJob;if(item.route==='audio'&&result.job?.state==='awaiting_approval')toApprove.push(result.job.id);}
      if(!joined)state.queue=state.queue.filter(other=>other!==item);
    }catch(error){if(joined){abort=`${item.name}: ${error.message}`;break;}failed.push(`${item.name}: ${error.message}`);}
  }
  if(abort){for(const id of madeIds){try{await json(`/api/jobs/${id}/cancel`,{method:'POST',body:'{}'});}catch{}}throw new Error(`${abort}\n${localText('joinStopped')}`);}
  if(joined){state.queue=[];state.join=false;}
  // The approval given at Start goes to each recording, with its default audio track. A recording that cannot take it stays waiting on its own card.
  let waiting=0;
  for(const id of toApprove){try{await json(`/api/jobs/${id}/approve`,{method:'POST',body:JSON.stringify({approved:true,free_account_confirmed:plan.free&&$('batch-audio-extra').checked,paid_usage_approved:!plan.local&&!plan.free&&$('batch-audio-extra').checked})});}catch{waiting++;}}
  if(recordings){$('batch-audio-consent').checked=false;$('batch-audio-extra').checked=false;}
  if(state.queue.length===1&&failed.length){state.chosen=state.queue[0];state.queue=[];}
  showChosen();
  if(failed.length){formError(failed.join('\n'));}
  if(made){if(lastJob)state.selectedJob=lastJob;await refreshJobs();}
  if(made&&!failed.length){setView('jobs');}
  const parts=[];if(joined)parts.push(localText('joinSaved')(items.length));else if(made)parts.push(`${made} request${made===1?'':'s'} saved. Completed work will be kept if processing stops.`);if(saved)parts.push(`${saved} ${saved===1?'was':'were'} already in your library.`);
  if(waiting)parts.push(`${waiting} recording${waiting===1?' needs':'s need'} its own approval on its card, because it needs something other than what you approved.`);if(parts.length)notice(parts.join(' '));
}
const jobDot=job=>job.state==='complete'?'done':job.state==='failed'?'error':['awaiting_approval','waiting_for_quota','joined_wait'].includes(job.state)?'wait':active.has(job.state)?'live':'';
async function refreshJobs(){const previous=state.jobs.find(job=>job.id===state.selectedJob);const result=await json('/api/jobs');state.jobs=result.jobs;const count=state.jobs.filter(job=>!terminal.has(job.state)).length;$('job-count').hidden=!count;$('job-count').textContent=count;const finished=state.jobs.filter(job=>job.state==='complete').length;if(state.finished!==undefined&&finished!==state.finished)loadRecent();state.finished=finished;drawList($('jobs-list'),'job',state.jobs.map(job=>[job.id,`<button type="button" class="job-item ${job.id===state.selectedJob?'selected':''}" data-job="${job.id}"><span class="job-dot ${jobDot(job)}" aria-hidden="true"></span><span><strong>${escapeHTML(jobTitle(job))}</strong><span class="job-sub">${stageBadge(job)}<small>${date(job.created_at)}</small></span></span></button>`]));$('jobs-list').hidden=!state.jobs.length;$('jobs-list').parentElement.classList.toggle('is-empty',!state.jobs.length);if(!state.selectedJob&&state.jobs.length)state.selectedJob=state.jobs[0].id;const current=state.jobs.find(job=>job.id===state.selectedJob);if(current&&state.view==='jobs'&&($('job-detail').dataset.jobId!==current.id||JSON.stringify(previous)!==JSON.stringify(current)))renderJob();else if(!state.jobs.length&&state.view==='jobs'&&$('job-detail').dataset.jobId!=='none')renderJob();followVideo();}
// The job as a route: five stops on a curved line. Done legs are solid, the leg into the live stop flows in amber, and
// the pill counts the stops left. The stage label and message below say the same in words.
const ROUTE_STOPS=['Captions','Analysis','Checks','Saving','Ready'],ADD_STOPS=['Queued','Reading','Checks','Writing','Added'];
// A written document (change local-sources-r2): its first stop is the document, not captions. The job of a PDF read as
// pictures and the job of any imported document say so in their input.
const DOCUMENT_STOPS=['Document','Analysis','Checks','Saving','Ready'];
const DOCUMENT_LABELS={retrieving:'Reading the document'};
const isDocumentJob=job=>job.input?.kind==='pdf_pages'||Boolean(job.input?.document_kind);
function routeMarkup(job){const names=isSlideAdd(job)?ADD_STOPS:isDocumentJob(job)?DOCUMENT_STOPS:ROUTE_STOPS;const stages=['retrieving','analyzing','validating','rendering','complete'];let stage=stages.indexOf(job.state);if(job.state==='transcribing')stage=0;if(job.state==='selecting_visuals')stage=2;const holding=['queued','awaiting_approval'].includes(job.state);if(holding)stage=0;const done=job.state==='complete';
  const left=4-stage;const [tone,text]=done?['arrived',isSlideAdd(job)?'Added · open the slides':'Arrived · ready to open']:job.state==='failed'?['stopped','Stopped']:job.state==='cancelled'?['idle','Cancelled']:job.state==='waiting_for_quota'?['idle','Paused · retrying later']:job.state==='awaiting_approval'?['','Waiting for your approval']:job.state==='queued'?['','Starting soon']:['',`${left} ${left===1?'stop':'stops'} left`];
  if(isAsk(job))return`<span class="route-pill ${tone}">${icon('route')}${/left$/.test(text)?'Working':text}</span>`;
  return drawRoute(names,stage,{done,holding,tone,text});}
// The line itself, for five stops, or four when a summary video has no voice.
function drawRoute(names,stage,{done,holding,tone,text}){const end=names.length-1,xs=names.map((_,index)=>(index+.5)*500/names.length),ys=names.map((_,index)=>index===end?32:index%2?20:44);
  const legs=xs.slice(1).map((x,index)=>{const kind=done||index+1<stage?'done':index+1===stage?'live':'next';const mid=(xs[index]+x)/2;return`<path class="leg ${kind}" d="M${xs[index]} ${ys[index]}C${mid} ${ys[index]} ${mid} ${ys[index+1]} ${x} ${ys[index+1]}"/>`;}).join('');
  const stops=names.map((name,index)=>{const kind=done?(index===end?'arrived':'done'):index<stage?'done':index===stage?(holding?'wait':'live'):'';return`<li class="stop ${kind}"><span class="stop-dot">${kind==='done'?icon('check'):kind==='arrived'?icon('flag'):''}</span><span class="stop-name">${name}</span></li>`;}).join('');
  return`<span class="route-pill ${tone}">${icon('route')}${text}</span><div class="route" aria-hidden="true"><svg class="route-svg" viewBox="0 0 500 64" preserveAspectRatio="none">${legs}</svg><ol class="stops${end===3?' four':''}">${stops}</ol></div>`;}
// No jobs: one empty state on the job sheet, an untravelled route, and the way to start one.
const NO_JOBS=`<div class="empty-state"><svg class="empty-route idle" viewBox="0 0 320 90" aria-hidden="true"><path class="route-line" d="M20 64c40 0 40-40 80-40s50 46 100 40 50-36 100-34"/><circle class="route-stop" cx="20" cy="64" r="6"/><circle class="route-stop" cx="160" cy="44" r="6"/><circle class="route-end" cx="300" cy="30" r="9"/></svg><h2>No jobs yet</h2><p>Create a learning page to begin. Its progress shows here, stop by stop.</p><button type="button" class="button primary" data-view="new">Create a learning page</button></div>`;
// Picture reading (change video-analysis, F3). The shell has no translation table; these strings follow the
// language of the Settings (vi or en), the same pairing the generated pages use.
const PICTURE_TEXT={
  vi:{cardTitle:'Gửi ảnh chụp của video tới dịch vụ AI?',frames:'Số khung hình',provider:'Dịch vụ',cost:'Chi phí ước tính',costUnknown:'không ước tính được chi phí',
    costKnown:(amount)=>`Khoảng ${amount} USD (ước tính sơ bộ)`,leave:(label)=>`Ảnh chụp của video này sẽ rời khỏi máy tính và được gửi tới ${label}.`,
    changed:'Câu hỏi đã thay đổi từ lúc bạn xem. Hãy kiểm tra câu hỏi mới và trả lời lại.',yes:'Đồng ý gửi ảnh',no:'Không gửi',declineHint:'Nếu không gửi, công việc vẫn hoàn tất nhưng không có nội dung từ màn hình.',
    usage:'Giới hạn sử dụng',usageText:(label)=>`Mỗi ảnh là một lần gọi. Các lần gọi tính vào giới hạn sử dụng của gói đăng ký ${label} của bạn.`},
  en:{cardTitle:'Send pictures of the video to an AI service?',frames:'Frames',provider:'Provider',cost:'Estimated cost',costUnknown:'The cost cannot be estimated',
    costKnown:(amount)=>`About ${amount} USD (rough estimate)`,leave:(label)=>`Pictures of this video leave this computer and go to ${label}.`,
    changed:'The question changed since you saw it. Check the new one and answer it again.',yes:'Send the pictures',no:'Do not send',declineHint:'If you do not send, the job still finishes, without screen content.',
    settingsTitle:'Picture reading',settingsPurpose:'Reads slides, charts and scanned PDFs.',settingsProvider:'Read pictures with',off:'Off (default)',cannotRead:' · cannot read pictures',
    settingsHint:'Each picture is one call.',
    usage:'Usage limits',usageText:(label)=>`Each picture is one call. The calls count against the usage limits of your ${label} subscription.`}
};
const pictureText=key=>(PICTURE_TEXT[state.settings?.preferences?.language]||PICTURE_TEXT.vi)[key];
function pictureCard(approval){
  const label=escapeHTML(approval.provider_label||approval.provider);const estimate=approval.estimate||{};
  const amount=estimate.known&&Number.isFinite(estimate.amount)?estimate.amount.toFixed(estimate.amount<1?3:2):'';
  const cost=estimate.known?pictureText('costKnown')(amount):pictureText('costUnknown');
  // A subscription provider has no price for a picture: the card shows what counts against its usage limits, and no money figure.
  const costRow=approval.subscription===true?`<dt>${pictureText('usage')}</dt><dd id="screen-usage">${escapeHTML(pictureText('usageText')(approval.provider_label||approval.provider))}</dd>`:`<dt>${pictureText('cost')}</dt><dd id="screen-cost">${escapeHTML(cost)}</dd>`;
  return`<section class="job-approval screen-approval" id="screen-approval" data-provider="${escapeHTML(approval.provider)}" data-model="${escapeHTML(approval.model)}" data-frames="${escapeHTML(approval.frames)}"><h3>${icon('lock')}${pictureText('cardTitle')}</h3><p id="screen-leave">${pictureText('leave')(label)}</p><dl><dt>${pictureText('frames')}</dt><dd id="screen-frames">${escapeHTML(approval.frames)}</dd><dt>${pictureText('provider')}</dt><dd id="screen-provider">${label} · ${escapeHTML(approval.model)}</dd>${costRow}</dl><div class="button-row"><button type="button" id="approve-pictures" class="button primary">${pictureText('yes')}</button><button type="button" id="decline-pictures" class="button secondary">${pictureText('no')}</button></div><p class="hint">${pictureText('declineHint')}</p></section>`;
}
// Change local-sources-r2 (T4): the card of a PDF whose pages are read as pictures. It is the card of the frames of a video
// (same answer route; it shows only above 100 pages), with the words of pages; its words are English, like the other new words
// of this change. More than 100 pages need a second tick, which the engine checks too.
const pagesWord=count=>`${count} ${count===1?'page':'pages'}`;
function pdfPagesCard(approval){
  const label=escapeHTML(approval.provider_label||approval.provider);const estimate=approval.estimate||{};
  const pages=Number(approval.pages)||Number(approval.frames)||0;const total=Number(approval.total_pages)||pages;const many=approval.needs_second_tick===true;
  const amount=estimate.known&&Number.isFinite(estimate.amount)?estimate.amount.toFixed(estimate.amount<1?3:2):'';
  const cost=estimate.known?PICTURE_TEXT.en.costKnown(amount):PICTURE_TEXT.en.costUnknown;
  const costRow=approval.subscription===true?`<dt>Usage limits</dt><dd id="screen-usage">${escapeHTML(PICTURE_TEXT.en.usageText(approval.provider_label||approval.provider))}</dd>`:`<dt>Estimated cost</dt><dd id="screen-cost">${escapeHTML(cost)}</dd>`;
  const rest=total>pages?` The other ${pagesWord(total-pages)} keep the text that was read from the file.`:'';
  return`<section class="job-approval screen-approval pdf-approval" id="screen-approval" data-provider="${escapeHTML(approval.provider)}" data-model="${escapeHTML(approval.model)}" data-frames="${escapeHTML(pages)}" data-many="${many}"><h3>${icon('lock')}<span id="pdf-card-title">Read ${pagesWord(pages)} as pictures with ${label}?</span></h3><p id="pdf-card-headline">${escapeHTML(approval.headline||'This PDF has no readable text.')}</p><p id="screen-leave">The pictures of ${pagesWord(pages)} of ${escapeHTML(approval.file_name||'this PDF')} leave this computer and go to ${label}.${escapeHTML(rest)}</p><dl><dt>Pages to read</dt><dd id="screen-frames">${pages} of ${total}</dd><dt>Provider</dt><dd id="screen-provider">${label} · ${escapeHTML(approval.model)}</dd>${costRow}</dl>${many?`<p class="hint" id="pdf-many-warning">This is more than 100 pages. Each page is one picture sent to ${label}.</p><label class="check"><input id="pdf-many-confirm" type="checkbox">I want to send more than 100 page pictures</label>`:''}<div class="button-row"><button type="button" id="approve-pictures" class="button primary"${many?' disabled':''}>Read the pages as pictures</button><button type="button" id="decline-pictures" class="button secondary">Do not send</button></div><p class="hint">If you do not send, the job ends and nothing is sent.</p></section>`;
}
// The card of a PDF job that cannot ask yet: no picture provider that reads pictures is chosen. It has nothing to answer.
function pdfSetupCard(approval){
  const pages=Number(approval.pages)||0;const total=Number(approval.total_pages)||pages;
  return`<section class="job-approval screen-approval pdf-approval" id="pdf-setup"><h3>${icon('lock')}${escapeHTML(approval.headline||'This PDF has no readable text.')}</h3><p id="pdf-setup-message">${escapeHTML(approval.message||'')}.</p><p class="hint">${pagesWord(pages)} of ${total} need to be read as pictures. Choose a service in Settings, then press Check again to send them.</p><div class="button-row"><button type="button" class="button primary" data-view="settings/defaults">Open Settings</button><button type="button" id="pdf-check-again" class="button secondary">Check again</button></div></section>`;
}
// The Settings controls: the choice lists only the providers that can read pictures (and a saved choice that
// no longer can, marked, so the page shows what is saved).
// The Settings block is English like the rest of Settings; the cards of a job still follow the language of the Settings.
const settingsPictureText=key=>PICTURE_TEXT.en[key];
function renderPictureSettings(result){
  const prefs=result.preferences;const chosen=prefs.picture_provider||'off';const options=result.picture_providers||[];
  document.querySelectorAll('[data-pt]').forEach(element=>{element.textContent=settingsPictureText(element.dataset.pt);});
  const readable=options.filter(option=>option.can_read);
  const saved=options.find(option=>option.id===chosen);
  const rows=[`<option value="off">${escapeHTML(settingsPictureText('off'))}</option>`,...readable.map(option=>{const lacks=lacksKey(option.id,prefs,result.credentials);return`<option value="${escapeHTML(option.id)}"${lacks&&option.id!==chosen?' disabled':''}>${escapeHTML(option.label)} · ${escapeHTML(option.model)}${lacks?NEEDS_KEY:''}</option>`;})];
  if(chosen!=='off'&&!readable.some(option=>option.id===chosen))rows.push(`<option value="${escapeHTML(chosen)}">${escapeHTML(saved?.label||chosen)}${escapeHTML(settingsPictureText('cannotRead'))}</option>`);
  $('settings-picture-provider').innerHTML=rows.join('');$('settings-picture-provider').value=chosen;
}
// Illustration Image (change ai-illustrations, I3; names and words by the owner, 2026-12-11 and 2026-12-12). The words of this
// Settings section are English whatever the language of the Settings, like the other tabs of Settings (Services API Key and the rest);
// the words of the slide editor follow the language of the deck (see ILLUSTRATION_EDITOR).
const ILLUSTRATION_TEXT={nav:'Illustration Image',title:'Illustration Image',lede:'A slide can have an illustration that the AI draws. Choose the style and the service here; you make a picture from the slide editor.',
  styleLegend:'Picture style',styleIllustration:'Illustration',styleIllustrationHint:'Flat shapes in the colours of the lesson. Uses your subscription at no extra cost.',styleIllustrationBilledHint:'Flat shapes in the colours of the lesson.',
  styleRealistic:'Realistic picture',styleRealisticReason:'A lifelike, photo-like picture. Needs Codex, Gemini or an OpenAI-compatible service.',
  styleRealisticSvgOnly:'A lifelike, photo-like picture. Claude cannot make one; choose Codex, Gemini or an OpenAI-compatible service.',styleRealisticHint:'A lifelike picture from the service you chose.',
  providerLabel:'Picture service',off:'Off (default)',
  providerHint:'When off, the app makes no pictures.',
  hintClaude:'Claude draws the picture as an SVG drawing. It uses your Claude subscription.',
  hintCodex:'Codex makes the picture with its image tool. It uses your Codex subscription.',
  hintPaid:'The picture is made through the API of this connection, with the key saved in it.',
  hintMissing:'This service cannot make pictures now. Fix what its name in the list marks, then choose it again.',
  noService:'No picture service is ready. Install Claude Code or Codex and sign in, or add a Gemini or OpenAI-compatible connection in Services API Key.',
  leaves:'The text of a slide goes to the service you choose here, to draw its picture, and each picture counts against the usage limits of the subscription.',
  billedGoogle:'Each picture is billed to your Google account; these models have no free tier. You are asked first, with the price.',
  leavesBilled:'The text of a slide goes to the service you choose here, to draw its picture.',
  billed:'Each picture is billed to your account at the service you chose. Set a price per picture in its connection to see it before a picture is made.',
  addGemini:'Gemini – add a connection in Services API Key',addOpenAi:'OpenAI compatible – add a connection in Services API Key',
  toolMissing:' · tool not found',svgOnly:' (SVG only)',keyMissing:' · key missing',modelMissing:' · model missing',addressMissing:' · address missing'};
const illustrationText=key=>ILLUSTRATION_TEXT[key];
// The name of the service that draws, as the person knows it: the tool, then its model when one is named.
const illustrationService=option=>{const model=option.model&&option.model!=='CLI default'?` · ${option.model}`:'';
  if(option.id==='claude_code')return`Claude${model}${illustrationText('svgOnly')}`;
  if(option.id==='codex')return`Codex${model}`;
  return`${option.kind==='openai'?'OpenAI compatible':'Gemini'} · ${option.label}${option.image_models?'':model}`;};
// Why a service in the list cannot make a picture yet, as a suffix of its line.
const ILLUSTRATION_MISSING={tool_missing:'toolMissing',key_missing:'keyMissing',model_missing:'modelMissing',address_missing:'addressMissing'};
// The service choice lists every service in this order: Off, Claude Code, Codex, the Gemini connections, the OpenAI-compatible
// connections. When no connection of a protocol is saved, one disabled hint row stands in its place (it says where to add one, it
// is no service, and it can never be the choice). A service whose tool or key is missing is listed, marked, and cannot be chosen.
// A saved choice that is no longer a service is kept, marked.
// The style "Realistic picture" can be chosen only with a service that makes pictures (not with Claude, which draws only).
function renderIllustrationSettings(result){
  const prefs=result.preferences;const chosen=prefs.illustration_provider||'off';const services=result.illustration_providers||[];
  state.illustrationServices=services;
  document.querySelectorAll('[data-it]').forEach(element=>{element.textContent=illustrationText(element.dataset.it);});
  const mark=option=>option.can_make?'':illustrationText(ILLUSTRATION_MISSING[option.reason]||'toolMissing');
  const row=option=>`<option value="${escapeHTML(option.id)}"${option.can_make||option.id===chosen?'':' disabled'}>${escapeHTML(illustrationService(option)+mark(option))}</option>`;
  const hintRow=(kind,key)=>`<option value="hint:${kind}" disabled>${escapeHTML(illustrationText(key))}</option>`;
  const ofKind=kind=>services.filter(option=>option.kind===kind);
  const paid=(kind,key)=>ofKind(kind).length?ofKind(kind).map(row):[hintRow(kind,key)];
  const rows=[`<option value="off">${escapeHTML(illustrationText('off'))}</option>`,...services.filter(option=>option.kind!=='gemini'&&option.kind!=='openai').map(row),...paid('gemini','addGemini'),...paid('openai','addOpenAi')];
  if(chosen!=='off'&&!services.some(option=>option.id===chosen))rows.push(`<option value="${escapeHTML(chosen)}">${escapeHTML(chosen)}${escapeHTML(illustrationText('toolMissing'))}</option>`);
  $('settings-illustration-provider').innerHTML=rows.join('');$('settings-illustration-provider').value=chosen;
  checkRadio('settings-illustration-style',prefs.illustration_style||'illustration');
  paintIllustrationChoice();
}
// What the service chosen now means, at once and before anything is saved: the hint under the list says what that service does;
// the realistic picture can be chosen only with a service that makes pictures. When the choice turns to a service that cannot
// make the checked style, the style turns back to Illustration (the engine refuses the other combination), and the person sees why.
function paintIllustrationChoice(){
  // A hint row is not a service. It cannot be clicked, and a choice that a script forces on it is put back to the saved choice.
  if($('settings-illustration-provider').value.startsWith('hint:'))$('settings-illustration-provider').value=state.settings?.preferences?.illustration_provider||'off';
  const id=$('settings-illustration-provider').value,services=state.illustrationServices||[],service=services.find(option=>option.id===id);
  $('settings-illustration-provider-hint').textContent=illustrationText(id==='off'?(services.some(option=>option.can_make)?'providerHint':'noService'):!service||!service.can_make?'hintMissing':service.id==='claude_code'?'hintClaude':service.id==='codex'?'hintCodex':'hintPaid');
  const realistic=document.querySelector('input[name="settings-illustration-style"][value="realistic"]');
  const can=Boolean(service&&service.styles.includes('realistic'));
  realistic.disabled=!can;
  $('settings-realistic-reason').textContent=illustrationText(can?'styleRealisticHint':service?'styleRealisticSvgOnly':'styleRealisticReason');
  if(!can&&realistic.checked)checkRadio('settings-illustration-style','illustration');
  $('settings-illustration-bill').hidden=!(service&&service.billed);
  $('settings-illustration-bill').textContent=illustrationText(service?.image_models?'billedGoogle':'billed');
  // What a subscription costs nothing extra for is billed by a paid service.
  const billed=Boolean(service&&service.billed);
  $('settings-illustration-hint').textContent=illustrationText(billed?'styleIllustrationBilledHint':'styleIllustrationHint');
  $('settings-illustration-leave').textContent=illustrationText(billed?'leavesBilled':'leaves');
}
// What leaves the computer and what counts against it, said once a subscription tool is the chosen picture reader.
// A transcription service is chosen only once its key is saved (Local needs none). The saved choice stays, marked, so that the
// list shows what is saved.
const TRANSCRIPTION_KEYED=['soniox','groq'];
function paintTranscriptionChoices(){
  document.querySelectorAll('[data-workflow] option').forEach(option=>{
    if(!TRANSCRIPTION_KEYED.includes(option.value))return;
    option.dataset.label??=option.textContent;
    const lacks=!state.settings?.credentials?.[option.value]?.configured;
    option.textContent=option.dataset.label.split(' · ')[0]+(lacks?NEEDS_KEY:option.dataset.label.slice(option.dataset.label.indexOf(' · ')));
    option.disabled=lacks&&option.value!==option.parentElement.value;
  });
}
function renderJob(){const job=state.jobs.find(item=>item.id===state.selectedJob);if(!job){const detail=$('job-detail');detail.dataset.jobId=state.jobs.length?'':'none';detail.innerHTML=state.jobs.length?'<p class="muted">Choose a job to see its progress.</p>':NO_JOBS;return;}const focused=document.activeElement;if(focused&&$('job-detail').contains(focused)&&['INPUT','SELECT','TEXTAREA'].includes(focused.tagName))return;if(isVideoJob(job)){showJob(job,videoJobMarkup(job));return;}const progress=job.progress||{};const preferences=job.input.preferences;const units=Number.isFinite(progress.total)&&progress.total>0?`<p class="progress-units">${Math.min(progress.completed||0,progress.total)} of ${progress.total} units completed in this stage</p>`:'';const source=isSlideAdd(job)?`Slides added to a saved deck from your content · ${escapeHTML(providerName(preferences.provider,preferences.api_connections))}`:isAsk(job)?`New words for a selected text, asked in the editor · ${escapeHTML(providerName(preferences.provider,preferences.api_connections))}`:null;let content=`<h2>${escapeHTML(jobTitle(job))}</h2><p class="job-source">${source??`${job.input.url?`<span class="job-url">${escapeHTML(job.input.url)}</span><br>`:''}${preferences.output_format==='lecture'?`Lecture slides · ${escapeHTML(lookName(preferences.slide_theme))} · `:''}${job.input.recording_type?escapeHTML(workflowNames[job.input.recording_type])+' · ':''}${preferences.language==='vi'?'Vietnamese':'English'} · ${escapeHTML(providerName(preferences.provider,preferences.api_connections))} · ${escapeHTML(preferences.knowledge_level)}${job.input.video?`<br><span lang="${videoLanguage()}">${escapeHTML(videoWords().withVideo(videoWords()[job.input.video.format]))}</span>`:''}${preferences.learning_goal?`<br>Goal: ${escapeHTML(preferences.learning_goal)}`:''}`}</p><div class="job-stage">${routeMarkup(job)}<strong>${escapeHTML(jobLabel(job))}</strong><p>${escapeHTML(progress.message||'Waiting for the worker.')}</p>${units}</div>`;
  if(job.state==='waiting_for_quota'){const when=new Date(job.next_run_at*1000).toLocaleTimeString();content+=`<p class="muted">Next attempt: ${escapeHTML(when)}. Finished sections are saved.</p>`;}
  if(job.error){if(!(job.state==='awaiting_approval'&&job.approval?.reason===job.error.message))content+=job.state==='failed'?`<div class="form-error">${escapeHTML(job.error.message)}</div>`:`<div class="callout"><p>${escapeHTML(job.error.message)}</p></div>`;if(job.error.diagnostics)content+=`<details class="advanced"><summary>Diagnostic details (no key or ${isDocumentJob(job)?'document':'transcript'} text)</summary><pre class="diagnostic-log">${escapeHTML(JSON.stringify(job.error.diagnostics,null,2))}</pre></details>`;}
  if(job.state==='awaiting_approval'&&job.approval?.kind==='screen_pictures')content+=job.approval.source==='pdf_pages'?pdfPagesCard(job.approval):pictureCard(job.approval);
  else if(job.state==='awaiting_approval'&&job.approval?.kind==='pdf_pages_setup')content+=pdfSetupCard(job.approval);
  else if(job.state==='awaiting_approval'&&job.approval){const approval=job.approval;const service=approval.provider==='local'?`Local (${localModelName(approval.model)})`:transcriptionName(approval.provider);content+=`<section class="job-approval"><h3>${icon('mic')}Approve audio transcription</h3><p>${escapeHTML(approval.reason)}</p><dl>${approval.workflow?`<dt>Source</dt><dd>${escapeHTML(workflowNames[approval.workflow]||approval.workflow)} · set in Settings</dd>`:''}<dt>Provider</dt><dd>${service} · ${escapeHTML(approval.model)}</dd><dt>Speakers</dt><dd>${approval.speaker_labels?'Labelled automatically (Speaker 1, Speaker 2…)':'Not separated'}</dd><dt>Duration</dt><dd>${approval.duration?`${Math.ceil(approval.duration/60)} minutes`:'Not yet known'}</dd><dt>Quota</dt><dd>${escapeHTML(approval.quota||'Remaining quota is unknown.')}</dd><dt>Billing</dt><dd>${approval.local?'Free · runs on this computer':approval.free_only?'Free account only':'Paid route selected'}</dd></dl>${trackMarkup(job)}${approval.local?`<p>Continuing ${job.input.kind==='audio_import'?'transcribes this saved audio':'downloads this video’s audio and transcribes it'} on this computer. Nothing is uploaded. The transcript keeps source timing.</p><label class="check"><input id="audio-consent" type="checkbox">I approve transcribing this source on this computer with ${escapeHTML(localModelName(approval.model))}.</label><button type="button" id="approve-audio" class="button primary">Transcribe on this computer</button></section>`:`<p>Continuing ${job.input.kind==='audio_import'?'uploads this saved audio':'downloads this video’s audio and uploads it'} to ${service}. The transcript keeps source timing.</p><label class="check"><input id="audio-consent" type="checkbox">I approve audio processing for this source and ${service} model.</label>${approval.free_only?`<label class="check"><input id="free-confirm" type="checkbox">I checked ${service}: this key uses a Free account with no paid billing.</label>`:`<label class="check"><input id="paid-audio-confirm" type="checkbox">I approve paid ${service} transcription for this source.</label>`}<button type="button" id="approve-audio" class="button primary">Continue with ${service}</button><p class="hint">The app cannot read or enforce your ${service} billing plan. Confirm it in your account before continuing.</p></section>`}`;if(approval.languages?.length){content+=`<form id="language-retry" class="callout"><label for="retry-source-language">Available caption languages</label><select id="retry-source-language">${approval.languages.map(lang=>`<option value="${escapeHTML(lang.code)}">${escapeHTML(lang.name||lang.code)}${lang.generated?' · auto-generated':''}</option>`).join('')}</select><button class="button secondary" type="submit">Retry these captions</button></form>`;}}
  if(job.state==='complete'&&isSlideAdd(job))content+=`<div class="button-row"><button type="button" class="button primary" data-open="${job.generation_id}" data-deck="true">Open the slides${icon('arrow-right')}</button></div>`;
  else if(isAsk(job)){if(job.state==='failed')content+=`<p class="muted">Nothing changes before you choose Apply in the editor. To ask again, open it and select the text.</p><div class="button-row"><button type="button" class="button secondary" data-open="${job.input.generation_id}" data-deck="${Boolean(job.input.deck)}">${job.input.deck?'Open the slides':'Open the page'}${icon('arrow-right')}</button></div>`;}
  else if(job.state==='complete'){
    content+=`<div class="button-row"><button type="button" class="button primary" data-open="${job.generation_id}" data-deck="${preferences.output_format==='lecture'}">${preferences.output_format==='lecture'?'Present lecture slides':'Explore learning page'}${icon('arrow-right')}</button><a class="button secondary" href="/api/generations/${job.generation_id}/export">${icon('download')}Export HTML</a></div>`;
    const info=state.generationInfo[job.generation_id];
    if(info&&info!=='loading')content+=`<details class="advanced"><summary>Generation details</summary><p class="hint">Provider: ${escapeHTML(info.provider_name||providerName(info.provider,preferences.api_connections))} · model: ${escapeHTML(info.model)}<br>Tokens sent to AI: ${tokenCount(info.input_tokens,'Unavailable')} · written by AI: ${tokenCount(info.output_tokens,'Unavailable')}<br>Tokens are the small pieces of text AI services count. K means thousand, M means million.<br>${escapeHTML(info.usage_scope)}<br>Subscription allowance: unknown. Billed cost: unavailable.</p>${stageTable(info)}</details>`;
    else if(!info){state.generationInfo[job.generation_id]='loading';json(`/api/generations/${job.generation_id}/details`).then(value=>{state.generationInfo[job.generation_id]=value;if(state.selectedJob===job.id)renderJob();}).catch(()=>{state.generationInfo[job.generation_id]={provider:preferences.provider,model:preferences.model||'Provider default',input_tokens:null,output_tokens:null,usage_scope:'Usage records are unavailable.'};});}
  }
  else if(['failed','cancelled','waiting_for_quota'].includes(job.state))content+=`<form id="retry-form"><label for="retry-provider">Retry with AI provider</label><select id="retry-provider">${providerOptions(preferences.provider)}</select><label class="check"><input id="retry-paid" type="checkbox">I approve API requests for this retry. Hosted providers may charge.</label><button class="button primary" type="submit">Retry saved work</button></form>`;
  if(job.state!=='complete'&&job.state!=='cancelled'&&job.state!=='joined'&&!(isAsk(job)&&job.state==='failed'))content+=`<div class="button-row section-gap"><button type="button" class="button quiet" data-cancel="${job.id}">${icon('close')}Cancel processing</button></div>`;
  if(['failed','cancelled','awaiting_approval','waiting_for_quota'].includes(job.state)&&!isSlideAdd(job)&&!isAsk(job)&&!(job.state==='awaiting_approval'&&['screen_pictures','pdf_pages_setup'].includes(job.approval?.kind)))content+=`<details class="recovery"><summary>${isDocumentJob(job)?'Import the document as text':'Import a replacement transcript'}</summary><form id="recover-form"><label for="recover-file">TXT, SRT, VTT, or JSON</label><input id="recover-file" type="file" accept=".txt,.srt,.vtt,.json" required><button class="button secondary" type="submit">${isDocumentJob(job)?'Use this document':'Use this transcript'}</button></form><button type="button" id="delete-audio" class="button quiet">Delete temporary audio</button></details>`;
  showJob(job,content);
}
// Keep selected checkbox values through polling, while stage updates remain visible.
function showJob(job,content){
  const detail=$('job-detail');
  const sameJob=detail.dataset.jobId===job.id;
  const checked=sameJob?[...detail.querySelectorAll('input[type=checkbox]:checked')].map(input=>input.id):[];
  const expanded=sameJob?new Set([...detail.querySelectorAll('details[open] summary')].map(summary=>summary.textContent)):new Set();
  const track=sameJob&&$('audio-track')?$('audio-track').value:null;
  // The control with the keyboard focus is found again by what it is and says: neither changes with the progress.
  const sameControl=focused=>item=>item.tagName===focused.tagName&&item.id===focused.id&&item.textContent===focused.textContent;
  const held=sameJob&&detail.contains(document.activeElement)?sameControl(document.activeElement):null;
  detail.innerHTML=content;detail.dataset.jobId=job.id;if(track!==null&&$('audio-track'))$('audio-track').value=track;
  checked.forEach(id=>{if($(id))$(id).checked=true;});
  detail.querySelectorAll('details summary').forEach(summary=>{if(expanded.has(summary.textContent))summary.parentElement.open=true;});
  if(held)[...detail.querySelectorAll('button,a,summary')].find(held)?.focus({preventScroll:true});
}
// The answer carries the card as it was shown (provider, model, frames); if the question changed since, the engine refuses and the current card is shown.
async function answerPictures(yes){const card=$('screen-approval');if(!card)return;const body={approved:yes,provider:card.dataset.provider,model:card.dataset.model,frames:Number(card.dataset.frames)};if(yes&&$('pdf-many-confirm')?.checked)body.confirm_many=true;try{const result=await json(`/api/jobs/${state.selectedJob}/approve`,{method:'POST',body:JSON.stringify(body)});state.selectedJob=result.id;await refreshJobs();renderJob();}catch(error){notice(/question changed/.test(error.message)?pictureText('changed'):error.message,true);await refreshJobs();renderJob();}}
async function jobAction(path,body){try{const result=await json(`/api/jobs/${state.selectedJob}/${path}`,{method:'POST',body:JSON.stringify(body||{})});state.selectedJob=result.id;await refreshJobs();renderJob();}catch(error){notice(error.message,true);}}
function saveBlob(blob,response,fallback){const link=document.createElement('a');const url=URL.createObjectURL(blob);link.href=url;link.download=(response.headers.get('content-disposition')?.match(/filename="?([^";]+)/)?.[1])||fallback;document.body.append(link);link.click();link.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);}
async function downloadBackup(){const button=$('backup-button');button.disabled=true;try{const response=await api('/api/backup',{method:'POST'});const blob=await response.blob();const link=document.createElement('a');const url=URL.createObjectURL(blob);link.href=url;link.download=(response.headers.get('content-disposition')?.match(/filename="?([^";]+)/)?.[1])||'distill-backup.zip';document.body.append(link);link.click();link.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);notice('Backup downloaded. API keys are excluded.');}catch(error){notice(error.message,true);}finally{button.disabled=false;}}

document.addEventListener('click',async event=>{const button=event.target.closest('button,a');if(!button){const card=event.target.closest('[data-card]');if(card&&!String(getSelection()))openPage(card.dataset.card,card.dataset.deck==='true');return;}try{if(button.id==='add-connection'||button.id==='cancel-connection'||button.dataset.editConnection||button.dataset.defaultConnection||button.dataset.deleteConnection){await connectionAction(button);}else if(button.dataset.view){event.preventDefault();setView(button.dataset.view);}else if(button.id==='reader-export'){event.preventDefault();await askRelease();}else if(button.id==='drop-zone')openPicker();else if(button.id==='change-file'){state.chosen=null;state.queue=[];showChosen();openPicker();}else if(button.dataset.batchMove!==undefined){const [from,step]=button.dataset.batchMove.split(':').map(Number),to=from+step;if(to>=0&&to<state.queue.length){const[item]=state.queue.splice(from,1);state.queue.splice(to,0,item);}showChosen();}else if(button.dataset.batchRemove!==undefined){state.queue.splice(Number(button.dataset.batchRemove),1);if(state.queue.length===1){state.chosen=state.queue[0];state.queue=[];}showChosen();}else if(button.dataset.input)inputMode(button.dataset.input);else if(button.dataset.output)outputMode(button.dataset.output);else if(button.dataset.look)lookMode(button.dataset.look);else if(button.dataset.recording)recordingMode(button.dataset.recording);else if(button.dataset.paper)paperMode(button.dataset.paper);else if(button.dataset.open)openPage(button.dataset.open,button.dataset.deck==='true');else if(button.dataset.job){state.selectedJob=button.dataset.job;renderJob();document.querySelectorAll('[data-job]').forEach(item=>item.classList.toggle('selected',item.dataset.job===state.selectedJob));if(matchMedia('(max-width:899px)').matches)$('job-detail').scrollIntoView({block:'start',behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'auto':'smooth'});}else if(button.dataset.cancel){state.selectedJob=button.dataset.cancel;await jobAction('cancel');}else if(button.dataset.delete){const saved=[...state.library,...(state.recent||[])].find(item=>item.id===button.dataset.delete);if(await askSure('Delete this saved version?',`${saved?`“${saved.title}” and its`:'Its'} source files are deleted. Other versions stay in your library.`,'Delete version')){await json('/api/generations/'+button.dataset.delete,{method:'DELETE'});await loadLibrary();await refreshJobs();notice('Saved version deleted.');}}else if(button.id==='regenerate-button')await createPage(true);else if(button.id==='existing-video'){const choice=videoChoice();if(choice)await openVideoDialog({piece:button.dataset.piece,...choice,from:'start'});}else if(button.id==='approve-audio'){if(!$('audio-consent').checked)throw new Error('Approve audio processing for this source before continuing.');await jobAction('approve',{approved:true,free_account_confirmed:Boolean($('free-confirm')?.checked),paid_usage_approved:Boolean($('paid-audio-confirm')?.checked),audio_track:$('audio-track')?Number($('audio-track').value):undefined});}else if(button.id==='approve-pictures'||button.id==='decline-pictures'){const yes=button.id==='approve-pictures';await answerPictures(yes);}else if(button.id==='pdf-check-again'){const job=state.jobs.find(item=>item.id===state.selectedJob);await jobAction('retry',{paid_usage_approved:Boolean(job?.input?.preferences?.paid_usage_approved)});}else if(button.id==='delete-audio'){await json(`/api/jobs/${state.selectedJob}/audio`,{method:'DELETE'});notice('Temporary audio deleted. Saved text and pages are kept.');}else if(button.dataset.removeKey){await json('/api/credentials/'+button.dataset.removeKey,{method:'DELETE'});await loadSettings(false);notice(button.dataset.removeKey===VOICE_KEY?videoWords().keyRemoved:'Saved key removed. Environment keys, if present, must be removed outside the app.');}}catch(error){notice(error.message,true);}});
document.addEventListener('submit',async event=>{const form=event.target;event.preventDefault();try{if(form.id==='new-form')await createPage();else if(form.id==='retry-form')await jobAction('retry',{provider:$('retry-provider').value,paid_usage_approved:$('retry-paid').checked});else if(form.id==='language-retry')await jobAction('retry',{source_language:$('retry-source-language').value});else if(form.id==='recover-form'){const body=new FormData();body.append('file',$('recover-file').files[0]);await json(`/api/jobs/${state.selectedJob}/import`,{method:'POST',body});await refreshJobs();renderJob();}else if(form.id==='library-folder-form'){const button=$('library-folder-button');button.disabled=true;try{const result=await json('/api/library/location',{method:'PUT',body:JSON.stringify({path:$('library-folder').value.trim()})});await loadSettings(false);await loadLibrary();notice(result.message);}finally{button.disabled=false;}}else if(form.id==='export-form')await runExport();else if(form.id==='connection-editor')await saveConnection();else if(form.id==='settings-form'){await json('/api/settings',{method:'PUT',body:JSON.stringify(savedPreferences())});await loadSettings();notice('Preferences saved. New pages will use these defaults.');}else if(form.classList.contains('credential-form')){const provider=form.dataset.provider;const input=$(provider+'-key'),voice=provider===VOICE_KEY;if(!input.value.trim())throw new Error(voice?videoWords().keyEmpty:'Enter an API key first.');try{await json('/api/credentials/'+provider,{method:'PUT',body:JSON.stringify({key:input.value.trim()})});}catch(error){throw voice?new Error(videoWords().keyFailed):error;}input.value='';await loadSettings(false);notice(voice?videoWords().keySaved:'API key saved in the operating system credential store.');}}catch(error){notice(error.message,true);}});
$('new-provider').addEventListener('change',paidRow);
$('join-on').addEventListener('change',()=>{state.join=$('join-on').checked&&joinable();if(state.join)state.queue.sort(namesSayOrder()?byNumber:byName);showChosen();});
// The bar at the foot of the start sheet stays on the window: the form knows its height, so that the focus stays above it.
new ResizeObserver(()=>$('new-form').style.setProperty('--create-bar',`${$('create-bar').offsetHeight}px`)).observe($('create-bar'));
// A field that takes the focus shows only its caret, which scroll-margin does not cover: the whole field goes above the bar.
$('new-form').addEventListener('focusin',event=>{if(event.target.matches('textarea, input:not([type=checkbox])'))event.target.scrollIntoView({block:'nearest'});});
document.addEventListener('change',event=>{if(event.target.id==='pdf-many-confirm'&&$('approve-pictures'))$('approve-pictures').disabled=!event.target.checked;});
$('video-url').addEventListener('input',()=>$('video-url').removeAttribute('aria-invalid'));
// A rough time until the page is ready, under the source: asked of the engine (`POST /api/estimate`) when a link or a file is
// chosen and when the options change; shown rounded to 5 minutes. A link needs the video length, which the engine reads first.
const estimateState={key:'',token:0,timer:null};
function estimateText(seconds){const minutes=seconds/60;if(minutes<5)return'Under 5 min';const rounded=Math.round(minutes/5)*5,hours=Math.floor(rounded/60),rest=rounded%60;return'About '+(hours?`${hours} h${rest?` ${rest} min`:''}`:`${rounded} min`);}
function estimateRequest(){if(!state.settings)return null;const body={preferences:{provider:$('new-provider').value,output_format:state.output}};if(state.input==='youtube'){const link=$('video-url'),value=link.value.trim();if(!value||link.validity.typeMismatch||!/youtu\.?be/i.test(value))return null;body.url=value;return body;}const chosen=state.chosen;if(!chosen)return null;body.file={kind:chosen.kind,extension:chosen.name.includes('.')?chosen.name.split('.').pop().toLowerCase():'',size:chosen.size,recording_type:state.recording};return body;}
// The line keeps its own words; a chosen summary video is added at its end (video.js).
function setEstimate(text){$('estimate').dataset.text=text;paintEstimate();}
function paintEstimate(){const text=$('estimate').dataset.text;if(text)$('estimate').textContent=text+(videoChoice()?videoWords().estimate:'');}
function batchEstimate(){const line=$('estimate'),items=state.queue;const bodies=items.map(item=>({preferences:{provider:$('new-provider').value,output_format:state.output},file:{kind:item.kind,extension:item.name.includes('.')?item.name.split('.').pop().toLowerCase():'',size:item.size,recording_type:state.recording}}));const key=JSON.stringify(bodies);if(key===estimateState.key)return;clearTimeout(estimateState.timer);estimateState.key=key;const token=++estimateState.token;line.hidden=false;setEstimate('Estimating the time…');estimateState.timer=setTimeout(async()=>{try{const results=await Promise.all(bodies.map(body=>json('/api/estimate',{method:'POST',body:JSON.stringify(body)})));if(token!==estimateState.token)return;const seconds=results.reduce((sum,result)=>sum+(Number(result.seconds)||0),0);setEstimate(seconds?localText('batchEstimate')(items.length,estimateText(seconds)):'');if(!seconds)line.hidden=true;}catch{if(token===estimateState.token){estimateState.key='';line.hidden=true;}}},150);}
function scheduleEstimate(){if(state.input==='file'&&state.queue.length)return batchEstimate();const line=$('estimate'),body=estimateRequest();if(!body){clearTimeout(estimateState.timer);estimateState.key='';estimateState.token++;line.hidden=true;return;}const key=JSON.stringify(body);if(key===estimateState.key)return;clearTimeout(estimateState.timer);estimateState.key=key;const token=++estimateState.token;line.hidden=false;setEstimate(body.url?'Checking the video length…':'Estimating the time…');estimateState.timer=setTimeout(async()=>{try{const result=await json('/api/estimate',{method:'POST',body:JSON.stringify(body)});if(token!==estimateState.token)return;setEstimate(result.seconds==null?'The video length could not be read, so there is no time estimate.':`${estimateText(result.seconds)} until your ${state.output==='lecture'?'slides are':'page is'} ready · ${result.basis==='history'?'based on your earlier pages':'rough estimate'}`);}catch{if(token===estimateState.token){estimateState.key='';line.hidden=true;}}},body.url?600:150);}
// Paste a link: the Paste button reads the clipboard, and Ctrl+V works anywhere on the start page, not only inside the field.
function putLink(text){const value=String(text||'').trim();if(!value)return false;if(state.input!=='youtube')inputMode('youtube');const field=$('video-url');field.value=value;formError('');field.focus({preventScroll:true});renderDefaults();return true;}
$('paste-button').addEventListener('click',async()=>{$('video-url').focus({preventScroll:true});try{if(!putLink(await navigator.clipboard.readText()))notice('The clipboard has no text. Copy a link first.',true);}catch{notice('This app cannot read the clipboard here. Press Ctrl+V to paste the link.',true);}});
document.addEventListener('paste',event=>{if(state.view!=='new'||event.defaultPrevented||document.querySelector('dialog[open]')||event.target.closest?.('input, textarea, select, [contenteditable]'))return;const text=event.clipboardData?.getData('text/plain')||'';if(!/^\s*https?:\/\/\S+\s*$/i.test(text))return;event.preventDefault();putLink(text);});
// The chips under the form are pickers: a chip changes the same option as "Options for this page", for this page only.
const PICK_FIELDS={language:'new-language',knowledge_level:'new-level',provider:'new-provider'};
$('defaults-summary').addEventListener('input',event=>{const pick=event.target.closest?.('[data-pick]');if(!pick)return;event.stopPropagation();const key=pick.dataset.pick;if(key==='slide_theme')lookMode(pick.value);else{$(PICK_FIELDS[key]).value=pick.value;if(key==='provider')paidRow();else renderDefaults();}$('defaults-summary').querySelector(`[data-pick="${key}"]`)?.focus();});
$('defaults-summary').addEventListener('click',event=>{const open=event.target.closest?.('[data-open]');if(!open)return;$('page-options').open=true;$(open.dataset.open).focus();});
$('new-form').addEventListener('input',renderDefaults);
$('new-form').addEventListener('change',renderDefaults);
$('reset-page-options').addEventListener('click',()=>{if(state.settings){$('new-paid').checked=false;videoRowDone();applyDefaults(state.settings.preferences);$('page-options').open=false;}else earlyPage={};});
$('backup-button').addEventListener('click',downloadBackup);
$('settings-illustration-provider').addEventListener('change',paintIllustrationChoice);
$('view-settings').addEventListener('input',settingsChanged);
$('view-settings').addEventListener('change',settingsChanged);
$('view-settings').addEventListener('input',noteEarlyChange);
$('settings-discard').addEventListener('click',()=>loadSettings(false).catch(error=>notice(error.message,true)));
// Presented slides: the sandboxed reader frame cannot take full screen itself, so the workspace puts the frame in full screen.
// A deck takes keyboard focus when it opens, so arrows, N and F work at once.
// The area around the frame fills the screen, not the frame: an edit of the slides swaps in a new frame.
function toggleReaderFullscreen(){if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});else $('reader-frame').parentElement.requestFullscreen?.().catch(()=>{});}
// The deck says which slide is in view, and in edit mode what has changed; the frame cannot reach the app itself.
addEventListener('message',event=>{if(event.source!==$('reader-frame').contentWindow)return;const data=event.data||{};
  if(data.type==='distill-fullscreen')toggleReaderFullscreen();
  if(data.type==='distill-slide'&&Number.isInteger(data.slide)&&!state.editing){state.readerSlide=data.slide;state.readerSummary=Number.isInteger(data.summary)?data.summary:0;keepSlide();}
  // The choice of the reading notes (change reading-focus): the frame keeps nothing of its own, so the app keeps it.
  if(data.type==='distill-notes-chosen'&&['ask','pinned'].includes(data.notes)){try{localStorage.setItem('distill-notes',data.notes);}catch{}}
  if(data.type==='distill-notes-ask'){let notes='ask';try{notes=localStorage.getItem('distill-notes')||'ask';}catch{}tellFrame({type:'distill-notes',notes});}
  if(data.type==='distill-edit'&&state.editing&&Array.isArray(data.changes)&&Array.isArray(data.problems)){state.edit={version:String(data.version||''),changes:data.changes,removals:Array.isArray(data.removals)?data.removals:[],titles:data.titles&&typeof data.titles==='object'?data.titles:{},problems:data.problems,slide:Number(data.slide)||1,placeholders:Number(data.placeholders)||0};state.readerSlide=state.edit.slide;editStatus();}
  if(data.type==='distill-structure'&&state.editing&&data.op)structureOp(data.op).then(done=>{if(!done)tellFrame({type:'distill-refused'});});
  if(data.type==='distill-layout'&&state.editing&&Array.isArray(data.slide))openLayoutDialog(data.slide);
  if(data.type==='distill-picture'&&state.editing&&Array.isArray(data.slide)&&data.slide.length===2)openPicture(data);
  if(data.type==='distill-insert'&&state.editing&&Number.isInteger(data.part)&&Number.isInteger(data.at))openInsert(data);});
document.addEventListener('keydown',event=>{if(event.key.toLowerCase()!=='f'||event.ctrlKey||event.metaKey||event.altKey||!state.readerDeck||$('view-reader').hidden||event.target.closest?.('input, textarea, select'))return;event.preventDefault();toggleReaderFullscreen();});
// A structure edit loads the edit page again in a second frame under the one on screen (swapFrame); when the new page has
// loaded, the old one goes, so the owner never sees a blank frame between the two.
function frameLoaded(event){const frame=event.target;if(frame.id!=='reader-frame')return;document.querySelectorAll('.frame-wrap iframe:not(#reader-frame)').forEach(old=>old.remove());if(state.readerDeck&&!$('view-reader').hidden)frame.focus();if(state.editing)tellFrame({type:'distill-adding',busy:Boolean(state.adding)});}
$('reader-frame').addEventListener('load',frameLoaded);
// Edit slides: the frame shows the deck drawn from its saved records with its text editable in place, at the slide in
// view, and reports each change. Save sends the changes; the deck is drawn again with them and opens at the same slide.
// Removed blocks and titles wait for Save like text changes, and travel with it.
const blankEdit=slide=>({version:'',changes:[],removals:[],titles:{},problems:[],slide,placeholders:0});
const pendingCount=edit=>edit.changes.length+(edit.removals?.length||0)+Object.keys(edit.titles||{}).length;
// Each change of mode has its own address (r). With the address that the frame already shows, the browser only moves within the
// page: a page asked for a moment before still loads, and the frame then shows the other mode than the app.
function setEditing(on,slide=state.readerSlide||1){leaveAsk();state.editing=on;state.edit=blankEdit(slide);state.addError='';state.illustrationTick=null;if(on)resumeAdding();$('edit-bar').hidden=!on;['reader-look','reader-edit'].forEach(id=>$(id).hidden=on||!state.readerDeck);$('reader-export').hidden=on;reviewedShown(!on);paintVideoPanel();if(!on)loadPieceVideo();reloadFrame(`/api/generations/${state.readerId}/${on?'slides/edit':'page'}?r=${Date.now()}#slide-${slide}`);editStatus();}
function editStatus(){const edit=state.edit||blankEdit(1);const problem=edit.problems[0];const count=pendingCount(edit);const adding=state.adding&&state.adding.deck===state.readerId;const left=edit.placeholders?`${edit.placeholders} placeholder ${edit.placeholders===1?'text':'texts'} left on the slides.`:'';
  $('edit-add-stop').hidden=!adding;
  $('edit-status').textContent=askStatus()?askStatus():adding?`Adding slides… ${state.adding.message||'Waiting for the worker.'}`:state.addError&&!count?state.addError:problem?`Slide ${problem.slide}: ${problem.problem==='removal'?problem.message.charAt(0).toLowerCase()+problem.message.slice(1):problem.problem==='empty'?'a text is empty. Type it, or press Esc in it to put it back.':`a text is too long, ${problem.length} of ${problem.limit} characters.`}`:count?[`${count} ${count===1?'change':'changes'} not saved yet.`,left].filter(Boolean).join(' '):left||'Click a text on a slide to select it, click again to type. Notes are under each slide.';
  $('edit-status').classList.toggle('error',!adding&&(Boolean(problem)||Boolean(state.addError&&!count)));$('edit-save').disabled=!count||Boolean(problem)||Boolean(state.saving)||Boolean(adding)||Boolean(asking.phase);}
// A false answer means "not yet": with unsaved changes the app asks, and `go` takes the step again after a yes.
function leaveEdit(go){if(!state.editing)return true;const close=()=>setEditing(false,state.edit.slide);
  if(pendingCount(state.edit)||askHolds()){keepAddress(`#reader/${state.readerId}`);askSure('Discard your changes to these slides?',askHolds()?'The new text of the AI and your changes are not saved.':'Your changes are not saved.','Discard changes','Keep editing').then(yes=>{if(yes&&state.editing){close();go?.();}});return false;}
  close();return true;}
async function saveEdits(){const edit=state.edit;if(!pendingCount(edit)||edit.problems.length||pic.phase==='running'||asking.phase)return;state.saving=true;editStatus();
  try{await json(`/api/generations/${state.readerId}/slides`,{method:'PUT',body:JSON.stringify({version:edit.version,changes:edit.changes,removals:edit.removals,titles:edit.titles})});setEditing(false,edit.slide);notice(pendingCount(edit)>edit.changes.length?'Slides saved.':'Slide text saved.');}
  catch(error){notice(error.message,true);}finally{state.saving=false;editStatus();}}
$('reader-edit').addEventListener('click',()=>setEditing(true));
$('edit-cancel').addEventListener('click',()=>leaveEdit());
$('edit-save').addEventListener('click',saveEdits);
addEventListener('beforeunload',event=>{if(state.editing&&pendingCount(state.edit))event.preventDefault();});
// Look: one deck shown in another look, from the same swatches as the start form, with its saved changes. The deck's
// look is read from the server, which falls back as it draws the deck, so a deck made before looks existed shows right.
const deckLook={current:'',choice:''};
function pressDeckLook(look){deckLook.choice=look;document.querySelectorAll('[data-deck-look]').forEach(button=>button.setAttribute('aria-pressed',String(button.dataset.deckLook===look)));$('deck-look-apply').disabled=!look;}
async function openDeckLook(){const button=$('reader-look');button.disabled=true;
  try{const {look}=await json(`/api/generations/${state.readerId}/look`);const looks=state.settings?.looks||[];deckLook.current=look;
    $('deck-look-options').innerHTML=looks.map(item=>`<button type="button" data-deck-look="${escapeHTML(item.id)}" class="look-option" aria-pressed="false" aria-labelledby="deck-look-name-${escapeHTML(item.id)}" aria-describedby="deck-look-hint-${escapeHTML(item.id)}">${lookSwatch}<span id="deck-look-name-${escapeHTML(item.id)}" class="look-name">${escapeHTML(item.name)}</span><span id="deck-look-hint-${escapeHTML(item.id)}" class="look-hint">${escapeHTML(item.hint)}</span></button>`).join('');
    paintSwatches($('deck-look-options'),looks);pressDeckLook(look);$('deck-look-dialog').showModal();document.querySelector(`[data-deck-look="${CSS.escape(look)}"]`)?.focus();}
  catch(error){notice(error.message,true);}finally{button.disabled=false;}}
async function applyDeckLook(){const look=deckLook.choice,apply=$('deck-look-apply');if(!look)return;if(look===deckLook.current){$('deck-look-dialog').close();return;}apply.disabled=true;
  try{await json(`/api/generations/${state.readerId}/look`,{method:'PUT',body:JSON.stringify({look})});$('deck-look-dialog').close();reloadFrame(`/api/generations/${state.readerId}/page?r=${Date.now()}#slide-${state.readerSlide||1}`);notice(`These slides now show in ${lookName(look)}.`);}
  catch(error){notice(error.message,true);}finally{apply.disabled=false;}}
$('reader-look').addEventListener('click',openDeckLook);
$('deck-look-options').addEventListener('click',event=>{const button=event.target.closest('[data-deck-look]');if(button)pressDeckLook(button.dataset.deckLook);});
$('deck-look-apply').addEventListener('click',applyDeckLook);
$('deck-look-cancel').addEventListener('click',()=>$('deck-look-dialog').close());
// YouTube downloader: the installed yt-dlp, the newest release when asked, and an update that stays in this app's environment.
function ytdlpText(s){if(!s.installed)return'yt-dlp is not installed. Update installs it.';let text=`yt-dlp ${s.installed}`;if(s.latest_error)text+=` · ${s.latest_error}`;else if(s.latest)text+=s.update_available?` · ${s.latest} is available`:' · up to date';return text+(s.javascript_runtime?` · JavaScript challenges: ${s.javascript_runtime==='deno'?'Deno':'Node.js'}`:' · No Deno or Node.js found: some videos may not download');}
async function ytdlpStatus(check=false){try{const s=await json(`/api/tools/yt-dlp${check?'?check=true':''}`);$('ytdlp-status').textContent=ytdlpText(s);$('ytdlp-update').hidden=!(s.update_available||!s.installed);}catch(error){$('ytdlp-status').textContent=error.message;}}
$('ytdlp-check').addEventListener('click',async()=>{const button=$('ytdlp-check');button.disabled=true;$('ytdlp-status').textContent='Checking the newest yt-dlp release…';await ytdlpStatus(true);button.disabled=false;});
$('ytdlp-update').addEventListener('click',async()=>{const button=$('ytdlp-update');button.disabled=true;button.textContent='Updating…';$('ytdlp-status').textContent='Installing the newest yt-dlp. This can take a minute.';try{const result=await json('/api/tools/yt-dlp/update',{method:'POST'});notice(result.previous===result.installed?`yt-dlp ${result.installed} is already the newest release.`:`yt-dlp updated to ${result.installed}.`);await ytdlpStatus(true);}catch(error){notice(error.message,true);await ytdlpStatus();}finally{button.disabled=false;button.textContent='Update yt-dlp';}});
ytdlpStatus();
// FFmpeg: audio preparation needs it. A job installs it by itself when it is missing; this button does the same on request.
function ffmpegText(s){if(s.installing)return'Installing FFmpeg…';if(s.ready)return s.installed_by_app?'FFmpeg is ready. Distill installed it.':'FFmpeg is ready.';return`FFmpeg is not installed. It installs by itself at the first audio job, or you can install it now (about ${s.download_mb} MB).`;}
async function ffmpegStatus(){try{const s=await json('/api/tools/ffmpeg');$('ffmpeg-status').textContent=ffmpegText(s);$('ffmpeg-install').hidden=s.ready||s.installing;}catch(error){$('ffmpeg-status').textContent=error.message;}}
$('ffmpeg-install').addEventListener('click',async()=>{const button=$('ffmpeg-install');button.disabled=true;$('ffmpeg-status').textContent='Downloading and installing FFmpeg. This can take a few minutes.';try{await json('/api/tools/ffmpeg/install',{method:'POST'});notice('FFmpeg installed.');}catch(error){notice(error.message,true);}finally{button.disabled=false;await ffmpegStatus();}});
ffmpegStatus();
// Which copy of Distill this is (change app-version): the release number, the build mark and the build day that the engine reports, so a person can tell an upgrade from the copy before it. A window from another release than the engine gets a warning.
function appVersionText(a){return`Distill ${a.version} · ${a.build&&a.build!=='dev'?`build ${a.build}`:'development build'}${a.built?` · ${a.built}`:''}`;}
async function appVersion(){const line=$('app-version'),problem=$('app-version-problem');problem.hidden=true;try{const a=(await json('/api/health')).app;if(!a||typeof a.version!=='string')throw new Error('no version');line.textContent=appVersionText(a);if(a.shell&&a.shell!==a.version){problem.textContent=`The window is release ${a.shell} and the engine is release ${a.version}. Install Distill again, so that both parts are the same release.`;problem.hidden=false;}}catch{line.textContent='The version of this copy could not be read.';}}
appVersion();
// The local speech engine (change speech-engine-updates). GitHub is asked only when the person clicks.
const speechControls=['speech-check','speech-update','speech-previous','speech-card'];
let speechNewer=null,speechBusy=false;
function speechText(s){if(!s.installed)return'The speech engine is missing. Reinstall the app.';if(s.fixed)return'DISTILL_TRANSCRIBE names the speech engine on this computer, so Distill does not change it.';let text=`Version ${s.version}, ${s.source==='built-in'?'which came with Distill':'downloaded'}.`;if(s.changing)return`${text} A change of the speech engine is running.`;if(s.latest_error)text+=` ${s.latest_error}`;else if(speechNewer)text+=` Version ${speechNewer} is available.`;else if(s.latest)text+=' This is the newest version.';return text;}
function showSpeech(s){if(s.latest)speechNewer=s.update_available?s.latest:null;if(speechNewer===s.version)speechNewer=null;const own=s.installed&&!s.fixed;$('speech-status').textContent=speechText(s);$('speech-problem').textContent=s.problem||'';$('speech-problem').hidden=!s.problem;$('speech-check').hidden=!own;$('speech-update').hidden=!own||!speechNewer;$('speech-previous').hidden=!own||!s.previous;$('speech-previous').textContent=s.previous?`Use previous version (${s.previous})`:'Use previous version';$('speech-card').checked=Boolean(s.graphics_card);for(const id of speechControls)$(id).disabled=Boolean(s.changing)||(id==='speech-card'&&!own);}
async function speechStatus(check=false){if(speechBusy&&!check)return;try{showSpeech(await json(`/api/tools/speech-engine${check?'?check=true':''}`));}catch(error){$('speech-status').textContent=error.message;}}
// A change can take minutes: its buttons wait, and the row says what runs.
async function speechChange(path,options,working,done){speechBusy=true;const focused=document.activeElement;for(const id of speechControls)$(id).disabled=true;$('speech-status').textContent=working;try{notice(done(await json(path,{method:'POST',...options})));}catch(error){notice(error.message,true);}finally{speechBusy=false;await speechStatus();if(focused&&speechControls.includes(focused.id)&&!focused.hidden)focused.focus();}}
$('speech-check').addEventListener('click',async()=>{const button=$('speech-check');button.disabled=true;$('speech-status').textContent='Checking the newest release of the speech engine…';await speechStatus(true);button.disabled=false;});
$('speech-update').addEventListener('click',()=>speechChange('/api/tools/speech-engine/update',{},`Downloading and checking speech engine ${speechNewer}. This can take a few minutes.`,s=>{speechNewer=null;return s.updated?`Speech engine updated to ${s.version}.`:`Speech engine ${s.version} is already the newest version.`;}));
$('speech-previous').addEventListener('click',()=>speechChange('/api/tools/speech-engine/previous',{},'Switching to the previous version…',s=>`Speech engine ${s.version} is in use again.`));
$('speech-card').addEventListener('change',()=>{const on=$('speech-card').checked;speechChange('/api/tools/speech-engine/gpu',{body:JSON.stringify({on})},on?'Checking the graphics card. This can take a few minutes.':'Switching to the processor…',s=>s.graphics_card?'Jobs on this computer now use the graphics card.':'Jobs on this computer now use the processor.');});
speechStatus();
// The local speech models: each downloaded on request with its progress, and removed only after a confirmation.
let modelTimer=null;
const modelSize=bytes=>`${(bytes/1e9).toFixed(1)} GB`;
function modelText(m){if(m.downloading)return`Downloading the speech model: ${m.percent}% of ${modelSize(m.size)}.`;if(m.present)return m.own?`On this computer. It takes ${modelSize(m.size)}.`:'On this computer, in the folder that DISTILL_MODEL_DIR names. Distill does not remove it.';return`${m.error?`${m.error} `:''}Not on this computer. The download is about ${modelSize(m.size)}.`;}
const modelRow=id=>document.querySelector(`[data-speech-model="${id}"]`);
async function modelStatus(){clearTimeout(modelTimer);try{const{models}=await json('/api/tools/speech-models');for(const m of models){const row=modelRow(m.id);if(!row)continue;row.querySelector('.model-status').textContent=modelText(m);row.querySelector('.model-download').hidden=m.present||m.downloading;row.querySelector('.model-remove').hidden=!m.removable;}if(models.some(m=>m.downloading))modelTimer=setTimeout(modelStatus,1000);}catch(error){for(const item of document.querySelectorAll('.model-status'))item.textContent=error.message;}}
for(const row of document.querySelectorAll('[data-speech-model]')){const id=row.dataset.speechModel,name=localModelName(id),download=row.querySelector('.model-download'),remove=row.querySelector('.model-remove');
  download.setAttribute('aria-label',`Download the ${name} model`);remove.setAttribute('aria-label',`Remove the ${name} model`);
  download.addEventListener('click',async()=>{download.disabled=true;try{await json(`/api/tools/speech-models/${id}/download`,{method:'POST'});}catch(error){notice(error.message,true);}finally{download.disabled=false;await modelStatus();}});
  remove.addEventListener('click',async()=>{if(!await askSure(`Remove the ${name} speech model?`,'It is removed from this computer. The next local transcription that needs it downloads it again.','Remove model'))return;remove.disabled=true;try{await json(`/api/tools/speech-models/${id}`,{method:'DELETE'});notice(`${name} model removed.`);}catch(error){notice(error.message,true);}finally{remove.disabled=false;await modelStatus();}});}
modelStatus();
let searchTimer;$('library-search').addEventListener('input',()=>{clearTimeout(searchTimer);searchTimer=setTimeout(()=>loadLibrary().catch(error=>notice(error.message,true)),250);});$('library-language').addEventListener('change',()=>loadLibrary().catch(error=>notice(error.message,true)));
$('library-empty-action').addEventListener('click',()=>{if($('library-empty-action').dataset.view)return;$('library-search').value='';$('library-language').value='';loadLibrary().catch(error=>notice(error.message,true));$('library-search').focus();});
window.addEventListener('hashchange',followAddress);
// The actions of a piece in a small window (change reader-design-fixes).
function moreActions(open){const header=$('reader-more').closest('.reader-header');header.classList.toggle('more-open',open);$('reader-more').setAttribute('aria-expanded',String(open));}
$('reader-more').addEventListener('click',()=>moreActions($('reader-more').getAttribute('aria-expanded')!=='true'));
$('reader-theme').addEventListener('click',()=>$('theme-toggle').click());
document.addEventListener('click',event=>{if(!event.target.closest?.('#reader-more'))moreActions(false);});
document.addEventListener('keydown',event=>{if(event.key==='Escape'&&$('reader-more').getAttribute('aria-expanded')==='true'){moreActions(false);$('reader-more').focus();}});
async function poll(){try{await refreshJobs();followAdding();if(state.view==='library'&&state.jobs.some(job=>job.state==='complete'))await loadLibrary();}catch(error){if(state.view==='jobs')notice('The app is not reachable. Your saved work stays on this computer.',true);}setTimeout(poll,2500);}
$('source-file').addEventListener('change',event=>{const files=event.target.files;if(files.length)chooseUploads([...files]);});
$('drop-zone').addEventListener('dragover',event=>{event.preventDefault();dropOver(true);});
$('drop-zone').addEventListener('dragleave',()=>dropOver(false));
$('drop-zone').addEventListener('drop',event=>{event.preventDefault();dropOver(false);const files=event.dataTransfer?.files||[];if(!files.length)return refuseFile(localText('dropFailed'));chooseUploads([...files]);});
bindVideo();
// The page starts only when every script has run: the Library cards use release.js, which comes after this file.
document.addEventListener('DOMContentLoaded',async()=>{inputMode('youtube');applyLocalText();formatsReady=loadFormats();followAddress();if(!['','#new'].includes(location.hash))loadRecent();try{await loadSettings();await refreshJobs();if(state.view==='jobs')renderJob();poll();}catch(error){if(!state.settings){$('defaults-label').textContent='Saved settings are unavailable';formError('Your saved settings could not load. Refresh the app to try again.');}notice(error.message,true);}});

document.querySelector('.connection-kind-row').addEventListener('click',event=>{const button=event.target.closest('[data-connection-kind]');if(button)connectionKind(button.dataset.connectionKind);});
$('library-browse-button').addEventListener('click',async()=>{const button=$('library-browse-button');button.disabled=true;try{const result=await json('/api/library/browse',{method:'POST'});if(result.path){$('library-folder').value=result.path;notice('Folder selected. Press Change library folder to save it.');}}catch(error){notice(error.message,true);}finally{button.disabled=false;}});

// Structure edits (hide, show, delete, duplicate, move, add, layout, undo, redo). One request carries the edit with the text
// changes not saved yet, so a step is never half made; the deck then loads again in edit mode at the slide the server names
// (#at-P.S), or at the same slide after undo and redo. The frame is sandboxed, so it only asks; this page makes the request.
const structureNotes={hide:'Slide hidden. Show brings it back.',show:'Slide shown again.',delete:'Slide deleted. Undo brings it back.',duplicate:'Slide duplicated.',move:'Slide moved.',add:'Blank slide added. Type over its marked placeholder texts.',layout:'Layout changed.',picture_set:'Picture added.',picture_clear:'Picture removed. Undo brings it back.',reorder:'Block moved in its list.',offset:'Block moved. Reset position puts it back.',reset:'Back on the layout place.',add_block:'Block added. Type over its placeholder text.',undo:'Undone.',redo:'Redone.'};
// The new frame takes the reader-frame id at once: messages are taken only from that frame, so the old page, still on
// screen while the new one loads, can no longer change the edit state. A second edit before the swap reloads the new frame.
function swapFrame(src){const old=$('reader-frame');if(document.querySelector('.frame-leaving')){moveFrame(old,src);return;}const next=old.cloneNode(false);next.addEventListener('load',frameLoaded);next.src=src;old.removeAttribute('id');old.classList.add('frame-leaving');old.after(next);}
function editReload(at,select){const slide=state.edit.slide;state.edit=blankEdit(slide);swapFrame(`/api/generations/${state.readerId}/slides/edit?r=${Date.now()}${select?`&select=${encodeURIComponent(select)}`:''}#${at?`at-${at}`:`slide-${slide}`}`);editStatus();}
async function structureOp(op){
  let edit=state.edit;if(state.structuring)return;
  if(asking.phase){notice('Finish with the new text of the AI first: Apply or Discard it.',true);return;}
  if(state.adding){notice('Slides are being added. Wait for them, or stop adding.',true);return;}
  if(pic.phase==='running'){notice('A picture is being made. Wait for it, or stop it.',true);return;}
  if(!edit.version){notice('The slides are still opening. Try again in a moment.',true);return;}
  const undoing=op.type==='undo'||op.type==='redo',dropped=undoing?pendingCount(edit):0;
  if(dropped){const piece=state.readerId,verb=op.type==='undo'?'Undo':'Redo';
    if(!await askSure(`${verb} and drop unsaved changes?`,`${verb} drops the ${dropped} ${dropped===1?'change':'changes'} you have not saved.`,verb)||!state.editing||state.structuring||state.readerId!==piece)return;edit=state.edit;}
  state.structuring=true;
  try{const result=await json(`/api/generations/${state.readerId}/slides/structure`,{method:'POST',body:JSON.stringify(undoing?{version:edit.version,changes:[],op}:{version:edit.version,changes:edit.changes,removals:edit.removals||[],titles:edit.titles||{},op})});
    editReload(result.at,result.select);notice([op.type==='add'&&!op.layout?'Blank slide added. Click its text to write it.':op.type==='move'&&op.slides?.length>1?`${op.slides.length} slides moved.`:structureNotes[op.type],...result.warnings].join(' '));return true;}
  catch(error){notice(error.message,true);}finally{state.structuring=false;}
}
// Adding slides: an insert bar's + (or Add slide in the tools) names a place the server offered. A blank slide from a
// template goes in at once, as a structure edit that carries the unsaved work. Write with AI saves the unsaved work and
// queues a job that writes slides with the provider that made the deck; the slides stay read-only while it runs, and
// edit mode opens again at the first new slide. Either way Undo takes the new slides out.
const TEMPLATES=[['points','Points',3],['steps','Steps',3],['compare','Compare',2],['columns','Columns',3],['table','Table',9],['timeline','Timeline',3],['pyramid','Pyramid',3],['funnel','Funnel',3],['stats','Stats',3]];
const templateTile=([id,name,count])=>`<button type="button" class="template" data-template="${id}"><span class="tpl tpl-${id}" aria-hidden="true"><b></b>${'<i></i>'.repeat(count)}</span>${name}</button>`;
const insertWhere=data=>`${data.edge==='before'?'before':'after'} slide ${data.slide}, in ${data.front?(data.part?`part ${data.part}`:'the short version'):`part ${data.part+1}`}.`;
const tellFrame=message=>$('reader-frame').contentWindow?.postMessage(message,'*');
function openInsert(data){if(state.adding){notice('Slides are already being added. Wait for them, or stop adding.',true);return;}
  state.addAt=data;$('insert-where').textContent=`The new slide goes ${insertWhere(data)}`;$('insert-templates').innerHTML=TEMPLATES.map(templateTile).join('');$('insert-dialog').showModal();$('insert-templates').querySelector('button')?.focus();}
function insertBlank(layout){const at=state.addAt;$('insert-dialog').close();structureOp({type:'add',layout,part:at.part,index:at.at});}
function deckPage(){return[...state.library,...(state.recent||[])].find(item=>item.id===state.readerId);}
function openAddSlides(){const data=state.addAt,page=deckPage();$('insert-dialog').close();
  const paid=!SUBSCRIPTION_PROVIDERS.includes(page?.provider);
  $('add-slides-where').textContent=`They go ${insertWhere(data)}`;$('add-slides-provider').textContent=`Written by ${page?.metadata?.provider_name||(page?providerName(page.provider):'the provider that wrote these slides')}, which wrote these slides.`;
  $('add-slides-paid-row').hidden=!paid;$('add-slides-paid').checked=false;$('add-slides-error').hidden=true;addCount();$('add-slides-dialog').showModal();$('add-slides-content').focus();}
function addCount(){$('add-slides-count').textContent=`${$('add-slides-content').value.length} of 4000 characters. Numbers you give are kept exactly; none are made up.`;}
async function requestSlides(event){event.preventDefault();const content=$('add-slides-content').value.trim(),error=$('add-slides-error'),button=$('add-slides-submit'),edit=state.edit;
  if(!content){error.textContent='Type what the new slides should cover.';error.hidden=false;$('add-slides-content').focus();return;}
  if(edit.problems.length){error.textContent='Fix the slide the status line names first: unsaved changes are saved with this request.';error.hidden=false;return;}button.disabled=true;
  try{const result=await json(`/api/generations/${state.readerId}/slides/add`,{method:'POST',body:JSON.stringify({version:edit.version,part:state.addAt.part,at:state.addAt.at,content,paid_usage_approved:$('add-slides-paid').checked,changes:edit.changes,removals:edit.removals||[],titles:edit.titles||{}})});
    $('add-slides-dialog').close();$('add-slides-content').value='';state.adding={job:result.job.id,deck:state.readerId,message:result.job.progress?.message||''};state.addError='';state.jobs=[result.job,...state.jobs.filter(job=>job.id!==result.job.id)];editReload();}
  catch(problem){error.textContent=problem.message;error.hidden=false;}finally{button.disabled=false;}}
// Edit mode on a deck that has slides being added follows that job, so its progress and Stop show again.
function resumeAdding(){if(state.adding?.deck===state.readerId)return;const job=state.jobs.find(item=>isSlideAdd(item)&&item.input.generation_id===state.readerId&&!terminal.has(item.state));state.adding=job?{job:job.id,deck:state.readerId,message:job.progress?.message||''}:null;}
// Polling brings the job's progress; a finished job opens its slides at the first new one, a stopped one says why.
function followAdding(){if(!state.adding||!state.editing||state.readerId!==state.adding.deck)return;const job=state.jobs.find(item=>item.id===state.adding.job);if(!job)return;
  if(job.state==='complete'){const count=job.progress?.count||0;state.adding=null;editReload(job.progress?.at);notice(`${count===1?'One slide':`${count} slides`} added. Change any text on them, or remove them with Undo.`);return;}
  if(['failed','cancelled'].includes(job.state)){state.adding=null;state.addError=job.state==='failed'?`Slides were not added. ${job.error?.message||'Processing stopped.'}`:'Adding slides stopped. Nothing was added.';tellFrame({type:'distill-adding',busy:false});}
  else state.adding.message=job.progress?.message||'';editStatus();}
async function stopAdding(){if(!state.adding)return;const button=$('edit-add-stop');button.disabled=true;try{await json(`/api/jobs/${state.adding.job}/cancel`,{method:'POST'});await refreshJobs();followAdding();}catch(error){notice(error.message,true);}finally{button.disabled=false;}}
$('insert-templates').addEventListener('click',event=>{const tile=event.target.closest('[data-template]');if(tile)insertBlank(tile.dataset.template);});
$('insert-ai').addEventListener('click',openAddSlides);
$('insert-cancel').addEventListener('click',()=>$('insert-dialog').close());
$('add-slides-content').addEventListener('input',addCount);
$('add-slides-form').addEventListener('submit',requestSlides);
$('add-slides-cancel').addEventListener('click',()=>$('add-slides-dialog').close());
$('edit-add-stop').addEventListener('click',stopAdding);
// Change layout: every layout with whether this slide fits it and why not, and a preview of the slide in the chosen one.
const layoutState={slide:'',options:[],choice:''};
async function openLayoutDialog(slide){
  layoutState.slide=slide.join('.');layoutState.choice='';layoutState.options=[];
  $('layout-apply').disabled=true;$('layout-frame').removeAttribute('src');$('layout-empty').hidden=false;$('layout-warnings').innerHTML='';
  $('layout-options').innerHTML='<li class="muted">Checking which layouts fit…</li>';$('layout-dialog').showModal();
  try{const result=await json(`/api/generations/${state.readerId}/slides/layout-options?slide=${layoutState.slide}`);layoutState.options=result.options;
    $('layout-options').innerHTML=result.options.map(option=>`<li><button type="button" class="layout-option" data-layout="${escapeHTML(option.layout)}" aria-pressed="false"${option.available?'':' disabled'}><strong>${escapeHTML(option.name)}${option.current?' · current':''}</strong><span>${escapeHTML(option.available||option.current?option.hint:option.reason)}</span></button></li>`).join('');}
  catch(error){$('layout-dialog').close();notice(error.message,true);}
}
function chooseLayout(layout){
  const option=layoutState.options.find(item=>item.layout===layout);if(!option?.available)return;layoutState.choice=layout;
  document.querySelectorAll('.layout-option').forEach(button=>button.setAttribute('aria-pressed',String(button.dataset.layout===layout)));
  $('layout-warnings').innerHTML=option.warnings.map(text=>`<li>${escapeHTML(text)}</li>`).join('');
  $('layout-empty').hidden=true;fitLayoutPreview();moveFrame($('layout-frame'),`/api/generations/${state.readerId}/slides/layout-preview?slide=${layoutState.slide}&layout=${layout}`);$('layout-apply').disabled=false;
}
// The preview is the slide at its own 1280 x 720 size, scaled to the room the dialog gives it (the CSP forbids style attributes, so the CSSOM sets it).
function fitLayoutPreview(){const box=$('layout-frame').parentElement;box.style.setProperty('--preview-scale',(box.clientWidth/1280).toFixed(4));}
addEventListener('resize',()=>{if($('layout-dialog').open)fitLayoutPreview();});
$('layout-options').addEventListener('click',event=>{const button=event.target.closest('.layout-option');if(button)chooseLayout(button.dataset.layout);});
$('layout-cancel').addEventListener('click',()=>$('layout-dialog').close());
$('layout-apply').addEventListener('click',()=>{if(!layoutState.choice)return;$('layout-dialog').close();structureOp({type:'layout',slide:layoutState.slide.split('.').map(Number),layout:layoutState.choice});});
// A picture for one slide (change ai-illustrations). The sandboxed editor only asks (distill-picture); this page holds the
// dialog: the wish, the card of the engine's gate, the progress with Stop, and plain errors. The engine makes the picture in
// the background and this page polls it. A yes counts for the card it was given on. "Do not ask again" is held only in this
// page's memory (state.illustrationTick) and sent with each request: leaving edit mode or reloading the page forgets it, and
// the engine keeps nothing of it. At the cap of pictures for a piece the engine asks again, so the tick is not offered there.
const ILLUSTRATION_EDITOR={
  vi:{make:'Thêm ảnh minh họa',again:'Tạo lại ảnh',
    lede:number=>`Ảnh được vẽ cho slide ${number} từ tiêu đề và các ý của slide. Slide chuyển sang bố cục có ảnh và giữ nguyên các ý.`,
    ledeAgain:number=>`Ảnh mới thay ảnh đang có trên slide ${number}. Hoàn tác đưa ảnh cũ trở lại.`,
    wishLabel:'Bạn muốn ảnh vẽ gì? (không bắt buộc)',wishPlaceholder:'Ví dụ: một cái cây có nhiều nhánh, mỗi nhánh là một ý',
    count:n=>`${n} / 300 ký tự`,submit:'Tạo ảnh',cancel:'Hủy',close:'Đóng',stop:'Dừng',stopping:'Đang dừng…',no:'Không',yes:'Đồng ý, tạo ảnh',retry:'Thử lại',
    cardTitle:'Gửi chữ của slide để vẽ ảnh?',
    cardLede:service=>`Tiêu đề và các ý của slide này, cùng mong muốn của bạn nếu có, được gửi tới ${service} để vẽ ảnh.`,
    service:'Dịch vụ',defaultModel:'mô hình mặc định',cost:'Chi phí',
    costText:tool=>`Mỗi lần gọi tính vào giới hạn sử dụng của gói thuê bao ${tool}. Ứng dụng không thu thêm tiền.`,
    billedText:card=>`Each picture is billed to your ${pictureTool(card)} account. ${card.price_per_picture==null?'Price not set.':`Price per picture: USD ${card.price_per_picture}.`}`,
    made:'Đã tạo',madeText:(made,cap)=>`${made} / ${cap} ảnh cho bài này`,
    overCap:(made,cap)=>`Bài này đã có ${made} ảnh, đã tới mức ${cap}. Mỗi ảnh thêm cần một lần đồng ý riêng.`,
    changed:'Câu hỏi đã đổi từ lúc bạn xem. Hãy đọc lại rồi trả lời.',
    tick:'Không hỏi lại trong lần chỉnh sửa này. Chỉ nhớ đến khi bạn rời trang soạn hoặc tải lại trang.',
    progress:'Đang vẽ ảnh. Việc này có thể mất một đến ba phút. Bấm Dừng để hủy.',
    done:'Ảnh đã được đặt vào slide. Hoàn tác sẽ đưa lại ảnh trước đó.',stopped:'Đã dừng. Không có ảnh nào được tạo.',saved:' Các thay đổi chữ của bạn đã được lưu.',
    errors:{subscription_limit:'Gói thuê bao đã hết lượt dùng. Hãy thử lại sau khi giới hạn được đặt lại.',
      drawing_refused:'AI đã vẽ hai lần nhưng ảnh vẫn chưa đạt. Hãy thử lại, hoặc đổi mong muốn của bạn.',
      authentication:'Claude Code chưa đăng nhập. Hãy mở Claude Code, đăng nhập rồi thử lại.',
      missing_dependency:'Không tìm thấy Claude Code trên máy này. Hãy cài Claude Code rồi thử lại.',
      timeout:'Việc vẽ mất quá lâu nên đã dừng. Hãy thử lại.',
      deck_changed:'Các slide đã đổi trong lúc vẽ nên ảnh không được đặt vào. Hãy mở lại trình soạn và thử lại.',
      off:'Ảnh minh họa đang tắt. Hãy bật trong Cài đặt, mục Illustration Image.',
      noService:'The service you chose cannot make pictures. Choose another one in Settings, section Illustration Image.',
      noStyle:'This picture style cannot be made with the service you chose. Change the style or the service in Settings, section Illustration Image.',
      busy:'Đang có một ảnh được tạo cho các slide này. Hãy đợi nó xong, hoặc dừng nó.',
      changed:'Các slide đã đổi ở một cửa sổ khác. Hãy tải lại trình soạn rồi thử lại.',
      tooMany:'Slide này có hơn 4 ý nên chưa thể có ảnh. Hãy bỏ bớt ý rồi thử lại. Không ý nào bị cắt tự động.',
      layout:'Chỉ slide ý chính, các bước hoặc trích dẫn mới có ảnh.',noText:'Slide này chưa có chữ để vẽ ảnh.',
      lost:'Việc tạo ảnh bị gián đoạn nên chưa biết kết quả. Hãy xem lại slide, rồi thử lại nếu cần.',
      opening:'Các slide vẫn đang mở. Hãy thử lại sau một lát.',problem:'Hãy sửa slide mà dòng trạng thái nêu trước: chữ chưa lưu sẽ được lưu cùng yêu cầu này.',
      other:'Không tạo được ảnh. Hãy thử lại sau.'}},
  en:{make:'Add illustration',again:'Make the picture again',
    lede:number=>`The picture is drawn for slide ${number} from its title and points. The slide changes to the picture layout and keeps its points.`,
    ledeAgain:number=>`The new picture replaces the one on slide ${number}. Undo brings the earlier one back.`,
    wishLabel:'What should the picture show? (optional)',wishPlaceholder:'For example: a tree with branches, one branch for each point',
    count:n=>`${n} of 300 characters`,submit:'Make the picture',cancel:'Cancel',close:'Close',stop:'Stop',stopping:'Stopping…',no:'No',yes:'Yes, make it',retry:'Try again',
    cardTitle:'Send the slide text to draw a picture?',
    cardLede:service=>`The title and points of this slide, and your wish if you wrote one, go to ${service} to draw the picture.`,
    service:'Service',defaultModel:'default model',cost:'Cost',
    costText:tool=>`Each call counts against the usage limits of your ${tool} subscription. The app charges nothing extra.`,
    billedText:card=>`Each picture is billed to your ${pictureTool(card)} account. ${card.price_per_picture==null?'Price not set.':`Price per picture: USD ${card.price_per_picture}.`}`,
    made:'Made',madeText:(made,cap)=>`${made} of ${cap} pictures for this piece`,
    overCap:(made,cap)=>`This piece already has ${made} pictures, and the cap is ${cap}. Each more picture needs its own yes.`,
    changed:'The question changed since you saw it. Read it again, then answer.',
    tick:'Do not ask again in this editing session. This is remembered only until you leave the editor or reload the page.',
    progress:'Drawing the picture. This can take one to three minutes. Press Stop to cancel.',
    done:'The picture is on the slide. Undo brings the earlier one back.',stopped:'Stopped. No picture was made.',saved:' Your text changes were saved.',
    errors:{subscription_limit:'The usage limit of your subscription was reached. Try again after it resets.',
      drawing_refused:'The AI drew twice, and the picture still did not pass the check. Try again, or change your wish.',
      authentication:'Claude Code is not signed in. Open Claude Code, sign in, then try again.',
      missing_dependency:'Claude Code was not found on this computer. Install Claude Code, then try again.',
      timeout:'The drawing took too long and was stopped. Try again.',
      deck_changed:'The slides changed while the picture was drawn, so it was not put in. Open the editor again and try again.',
      off:'AI illustrations are turned off. Turn them on in Settings, section Illustration Image.',
      noService:'The service you chose cannot make pictures. Choose another one in Settings, section Illustration Image.',
      noStyle:'This picture style cannot be made with the service you chose. Change the style or the service in Settings, section Illustration Image.',
      busy:'A picture is already being made for these slides. Wait for it, or stop it.',
      changed:'The slides changed in another window. Reload the editor, then try again.',
      tooMany:'This slide has more than 4 points, so it cannot have a picture yet. Remove some points, then try again. No point is cut for you.',
      layout:'Only a slide of points, steps or a quote can have a picture.',noText:'This slide has no text to draw a picture for.',
      lost:'The picture request was interrupted, so the result is not known. Look at the slide, then try again if you need to.',
      opening:'The slides are still opening. Try again in a moment.',problem:'Fix the slide that the status line names first: the text not saved yet is saved with this request.',
      other:'The picture could not be made. Try again later.'}}
};
const pic={slide:[0,0],number:1,again:false,vi:false,phase:'idle',card:null,runId:'',error:'',retry:true,note:'',reload:false,stopping:false,sending:false,failures:0,timer:0,wish:'',ticked:false};
const pictureWords=()=>ILLUSTRATION_EDITOR[pic.vi?'vi':'en'];
const pictureTool=card=>card.provider==='claude_code'?'Claude':card.provider_label;
const heldTick=()=>state.illustrationTick&&state.illustrationTick.piece===state.readerId?state.illustrationTick:null;
const pictureAt=()=>`/api/generations/${state.readerId}/slides/picture`;
async function pictureCall(path,options={}){
  const response=await fetch(path,{...options,headers:{'x-distill':token,'Content-Type':'application/json'}});let body={};try{body=await response.json();}catch{}
  return{status:response.status,body};}
// A code from the engine becomes a plain sentence in the language of the deck. The engine's own sentence is English, so it
// is shown only for a deck in English, and only for a code this page has no sentence for.
function pictureError(code,message,provider){
  const text=pictureWords().errors;
  // A service that is not Claude Code made the call: the sentences below are about Claude Code and its subscription, so the
  // engine's own sentence is shown as it is. It names the service, says what happened, and holds no word of the service's reply.
  if(provider&&provider!=='claude_code'&&message&&code!=='subscription_limit')return message;
  if(code==='does_not_fit')return/at most/.test(message||'')?text.tooMany:text.layout;
  const key={provider_off:'off',provider_not_available:'noService',style_not_available:'noStyle',stale:'changed',gone:'changed',no_text:'noText',unreachable:'lost'}[code]||code;
  return Object.hasOwn(text,key)?text[key]:(!pic.vi&&message)||text.other;}
function paintPicture(){
  const w=pictureWords(),phase=pic.phase,form=phase==='form',card=phase==='card',run=phase==='running',failed=phase==='error';
  $('picture-dialog').lang=pic.vi?'vi':'en';
  $('picture-title').textContent=pic.again?w.again:w.make;$('picture-lede').textContent=pic.again?w.ledeAgain(pic.number):w.lede(pic.number);
  $('picture-wish-label').textContent=w.wishLabel;$('picture-wish').placeholder=w.wishPlaceholder;$('picture-wish').readOnly=!form;
  $('picture-wish-row').hidden=run;$('picture-wish-count').textContent=w.count($('picture-wish').value.length);$('picture-wish-count').hidden=!form;
  $('picture-card').hidden=!card;
  if(card&&pic.card){const c=pic.card,model=c.model==='CLI default'?w.defaultModel:c.model,service=`${pictureTool(c)}${model?` · ${model}`:''}`;
    $('picture-card-title').textContent=w.cardTitle;$('picture-card-lede').textContent=w.cardLede(service);
    $('picture-card-facts').innerHTML=`<dt>${escapeHTML(w.service)}</dt><dd>${escapeHTML(service)}</dd><dt>${escapeHTML(w.cost)}</dt><dd>${escapeHTML(c.billed?w.billedText(c):w.costText(pictureTool(c)))}</dd><dt>${escapeHTML(w.made)}</dt><dd>${escapeHTML(c.over_cap?w.overCap(c.made,c.cap):w.madeText(c.made,c.cap))}</dd>`;
    $('picture-card-note').hidden=!pic.note;$('picture-card-note').textContent=pic.note;
    $('picture-tick-row').hidden=Boolean(c.over_cap);$('picture-tick-text').textContent=w.tick;}
  $('picture-progress').hidden=!run;$('picture-progress-text').textContent=pic.stopping?w.stopping:w.progress;
  $('picture-error').hidden=!failed;$('picture-error').textContent=failed?pic.error:'';
  $('picture-close').hidden=run||card;$('picture-close').textContent=form?w.cancel:w.close;
  $('picture-stop').hidden=!run;$('picture-stop').disabled=pic.stopping;$('picture-stop').lastElementChild.textContent=pic.stopping?w.stopping:w.stop;
  $('picture-no').hidden=!card;$('picture-no').textContent=w.no;$('picture-yes').hidden=!card;$('picture-yes').lastElementChild.textContent=w.yes;
  $('picture-retry').hidden=!(failed&&pic.retry);$('picture-retry').textContent=w.retry;
  $('picture-submit').hidden=!form;$('picture-submit').lastElementChild.textContent=w.submit;
  for(const id of ['picture-submit','picture-yes','picture-no','picture-retry'])$(id).disabled=pic.sending;}
function openPicture(data){
  if(state.adding){notice('Slides are being added. Wait for them, or stop adding.',true);return;}
  if(pic.phase==='running')return;
  Object.assign(pic,{slide:data.slide.map(Number),number:Number(data.number)||1,again:Boolean(data.again),vi:Boolean(data.vi),phase:'form',card:null,runId:'',error:'',retry:true,note:'',reload:false,saved:false,ticked:false,stopping:false,sending:false,failures:0,wish:''});
  $('picture-wish').value='';paintPicture();$('picture-dialog').showModal();$('picture-wish').focus();resumePicture();}
// A make may already be running for this deck (the page was reloaded, or another window started it): follow it, and say at
// once when pictures are turned off, so the wish is not typed for nothing.
async function resumePicture(){
  try{const status=await json(pictureAt());if(pic.phase!=='form'||!$('picture-dialog').open)return;
    if(status.run&&['starting','running'].includes(status.run.state))startPictureRun(status.run.id);
    else if(status.enabled===false)failPicture({code:'provider_off'});}catch{}}
function startPictureRun(id){pic.runId=id;pic.phase='running';pic.stopping=false;pic.failures=0;paintPicture();$('picture-stop').focus();pollPicture();}
function showPictureCard(card,note){pic.card=card;pic.phase='card';pic.note=note;pic.sending=false;$('picture-tick').checked=false;paintPicture();$('picture-card').focus();}
function failPicture(error){const code=error?.code||'other';
  pic.phase='error';pic.sending=false;pic.error=pictureError(code,error?.message,error?.provider);
  pic.retry=!['provider_off','provider_not_available','style_not_available','stale','gone','deck_changed'].includes(code);
  if(code==='deck_changed')pic.reload=true;
  paintPicture();$('picture-error').focus();}
async function askPicture(answer){
  const edit=state.edit;
  if(!edit.version)return failPicture({code:'opening'});
  if(edit.problems.length)return failPicture({code:'problem'});
  pic.sending=true;paintPicture();
  const body={version:edit.version,slide:pic.slide,wish:pic.wish,changes:edit.changes,removals:edit.removals||[],titles:edit.titles||{}};
  if(answer)body.answer=answer;const held=heldTick();if(held)body.session_tick=held;
  let result;try{result=await pictureCall(pictureAt(),{method:'POST',body:JSON.stringify(body)});}catch{return failPicture({code:'unreachable'});}
  pic.sending=false;const{status,body:reply}=result;
  if(status===200&&reply.status==='ask'){if(held)state.illustrationTick=null;showPictureCard(reply.card,'');return;}
  if(status===200&&reply.status==='declined'){$('picture-dialog').close();return;}
  if(status===202&&reply.run){
    // The engine let the call through. When the person ticked, this editing session stops asking for this piece and service.
    if(answer&&pic.ticked&&pic.card&&!pic.card.over_cap)state.illustrationTick={piece:pic.card.piece,provider:pic.card.provider,model:pic.card.model,endpoint:pic.card.endpoint};
    // Text not saved yet was saved with the request, so the editor opens again after the make, whatever its end.
    pic.saved=pic.reload=pendingCount(edit)>0;startPictureRun(reply.run.id);return;}
  if(status===409&&reply.code==='card_changed'&&reply.card){showPictureCard(reply.card,pictureWords().changed);return;}
  if(status===409&&reply.code==='busy'){pic.phase='form';await resumePicture();if(pic.phase==='form')failPicture(reply);return;}
  failPicture({code:reply.code||'other',message:reply.detail});}
function pollPicture(){clearTimeout(pic.timer);
  pic.timer=setTimeout(async()=>{
    if(pic.phase!=='running'||!$('picture-dialog').open)return;
    try{const{run}=await json(pictureAt());pic.failures=0;
      if(!run||run.id!==pic.runId){failPicture({code:'unreachable'});return;}
      if(run.state==='done'){const w=pictureWords();pic.phase='idle';pic.reload=true;$('picture-dialog').close();notice(w.done+(pic.saved?w.saved:''));return;}
      if(run.state==='cancelled'){const w=pictureWords();pic.phase='idle';$('picture-dialog').close();notice(w.stopped+(pic.saved?w.saved:''));return;}
      if(run.state==='failed'){failPicture(run.error||{code:'other'});return;}}
    catch{pic.failures+=1;if(pic.failures>=5){failPicture({code:'unreachable'});return;}}
    pollPicture();},800);}
async function stopPicture(){if(pic.phase!=='running'||pic.stopping)return;pic.stopping=true;paintPicture();
  try{await pictureCall(`${pictureAt()}/cancel`,{method:'POST'});}catch{}}
$('picture-form').addEventListener('submit',event=>{event.preventDefault();if(pic.phase!=='form'||pic.sending)return;pic.wish=$('picture-wish').value.trim();askPicture(null);});
$('picture-wish').addEventListener('input',()=>{$('picture-wish-count').textContent=pictureWords().count($('picture-wish').value.length);});
$('picture-yes').addEventListener('click',()=>{if(pic.phase!=='card'||pic.sending||!pic.card)return;pic.ticked=$('picture-tick').checked;askPicture({...pic.card,approved:true,declined:false});});
$('picture-no').addEventListener('click',()=>$('picture-dialog').close());
$('picture-close').addEventListener('click',()=>{if(pic.phase!=='running')$('picture-dialog').close();});
$('picture-stop').addEventListener('click',stopPicture);
$('picture-retry').addEventListener('click',()=>{pic.phase='form';pic.error='';paintPicture();$('picture-wish').focus();});
// Esc does not close the dialog while a picture is being made: Stop does, so the call is really stopped.
$('picture-dialog').addEventListener('cancel',event=>{if(pic.phase==='running')event.preventDefault();});
$('picture-dialog').addEventListener('close',()=>{clearTimeout(pic.timer);const reload=pic.reload;pic.reload=false;if(pic.phase!=='running')pic.phase='idle';if(reload&&state.editing)editReload(pic.slide.join('.'));});
// Export: HTML is the saved file; PDF and PNG are drawn on this computer by Edge or Chrome, which can take a few seconds a slide.
function exportOptions(){const format=exportFormat();$('export-which').hidden=format==='html';$('export-scale-group').hidden=format!=='png';$('export-theme-group').hidden=format==='html';$('export-go').lastChild.textContent=format==='html'?'Download':'Download '+format.toUpperCase();releaseSays();}
// The slides the dialog asks for, by number: one, those of the short version at the front, or none for every slide.
function exportOnly(){const choice=radioValue('export-slide'),here=state.readerSlide||1;return choice==='all'?null:choice==='summary'?[1,state.readerSummary]:[here,here];}
function openExportDialog(){$('export-current').textContent=`This slide (${state.readerSlide||1})`;$('export-summary-row').hidden=!state.readerSummary;$('export-summary').textContent=`The short version: slides 1 to ${state.readerSummary}, and the slide with limits and source`;if(!state.readerSummary&&radioValue('export-slide')==='summary')document.querySelector('[name="export-slide"][value="current"]').checked=true;$('export-status').textContent='';$('export-status').classList.remove('error');exportOptions();if(!$('export-dialog').open)$('export-dialog').showModal();}
async function runExport(){
  const format=exportFormat(),button=$('export-go'),status=$('export-status'),release=$('export-release').checked;
  if(format==='html'){try{if(release)await saveRelease();else{const link=document.createElement('a');link.href=`/api/generations/${state.readerId}/export`;document.body.append(link);link.click();link.remove();}keepRelease(release);$('export-dialog').close();if(release)notice('Release copy saved.');}catch(error){status.textContent=error.message;status.classList.add('error');}return;}
  const query=new URLSearchParams({format,slide:radioValue('export-slide')==='current'?String(state.readerSlide||1):radioValue('export-slide'),theme:radioValue('export-theme')||'light'});if(format==='png')query.set('scale',radioValue('export-scale')||'1');if(release)query.set('release','true');
  button.disabled=true;status.classList.remove('error');status.textContent={all:'Drawing every slide. This can take several seconds…',summary:'Drawing the short version. This can take several seconds…'}[radioValue('export-slide')]||'Drawing the slide…';
  try{const response=await api(`/api/generations/${state.readerId}/slides/export?${query}`);saveBlob(await response.blob(),response,`slides.${format}`);keepRelease(release);$('export-dialog').close();notice(release?'Release copy saved.':format==='pdf'?'PDF saved.':'Pictures saved.');}
  catch(error){status.textContent=error.message;status.classList.add('error');}finally{button.disabled=false;}
}
document.querySelectorAll('#export-form input[type=radio]').forEach(input=>input.addEventListener('change',exportOptions));
$('export-cancel').addEventListener('click',()=>$('export-dialog').close());
