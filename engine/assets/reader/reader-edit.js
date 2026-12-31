  // ---------- Edit mode (change editor-finishing, M2), in the app only ----------
  // The renderer puts this file into reader.js, before the line that draws the page, so it shares the page's data and
  // functions. A changed text goes into that data at once: every part drawn later shows it. The app is told about each
  // change and saves them all; the frame is sandboxed and never reaches the server itself.
  const editInfo=JSON.parse(document.getElementById('distill-page-edit').textContent);
  const editTexts=new Map();
  const tidyLine=text=>text.replace(/\s+/g,' ').trim();
  // The same rule as page_edits::clean: an explanation keeps its lines, every other text is one line.
  function tidy(text,lines){if(!lines)return tidyLine(text);const kept=[];text.split(/\r\n|\r|\n/).map(tidyLine).forEach(line=>{if(line||kept[kept.length-1])kept.push(line);});return kept.join('\n').trim();}
  function readText(node,lines){if(!lines)return tidy(node.textContent);let text='';const walk=parent=>{for(const child of parent.childNodes){if(child.nodeType===Node.TEXT_NODE)text+=child.data;else if(child.nodeName==='BR')text+='\n';else{text+='\n';walk(child);text+='\n';}}};walk(node);return tidy(text,true);}
  const lengthOf=text=>[...text].length;
  function problemOf(item){if(item.text===item.original)return '';return !item.text?'empty':lengthOf(item.text)>item.limit?'long':'';}
  const changedTexts=()=>[...editTexts].filter(([,item])=>item.text!==item.original);
  // Texts the AI wrote (Ask AI), marked until the person types in them or accepts them.
  const aiFields=new Set(editInfo.ai||[]);
  const aiText=field=>aiFields.has(field)&&editTexts.get(field)?.text===editTexts.get(field)?.original;
  function paintText(node){const item=editTexts.get(node.dataset.field),problem=problemOf(item);node.classList.toggle('ai-text',aiText(node.dataset.field));node.classList.toggle('edited',item.text!==item.original);node.setAttribute('aria-invalid',String(Boolean(problem)));}
  function writable(node,on){try{node.contentEditable=on?'plaintext-only':'false';}catch{node.contentEditable=String(on);}}
  // Makes the text of `parent` (its first text, before any link or mark) editable where it stands.
  function editable(parent,field,holder,key,where,limit,lines=false){
    if(!parent||typeof holder[key]!=='string')return null;
    if(!editTexts.has(field)){const text=tidy(holder[key],lines);editTexts.set(field,{text,original:text,limit,lines,holder,key,where});}
    const span=el('span','edit-text',holder[key]),first=parent.firstChild;
    if(first&&first.nodeType===Node.TEXT_NODE&&first.data===holder[key])first.replaceWith(span);else if(parent.children.length)parent.prepend(span);else parent.replaceChildren(span);
    span.dataset.field=field;span.spellcheck=true;span.setAttribute('role','textbox');span.setAttribute('aria-label',where());if(lines)span.setAttribute('aria-multiline','true');
    writable(span,!askBox?.locked());if(aiFields.has(field))span.after(el('span','ai-mark',t('AI edit','AI sửa')));
    paintText(span);return span;
  }
  // The same text can stand in several places: the cards of an idea, the link of a view.
  function showElsewhere(field,node){
    const item=editTexts.get(field);
    document.querySelectorAll('[data-field]').forEach(other=>{if(other!==node&&other.dataset.field===field){other.textContent=item.text;paintText(other);}});
    const idea=field.match(/^idea\.(.+)\.(title|summary)$/);
    if(idea)document.querySelectorAll('.idea-node[data-unit-id]').forEach(card=>{if(card.dataset.unitId===idea[1])card.querySelector(idea[2]==='title'?'strong':'.summary').textContent=item.text;});
    const view=field.match(/^view\.(.+)\.title$/);
    if(view)viewSections.forEach(entry=>{if(entry.view.id===view[1])entry.link.textContent=item.text;});
  }
  function changeText(node,text){const item=editTexts.get(node.dataset.field);item.text=text;item.holder[item.key]=text;paintText(node);showElsewhere(node.dataset.field,node);reportEdits();}
  document.addEventListener('input',event=>{const node=event.target.closest?.('[data-field]');if(node)changeText(node,readText(node,editTexts.get(node.dataset.field).lines));});
  document.addEventListener('keydown',event=>{
    const node=event.target.closest?.('[data-field]');if(!node)return;const item=editTexts.get(node.dataset.field);
    if(event.key==='Escape'){event.preventDefault();node.textContent=item.original;changeText(node,item.original);node.blur();}
    if(event.key==='Enter'&&!item.lines){event.preventDefault();node.blur();}
  });
  function reportEdits(){
    const changes=changedTexts(),bad=changes.find(([,item])=>problemOf(item));
    window.parent.postMessage({type:'distill-page-edit',version:editInfo.version,changes:changes.map(([field,item])=>({field,text:item.text})),hidden:hiddenMarks,toggled:toggledParts(),
      problem:bad?{where:bad[1].where(),problem:problemOf(bad[1]),length:lengthOf(bad[1].text),limit:bad[1].limit}:null},'*');
  }

  // ---------- The texts of each part ----------
  const limits=editInfo.limits,named=(kind,text)=>`${kind} “${text.length>60?text.slice(0,57)+'…':text}”`;
  const viewSections=[];
  function editNotes(nodes,list,field,where){[...nodes].slice(0,list.length).forEach((node,i)=>{if(!list[i]&&!editTexts.has(`${field}.${i}`)){node.remove();return;}editable(node,`${field}.${i}`,list,i,where,limits.text);});}
  function editOverview(){
    editable(document.querySelector('#overview h1'),'title',source,'title',()=>'Page title',limits.title);
    editable(document.querySelector('.main-question'),'main_question',knowledge,'main_question',()=>'Main question',limits.text);
    editable(document.querySelector('.conclusion'),'main_conclusion',knowledge,'main_conclusion',()=>'Main conclusion',limits.text);
    const global=document.getElementById('global-limitations');
    editNotes(global.querySelectorAll(':scope>.caveat>p'),knowledge.main_conclusion_caveats||[],'overview.caveat',()=>'Overview caveat');
    editNotes(document.querySelectorAll('.limitation-box>ul>li'),knowledge.limitations,'limitations',()=>'Limitation');
  }
  function editViews(){
    const order=presentation.reading_order.length?presentation.reading_order:presentation.visuals.map(v=>v.id);
    order.forEach((id,i)=>{const view=presentation.visuals.find(v=>v.id===id),section=document.getElementById(`view-${i}`),link=document.querySelector(`#view-nav a[href="#view-${i}"]`);
      viewSections.push({view,section,link});
      editable(section.querySelector('.section-heading h2'),`view.${id}.title`,view,'title',()=>named('View',view.title),limits.title);});
  }
  const caveatNodes=()=>detail.querySelectorAll(':scope>p.caveat');
  function editUnit(id){
    const u=units.get(id),where=()=>named('Idea',u.title);
    editable(detail.querySelector(':scope>h2'),`idea.${id}.title`,u,'title',where,limits.idea.title);
    editable(detail.querySelector(':scope>.detail-summary'),`idea.${id}.summary`,u,'summary',where,limits.idea.summary);
    if(u.explanation||editTexts.has(`idea.${id}.explanation`))editable(detail.querySelector(':scope>.detail-explanation'),`idea.${id}.explanation`,u,'explanation',where,limits.idea.explanation,true);
    editNotes(caveatNodes(),u.caveats,`idea.${id}.caveat`,where);
  }
  function editRelationship(id){const r=relations.get(id);editNotes(caveatNodes(),r.caveats,`connection.${id}.caveat`,()=>named('Connection',r.label));}
  {const read=selectUnit;selectUnit=id=>{read(id);editUnit(id);hideUnit(id);paintHidden();};}
  {const read=selectRelationship;selectRelationship=id=>{read(id);document.querySelectorAll('[data-unit-id]').forEach(n=>n.setAttribute('aria-pressed','false'));editRelationship(id);hideNotes(caveatNodes(),relations.get(id).caveats,'connection',id);paintHidden();};}

  // ---------- Hiding and showing parts ----------
  // The marks of what is hidden, in the form the records keep them (page_hidden.rs). A mark is made or taken out by the
  // control on its part; the save sends them all. A part that goes with another one is dimmed too and says why.
  let hiddenMarks=[...editInfo.hidden];
  const markKey=m=>JSON.stringify([m.part,m.of||'',m.id||'',m.at??-1]),startMarks=new Set(hiddenMarks.map(markKey));
  const toggledParts=()=>{const now=new Set(hiddenMarks.map(markKey));return [...now].filter(k=>!startMarks.has(k)).length+[...startMarks].filter(k=>!now.has(k)).length;};
  const marksOf=part=>hiddenMarks.filter(m=>m.part===part),wordsOf=text=>tidyLine(text).toLocaleLowerCase();
  const ownerOf=m=>m.of==='idea'?units.get(m.id):m.of==='connection'?relations.get(m.id):null;
  const quoteOf=m=>(ownerOf(m)?ownerOf(m).evidence:knowledge.main_conclusion_evidence||[])[m.at]?.quote||'';
  const noteOf=m=>(ownerOf(m)?ownerOf(m).caveats:knowledge.main_conclusion_caveats||[])[m.at]||'';
  // Two copies of one quote or note are one part: the same words, without what the app puts in front of a note.
  const bareNote=text=>wordsOf(text.replace(/^(?:Source review: |Kiểm tra nguồn: )/,'').replace(/^“[^”]*”: /,''));
  const sameWords=(a,b)=>a.part===b.part&&(a.part==='quote'?wordsOf(quoteOf(a))===wordsOf(quoteOf(b)):a.part==='caveat'?bareNote(noteOf(a))===bareNote(noteOf(b)):markKey(a)===markKey(b));
  const isHidden=m=>hiddenMarks.some(other=>sameWords(m,other));
  const ideaHidden=id=>marksOf('idea').some(m=>m.id===id);
  const sectionShown=id=>{const s=sections.get(id);return !s.unit_ids.length||s.unit_ids.some(uid=>!ideaHidden(uid));};
  const viewEmpty=v=>v.type==='timeline'?!(v.section_ids.length?v.section_ids:[...sections.keys()]).some(sectionShown):v.node_ids.every(ideaHidden);
  const partNames={idea:['idea','ý tưởng'],view:['view','góc nhìn'],figure:['figure','hình'],quote:['quote','trích dẫn'],caveat:['note','ghi chú'],screen:['screen text','phần từ màn hình'],transcript:['transcript','bản chép lời']};
  // Why a part is left out although nobody hid it, or '' when it is shown.
  function impliedBy(m){
    if(m.part==='view'&&viewEmpty(presentation.visuals.find(v=>v.id===m.id)))return t('Hidden: all its ideas are hidden','Đang ẩn: mọi ý tưởng của nó đều ẩn');
    if(m.part==='figure'&&editInfo.figures.find(f=>f.id===m.id).needs.some(ideaHidden))return t('Hidden: it uses a hidden idea','Đang ẩn: hình dùng một ý tưởng đang ẩn');
    if(m.part==='screen'&&ideaHidden(m.id))return t('Hidden with its idea','Ẩn cùng ý tưởng');
    if((m.part==='quote'||m.part==='caveat')&&m.of==='idea'&&ideaHidden(m.id))return t('Hidden with its idea','Ẩn cùng ý tưởng');
    return '';
  }
  // The icon shows the state of the part: an open eye while it is shown, a crossed eye while it is hidden.
  const eye=open=>`<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>${open?'':'<path d="M4 4l16 16"/>'}</svg>`;
  // Puts the control on a part. `holder` is what is dimmed; the control goes into `place`.
  function hideControl(mark,holder,place,short=false){
    if(!holder||!place)return;
    holder.classList.add('edit-part');holder.dataset.part=JSON.stringify(mark);
    const bar=el('span','edit-part-bar'+(short?' is-short':'')),b=button('',()=>togglePart(mark),'edit-hide');
    b.dataset.hide=JSON.stringify(mark);bar.append(el('span','hidden-tag'),b);place.append(bar);holder.hideBar=bar;
  }
  function togglePart(mark){
    const showing=isHidden(mark),before=hiddenMarks;
    hiddenMarks=showing?hiddenMarks.filter(m=>!sameWords(m,mark)):[...hiddenMarks,mark];
    const none=knowledge.units.every(u=>ideaHidden(u.id)),noView=presentation.visuals.every(v=>viewEmpty(v)||marksOf('view').some(m=>m.id===v.id));
    if(!showing&&(none||noView)){
      hiddenMarks=before;const message=none?'A page needs at least one visible idea. Show another idea first.':'A page needs at least one visible view. Show another view or idea first.';
      announce(message);window.parent.postMessage({type:'distill-page-note',message},'*');return;
    }
    const name=t(...partNames[mark.part]);announce(showing?t(`Shown: ${name}`,`Đã hiện: ${name}`):t(`Hidden: ${name}`,`Đã ẩn: ${name}`));
    paintHidden();reportEdits();
  }
  function paintHidden(){
    document.querySelectorAll('.edit-part').forEach(holder=>{
      const mark=JSON.parse(holder.dataset.part),marked=isHidden(mark),implied=impliedBy(mark),tag=marked?t('Hidden','Đang ẩn'):implied;
      holder.classList.toggle('part-hidden',Boolean(tag));
      const bar=holder.hideBar;bar.querySelector('.hidden-tag').textContent=tag;const b=bar.querySelector('.edit-hide'),name=t(...partNames[mark.part]),action=marked?t('Show','Hiện'):t('Hide','Ẩn');
      b.innerHTML=eye(!tag);if(!bar.classList.contains('is-short'))b.append(el('span','',action));
      b.title=marked?t(`Show this ${name}`,`Hiện ${name} này`):t(`Hide this ${name}`,`Ẩn ${name} này`);b.setAttribute('aria-label',b.title);b.setAttribute('aria-pressed',String(marked));
    });
    // The other places of a hidden idea: its cards, its links and its connections.
    document.querySelectorAll('[data-unit-id],[data-select-unit]').forEach(n=>n.classList.toggle('idea-hidden',ideaHidden(n.dataset.unitId||n.dataset.selectUnit)));
    document.querySelectorAll('[data-relationship-id]').forEach(n=>{const r=relations.get(n.dataset.relationshipId);n.classList.toggle('idea-hidden',ideaHidden(r.source)||ideaHidden(r.target));});
    viewSections.forEach(({view,link})=>link.classList.toggle('idea-hidden',marksOf('view').some(m=>m.id===view.id)||viewEmpty(view)));
  }
  {const draw=nodeButton;nodeButton=(id,index)=>{const card=draw(id,index);hideControl({part:'idea',id},card,card,true);return card;};}
  {const draw=evidenceBlock;evidenceBlock=(item,targetId)=>{
    const block=draw(item,targetId),of=units.get(item.id)===item?'idea':relations.get(item.id)===item?'connection':'overview';
    block.querySelectorAll('.evidence-entry').forEach((box,at)=>hideControl(of==='overview'?{part:'quote',of,at}:{part:'quote',of,id:item.id,at},box,box));return block;};}
  function hideNotes(nodes,list,of,id){[...nodes].slice(0,list.length).forEach((node,at)=>{if(list[at]||node.firstChild)hideControl(id===undefined?{part:'caveat',of,at}:{part:'caveat',of,id,at},node,node);});}
  function hideUnit(id){
    const head=detail.querySelector(':scope>.status-badge'),row=el('div','edit-part-row');head.before(row);row.append(head);
    hideControl({part:'idea',id},detail,row);hideNotes(caveatNodes(),units.get(id).caveats,'idea',id);
  }
  // screen.js puts the additions into the panel after it is drawn.
  new MutationObserver(()=>{
    const box=detail.querySelector('.screen-additions'),open=document.querySelector('[data-unit-id][aria-pressed="true"]');
    if(box&&open&&!box.classList.contains('edit-part')){hideControl({part:'screen',id:open.dataset.unitId},box,box.querySelector('h3'));paintHidden();}
    if(!detail.querySelector(':scope>.edit-part-row')){detail.classList.remove('edit-part','part-hidden');delete detail.dataset.part;}
  }).observe(detail,{childList:true});
  function hideParts(){
    viewSections.forEach(({view,section})=>hideControl({part:'view',id:view.id},section,section.querySelector('.section-heading')));
    document.querySelectorAll('#visuals>.figure-section').forEach((section,i)=>{if(editInfo.figures[i])hideControl({part:'figure',id:editInfo.figures[i].id},section,section.querySelector('.section-heading'));});
    hideNotes(document.querySelectorAll('#global-limitations>.caveat>p'),knowledge.main_conclusion_caveats||[],'overview');
    const source=document.getElementById('source-browser'),row=el('div','edit-part-row');source.before(row);
    row.append(el('span','subtle',t('The words of a hidden quote are also left out of the transcript.','Lời của trích dẫn đang ẩn cũng không có trong bản chép lời.')));hideControl({part:'transcript'},source,row);
    // Drawn again with the detail level; the cards of a section come and go with the panel.
    const notes=document.querySelector('.chapter-list');if(notes)new MutationObserver(paintHidden).observe(notes,{childList:true});
  }

  // ---------- Ask AI (M3) ----------
  // The text with the caret is the selection. Its small toolbar stands over it: Ask AI, and Accept while the text has the
  // mark. Tab goes from the text to the toolbar and on to the next text.
  let askBox=null,askNode=null;
  const askBar=el('div','ask-tools'),fieldNodes=()=>askNode?[...document.querySelectorAll('[data-field]')].filter(n=>n.dataset.field===askNode.dataset.field&&n.getClientRects().length):[];
  function placeBar(){
    if(askBar.hidden)return;const rect=askNode.getBoundingClientRect(),low=document.querySelector('.edit-tools').getBoundingClientRect().bottom,above=rect.top-askBar.offsetHeight-8;
    askBar.hidden=!askNode.isConnected||!rect.width;if(askBar.hidden)return;
    askBar.style.left=`${Math.max(8,Math.min(rect.left-4,innerWidth-askBar.offsetWidth-8))}px`;askBar.style.top=`${above>=Math.max(4,low)?above:Math.min(rect.bottom+8,innerHeight-askBar.offsetHeight-4)}px`;
  }
  function showBar(node){askNode=node||askNode;askBar.hidden=!node||askBox.isOpen()||!editTexts.get(node.dataset.field).text;if(askBar.hidden)return;askBar.lastChild.hidden=!aiText(node.dataset.field);placeBar();}
  function startAsking(){
    const inputs=()=>document.querySelectorAll('input,select,.edit-tools button');
    askBox=window.distillAsk({t,vi,lock:on=>{
      document.querySelectorAll('[data-field]').forEach(node=>writable(node,!on));
      inputs().forEach(node=>{if(!on&&node.dataset.askOff===undefined)return;if(on){if(node.disabled||node.closest('.ask-box'))return;node.dataset.askOff='';}else delete node.dataset.askOff;node.disabled=on;});
    },closed:back=>{if(back&&askNode?.isConnected)askNode.focus({preventScroll:true});}});
    askBar.hidden=true;askBar.setAttribute('role','toolbar');askBar.setAttribute('aria-label',t('Tools of this text','Công cụ của đoạn chữ'));
    const ask=button('',()=>{
      const field=askNode.dataset.field,nodes=fieldNodes();askBar.hidden=true;
      askBox.open({fields:[field],name:editTexts.get(field).where(),nodes:()=>nodes.filter(n=>n.isConnected)});
    }),accept=button(t('Accept','Chấp nhận'),()=>askBox.accept([askNode.dataset.field]));
    ask.innerHTML=askBox.spark;ask.append(t('Ask AI','Hỏi AI'));ask.title=t('Ask AI to write this text again','Nhờ AI viết lại đoạn chữ này');
    accept.title=t('Accept the AI text: take off the mark AI edit','Chấp nhận chữ của AI: bỏ dấu AI sửa');askBar.append(ask,accept);document.body.append(askBar);
    askBar.addEventListener('mousedown',event=>event.preventDefault());  // the caret stays in the text
    document.addEventListener('focusin',event=>{const node=event.target.closest?.('[data-field]');if(node){if(askBox.isOpen()&&!askBox.locked()&&node!==askNode)askBox.close(false);showBar(node);}else if(!askBar.contains(event.target))askBar.hidden=true;});
    document.addEventListener('focusout',event=>{if(!event.relatedTarget&&document.hasFocus())askBar.hidden=true;});
    document.addEventListener('input',event=>{if(event.target.closest?.('[data-field]'))showBar(event.target);});
    document.addEventListener('keydown',event=>{
      if(event.key!=='Tab'||askBar.hidden)return;const stops=[...askBar.children].filter(b=>!b.hidden),at=stops.indexOf(document.activeElement);
      if(at<0){if(!event.shiftKey&&event.target.closest?.('[data-field]')){event.preventDefault();stops[0].focus();}return;}
      if(event.shiftKey){event.preventDefault();(stops[at-1]||askNode).focus();}
      else if(stops[at+1]){event.preventDefault();stops[at+1].focus();}else askNode.focus();  // Tab then goes on from the text
    });
    addEventListener('scroll',placeBar,{capture:true,passive:true});addEventListener('resize',placeBar);
    addEventListener('message',event=>{
      const data=event.data||{};if(event.source!==window.parent||data.type!=='distill-ask'||data.state!=='accepted')return;
      editInfo.version=data.version;data.fields.forEach(field=>aiFields.delete(field));document.querySelectorAll('[data-field]').forEach(paintText);
      if(askBar.contains(document.activeElement))askNode.focus({preventScroll:true});else showBar(askNode);reportEdits();
    });
  }

  // ---------- The tools ----------  // Every idea can be reached here, also one that no view and no chapter shows.
  function ideaList(){
    const box=el('details','edit-ideas'),list=el('ul');box.id='edit-ideas';
    box.append(el('summary','',t(`All ideas (${knowledge.units.length})`,`Tất cả ý tưởng (${knowledge.units.length})`)),list);
    knowledge.units.forEach(u=>{const li=el('li'),row=button('',()=>selectUnit(u.id),'idea-node idea-row');row.dataset.unitId=u.id;row.setAttribute('aria-pressed','false');row.append(el('strong','',u.title));li.append(row);list.append(li);hideControl({part:'idea',id:u.id},li,li,true);});
    document.getElementById('view-nav').after(box);
  }
  function editTools(){
    const bar=el('div','edit-tools');bar.setAttribute('role','toolbar');bar.setAttribute('aria-label',t('Page tools','Công cụ trang'));
    const [undo,redo]=editInfo.history,ask=step=>()=>window.parent.postMessage({type:'distill-page-step',step},'*');
    const back=button(t('Undo','Hoàn tác')+(undo?` (${undo})`:''),ask('undo'),'tool'),again=button(t('Redo','Làm lại')+(redo?` (${redo})`:''),ask('redo'),'tool');
    back.disabled=!undo;again.disabled=!redo;
    const ideas=button(t('All ideas','Tất cả ý tưởng'),()=>{const box=document.getElementById('edit-ideas');box.open=true;box.scrollIntoView({block:'start'});box.querySelector('summary').focus({preventScroll:true});},'tool');
    bar.append(back,again,ideas,el('p','tools-hint',t('Quotes, the transcript and times are the source’s own: they cannot be changed.','Trích dẫn, bản chép lời và mốc thời gian là của nguồn: không sửa được.')));
    document.querySelector('.reader-header').after(bar);
  }
  {const show=showSection;showSection=section=>{show(section);paintHidden();};}
  function startEditing(){document.documentElement.classList.add('editing');editTools();startAsking();ideaList();editOverview();editViews();hideParts();paintHidden();reportEdits();}
