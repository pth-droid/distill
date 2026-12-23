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
  function paintText(node){const item=editTexts.get(node.dataset.field),problem=problemOf(item);node.classList.toggle('edited',item.text!==item.original);node.setAttribute('aria-invalid',String(Boolean(problem)));}
  // Makes the text of `parent` (its first text, before any link or mark) editable where it stands.
  function editable(parent,field,holder,key,where,limit,lines=false){
    if(!parent||typeof holder[key]!=='string')return null;
    if(!editTexts.has(field)){const text=tidy(holder[key],lines);editTexts.set(field,{text,original:text,limit,lines,holder,key,where});}
    const span=el('span','edit-text',holder[key]),first=parent.firstChild;
    if(first&&first.nodeType===Node.TEXT_NODE&&first.data===holder[key])first.replaceWith(span);else if(parent.children.length)parent.prepend(span);else parent.replaceChildren(span);
    span.dataset.field=field;span.spellcheck=true;span.setAttribute('role','textbox');span.setAttribute('aria-label',where());if(lines)span.setAttribute('aria-multiline','true');
    try{span.contentEditable='plaintext-only';}catch{span.contentEditable='true';}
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
    window.parent.postMessage({type:'distill-page-edit',version:editInfo.version,changes:changes.map(([field,item])=>({field,text:item.text})),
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
    editNotes(global.querySelectorAll('.limitation-box>ul>li'),knowledge.limitations,'limitations',()=>'Limitation');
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
  {const read=selectUnit;selectUnit=id=>{read(id);editUnit(id);};}
  {const read=selectRelationship;selectRelationship=id=>{read(id);document.querySelectorAll('[data-unit-id]').forEach(n=>n.setAttribute('aria-pressed','false'));editRelationship(id);};}

  // ---------- The tools ----------
  // Every idea can be reached here, also one that no view and no chapter shows.
  function ideaList(){
    const box=el('details','edit-ideas'),list=el('ul');box.id='edit-ideas';
    box.append(el('summary','',t(`All ideas (${knowledge.units.length})`,`Tất cả ý tưởng (${knowledge.units.length})`)),list);
    knowledge.units.forEach(u=>{const li=el('li'),row=button('',()=>selectUnit(u.id),'idea-node idea-row');row.dataset.unitId=u.id;row.setAttribute('aria-pressed','false');row.append(el('strong','',u.title));li.append(row);list.append(li);});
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
  function startEditing(){document.documentElement.classList.add('editing');editTools();ideaList();editOverview();editViews();reportEdits();}
