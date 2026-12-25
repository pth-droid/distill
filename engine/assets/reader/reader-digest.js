  // ---------- The digest of a document (change paper-profile, T8) ----------
  // The renderer puts this file after reader-route.js, only for a piece whose digest step ran (digest_page.rs gives the data).
  // Each stop is a question with its answer. One switch for the page says how much stands under it. Everything is drawn once and
  // a level only hides what is deeper, so nothing at a higher level can be missing at a deeper one.
  const digest=doc.digest,editingPage=Boolean(document.getElementById('distill-page-edit'));
  // The parts with quotes, by the names of digest_page.rs; and each text of the digest with its place, for the editor.
  const digestParts=new Map(),digestTexts=[];
  const digestPart=(id,item)=>{if(!digestParts.has(id))digestParts.set(id,{id,status:'source',evidence:item.evidence});return digestParts.get(id);};
  const digestIcons={
    this_study:'<path d="M8 2.5h4M8.6 2.5v5L4 15.4a1.4 1.4 0 0 0 1.2 2.1h9.6a1.4 1.4 0 0 0 1.2-2.1L11.4 7.5v-5M6 12.5h8"/>',
    other_study:'<path d="M10 5.2C8.3 3.9 5.8 3.5 2.8 3.7v11.6c3-.2 5.5.2 7.2 1.5 1.7-1.3 4.2-1.7 7.2-1.5V3.7c-3-.2-5.5.2-7.2 1.5zM10 5.2v11.6"/>',
    authors_reading:'<path d="M3.5 16.5l.9-3.7L13.6 3.6a1.6 1.6 0 0 1 2.3 0l.5.5a1.6 1.6 0 0 1 0 2.3L7.2 15.6zM12 5.2l2.8 2.8"/>',
    distill:'<circle cx="10" cy="10" r="7.5"/><path d="M10 6.5v7M6.5 10h7"/>',
    unclear:'<circle cx="10" cy="10" r="7.5"/><path d="M7.9 7.9a2.2 2.2 0 1 1 3.2 2c-.8.4-1.1.8-1.1 1.6M10 14v.1"/>',
    none:'<circle cx="10" cy="10" r="7.5"/><path d="M6.5 10h7"/>'};
  function withIcon(cls,icon,words){const node=el('span',cls);node.innerHTML=`<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false">${digestIcons[icon]}</svg>`;node.append(el('span','',words));return node;}

  // ---------- Whose claim, and where it stands ----------
  const ownerNames={this_study:t('This study','Của bài này'),other_study:t('Another study','Nghiên cứu khác'),authors_reading:t('The authors’ reading','Tác giả diễn giải'),distill:t('Added by Distill','Distill thêm'),unclear:t('Not clear whose claim','Chưa rõ của ai')};
  function claimMark(id){
    const claim=digest.claims&&Object.hasOwn(digest.claims,id)?digest.claims[id]:null;
    return claim&&withIcon(`claim-mark claim-${claim.owner}`,claim.owner,ownerNames[claim.owner]+(claim.citations.length?` ${claim.citations.join(', ')}`:''));
  }
  // The line under a text: marks, its place, and its quotes behind a button.
  function proofLine(item,key,...marks){
    const box=el('div','digest-proof'),row=el('div','digest-meta'),ids=[...new Set((item.evidence||[]).flatMap(entry=>entry.snippet_ids))];
    row.append(...marks.filter(Boolean));
    if(ids.length){
      const quotes=el('div','note-quotes'),count=item.evidence.length;quotes.id=`quotes-${key}`;quotes.hidden=true;quotes.append(evidenceBlock(item,`evidence-${key}`));
      const show=button(count>1?t(`${count} quotes`,`${count} trích dẫn`):t('Quote','Trích dẫn'),()=>{quotes.hidden=!quotes.hidden;show.setAttribute('aria-expanded',String(!quotes.hidden));},'quotes-button');
      show.setAttribute('aria-expanded','false');show.setAttribute('aria-controls',quotes.id);
      const place=placeMark(ids,pagesOf(ids));place.title=placeOf(ids);row.append(place,show);box.append(row,quotes);
    }else if(row.childNodes.length)box.append(row);
    return box;
  }

  // ---------- The parts of a stop ----------
  const results={yes:t('Yes','Có'),no:t('No','Không'),very_little:t('Very little','Rất ít'),partly:t('Partly','Một phần'),not_stated:t('Not stated in the document','Bài không nêu')};
  // An answer that opens with the word of its result is not given that word twice.
  const opensWith=(text,word)=>text.toLocaleLowerCase().startsWith(word.toLocaleLowerCase())&&/^[.,:;]/.test(text.slice(word.length));
  function answerLine(part){
    const line=el('p','stop-answer'),body=el('span','answer-text',part.answer),word=part.result&&results[part.result],cls=`verdict${part.result==='not_stated'?' is-missing':''}`;
    if(word&&!opensWith(part.answer,word))line.append(el('strong',cls,`${word}.`),document.createTextNode(' '));
    else if(word&&!editingPage)body.replaceChildren(el('strong',cls,part.answer.slice(0,word.length+1)),document.createTextNode(part.answer.slice(word.length+1)));
    line.append(body);return line;
  }
  function saidOf(part){
    const box=el('div','stop-said'),id=part.chapter_id,where=what=>()=>`${what} “${labelWords(doc.stops.find(stop=>stop.chapter===id))}”`;
    if(part.question){const line=el('p','stop-question',part.question);box.append(line);digestTexts.push({node:line,holder:part,key:'question',field:`digest.stop.${id}.question`,limit:'question',where:where('Question of'),mark:{part:'question',id},box:line,place:line});}
    if(part.answer){
      const holder=el('div','stop-reply'),line=answerLine(part);holder.append(line,proofLine(digestPart(`stop.${id}`,part),`stop-${id}`));box.append(holder);
      digestTexts.push({node:line.querySelector('.answer-text'),holder:part,key:'answer',field:`digest.stop.${id}.answer`,limit:'answer',where:where('Answer of'),mark:{part:'answer',id},box:holder,place:holder});
    }
    return box;
  }
  const cardNames={study_type:t('Kind of study','Loại nghiên cứu'),asked:t('What was asked','Hỏi điều gì'),studied:t('What was studied','Nghiên cứu trên gì'),how:t('How','Làm thế nào'),found:t('What was found','Thấy điều gì'),concluded:t('What the authors conclude','Tác giả kết luận'),limits:t('Limits','Giới hạn')};
  function paperCard(){
    const box=el('section','paper-card'),list=el('dl');box.dataset.level='2';box.append(el('h4','',t('At a glance','Tóm tắt nhanh')),list);
    digest.card.forEach(line=>{
      const row=el('div'),text=el('dd'),id=line.field;row.append(el('dt','',cardNames[id]),text);list.append(row);
      const place={mark:{part:'card',id},box:row,place:text};
      if(line.state==='stated'){const words=el('p','card-text',line.text);text.append(words,proofLine(digestPart(`card.${id}`,line),`card-${id}`));digestTexts.push({...place,node:words,holder:line,key:'text',field:`digest.card.${id}`,limit:'card',where:()=>`Paper card “${cardNames[id]}”`});}
      // "Not stated" is said only when the document does not say it; a line that the checks refused is no silence of the document.
      else{text.append(line.state==='not_stated'?withIcon('card-none is-missing','none',results.not_stated):el('span','card-none',t('Distill could not write this line reliably. The document may say it.','Distill chưa viết được dòng này đúng với bài. Bài có thể có nêu.')));digestTexts.push(place);}
    });
    return box;
  }
  function ideaItem(id,index,level){
    const unit=units.get(id),item=el('li','note-idea'),key=`${index}-${id}`,more=el('div','idea-more');item.dataset.idea=id;item.dataset.level=String(level);more.id=`more-${key}`;
    const named=(node,name)=>{node.dataset.ideaText=`idea.${id}.${name}`;return node;};
    // In the editor an idea opens in the panel, where its texts are changed.
    const title=named(button(unit.title,()=>editingPage?selectUnit(id):unfold(item,!item.classList.contains('open')),'note-idea-title'),'title');
    if(!editingPage){title.setAttribute('aria-expanded','false');title.setAttribute('aria-controls',more.id);}
    if(unit.explanation&&unit.explanation!==unit.summary)more.append(named(el('p','note-explanation',unit.explanation),'explanation'));
    unit.caveats.forEach((note,at)=>more.append(named(el('p','caveat',note),`caveat.${at}`)));
    if(unit.needs_visual)more.append(el('p','caveat',t('This idea rests on a figure, a table or a formula. Check the original document.','Ý này dựa vào hình, bảng hoặc công thức. Cần xem tài liệu gốc.')));
    if(unit.technical_terms.length)more.append(el('p','technical-terms',t('Technical terms: ','Thuật ngữ: ')+unit.technical_terms.join(' · ')));
    more.append(button(t('Links to other ideas','Liên kết với ý khác'),()=>toPanel(id),'idea-panel'));
    item.append(title,named(el('p','note-summary',unit.summary),'summary'),proofLine(unit,key,claimMark(id),unit.status==='uncertain'?badge(unit):null),more);return item;
  }
  function unfold(item,open){item.classList.toggle('open',open);const title=item.querySelector('.note-idea-title');if(!editingPage)title.setAttribute('aria-expanded',String(open));if(!open)item.querySelector('.idea-return')?.remove();}
  // All ideas of a chapter: its own, and those under them, in their order.
  function ideasOf(chapter){const found=new Set(),walk=ids=>ids.forEach(id=>{if(units.has(id)&&!found.has(id)){found.add(id);walk(units.get(id).child_ids);}});walk(chapter?chapter.unit_ids:[]);return [...found];}
  function drawStop(stop,index){
    const chapter=(knowledge.chapters||[])[chapterIndex(stop)],part=digest.stops.find(item=>item.chapter_id===stop.chapter),{figures,texts}=keptParts(index),all=ideasOf(chapter);
    const article=el('article','chapter-note'),head=el('header','chapter-head'),title=el('h3');article.id=stopId(index);title.tabIndex=-1;
    title.append(labelNode(stop.above&&stop.by_figures?{number:null,name:`${labelWords(stop.above)}, ${stop.name}`}:stop));head.append(title,stopMark(stop,index));article.append(head);
    const said=Boolean(part&&(part.question||part.answer)),chosen=(part?part.idea_ids:[]).filter(id=>units.has(id)),main=chosen.length?chosen:all.slice(0,3),rest=all.filter(id=>!main.includes(id));
    if(said)article.append(saidOf(part));
    if(index===cardStop&&digest.card?.length)article.append(paperCard());
    if(!main.length&&!said)article.append(el('p','subtle',t('No substantive ideas in this part.','Phần này không có ý tưởng thực chất.')));
    const list=(ids,level)=>{const node=el('ol','note-ideas');node.append(...ids.map(id=>ideaItem(id,index,level)));if(ids.length)article.append(node);};
    // A stop without a question shows its main ideas at each level: they are all it has.
    list(main,said?2:1);
    figures.dataset.level='2';article.append(figures);
    const others=rest.filter(id=>digest.claims?.[id]?.owner==='other_study'),own=rest.filter(id=>!others.includes(id));
    [[own,t('More in this section','Chi tiết trong mục này')],[others,t('What other studies said','Nghiên cứu khác nói gì')]].forEach(([ids,name])=>{if(!ids.length)return;const line=el('h4','stop-more',name);line.dataset.level='3';article.append(line);list(ids,3);});
    if(texts.childNodes.length)article.append(texts);
    return article;
  }
  const cardStop=Math.max(0,doc.stops.findIndex(stop=>stop.kind==='overview'));

  // ---------- Meanings ----------
  // The first use of a term that a reader sees opens its meaning. A deeper level can hold an earlier use, so each level has its own.
  const levelOf=node=>node.closest('.idea-more')?3:Number(node.closest('[data-level]')?.dataset.level||1);
  function termPattern(name){
    const [,before,inside,after]=name.match(/^(.*?)\s*\(([^()]+)\)\s*(.*)$/)||[],forms=[name,...(inside?[`${before} ${after}`.trim(),inside]:[])].filter(form=>[...form].length>1).sort((a,b)=>b.length-a.length);
    // A short sign such as "Tg" is another word in small letters; a phrase can open a sentence.
    return forms.map(form=>new RegExp(`(?<![\\p{L}\\p{N}])${form.replace(/[.*+?^${}()|[\]\\]/g,'\\$&').replace(/\s+/g,'\\s+')}(?![\\p{L}\\p{N}])`,[...form].length<6?'u':'iu'));
  }
  function meaningOf(term){
    const note=el('span','term-note',term.meaning),from=el('span','term-from');
    if(term.source==='document'){const ids=[...new Set(term.evidence.flatMap(entry=>entry.snippet_ids))];from.append(t('From the document','Theo bài'));if(ids.length)from.append(': ',placeMark(ids));}
    else from.append(withIcon('','distill',t('Added by Distill, not in the document','Distill thêm, không có trong bài')));
    note.append(from);return note;
  }
  function putTerms(section,depth){
    section.querySelectorAll('.term-note').forEach(note=>note.remove());
    section.querySelectorAll('.term').forEach(word=>{const site=word.parentElement;word.replaceWith(word.textContent);site.normalize();});
    const sites=[...section.querySelectorAll('.stop-question,.answer-text,.card-text,.note-summary,.note-explanation,.idea-more>.caveat')].filter(node=>levelOf(node)<=depth);
    digest.terms.forEach((term,number)=>{const patterns=termPattern(term.term);sites.some(site=>putTerm(term,`term-${number}`,site,patterns));});
  }
  function putTerm(term,id,site,patterns){
    const walker=document.createTreeWalker(site,NodeFilter.SHOW_TEXT),texts=[];while(walker.nextNode())if(!walker.currentNode.parentElement.closest('button'))texts.push(walker.currentNode);
    for(const pattern of patterns)for(const text of texts){
      const found=pattern.exec(text.data);if(!found)continue;
      const use=text.splitText(found.index);use.splitText(found[0].length);
      const note=meaningOf(term),open=on=>{note.hidden=!on;word.setAttribute('aria-expanded',String(on));},word=button(found[0],()=>{open(note.hidden);if(!note.hidden)announce(term.meaning);},'term');
      note.id=id;open(false);word.setAttribute('aria-controls',id);word.addEventListener('keydown',event=>{if(event.key==='Escape'&&!note.hidden){event.stopPropagation();open(false);}});use.replaceWith(word);
      let last=site.closest('p');while(last.nextElementSibling?.classList.contains('term-note'))last=last.nextElementSibling;last.after(note);return true;
    }
    return false;
  }

  // ---------- The switch ----------
  const levels=[['essence',t('Essence','Cốt lõi')],['main',t('Main points','Ý chính')],['detail',t('Detail','Chi tiết')]],WORDS_A_MINUTE=200;
  const levelKey=`distill-level-${source.content_hash||source.source_id||''}`,radios=[];
  let levelNow='main',levelChosen=null,appKeepsLevel=false;
  // The time is counted from the words of the level: not the quotes, the figures, the marks or the document's own text.
  function minutes(section,depth){
    const walker=document.createTreeWalker(section,NodeFilter.SHOW_TEXT);let count=0;
    while(walker.nextNode()){const text=walker.currentNode,node=text.parentElement;if(levelOf(node)<=depth&&!node.closest('.digest-meta,.note-quotes,.stop-texts,.stop-figures,.term-note,.idea-panel,.stop-place,.digest-terms,.edit-part-bar,.print-text-note,.sr-only'))count+=text.data.split(/\s+/).filter(Boolean).length;}
    return Math.max(1,Math.round(count/WORDS_A_MINUTE));
  }
  function setLevel(name){
    const depth=levels.findIndex(([value])=>value===name)+1,section=document.getElementById('chapter-notes');if(!depth)return;
    // The stop that is being read stays where it is, or comes to the top when it is too short now.
    const line=(parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--route-top'))||0)+132,tops=doc.stops.map((_,index)=>stopNode(index).getBoundingClientRect().top),at=tops.findLastIndex(top=>top<=line);
    const change=()=>{levelNow=name;section.dataset.depth=String(depth);radios.forEach(radio=>{radio.checked=radio.value===name;});section.querySelectorAll('.note-idea').forEach(item=>{item.classList.remove('shown');unfold(item,depth===3);});if(!editingPage)putTerms(section,depth);};
    if(at<0||!section.getClientRects().length){change();return;}
    route.hold(at);change();
    const box=stopNode(at).getBoundingClientRect();scrollBy({top:tops[at]+box.height>line+40?box.top-tops[at]:box.top-line+62,behavior:'instant'});
  }
  function chooseLevel(name){
    levelChosen=name;setLevel(name);announce(t('Showing: ','Đang hiện: ')+levels.find(([value])=>value===name)[1]);
    try{localStorage.setItem(levelKey,name);}catch{}if(appKeepsLevel)tellLevel();
  }
  const tellLevel=()=>window.parent.postMessage({type:'distill-page-level',level:levelChosen},'*');
  // In the app the library keeps the level with the piece, as it keeps the last stop; the app says both in one message.
  addEventListener('message',event=>{if(event.source!==window.parent||window.parent===window||event.data?.type!=='distill-page-last')return;appKeepsLevel=true;if(levelChosen)tellLevel();else if(event.data.level&&event.data.level!==levelNow)setLevel(event.data.level);});
  function drawSwitch(){
    const section=document.getElementById('chapter-notes'),box=el('fieldset','depth'),set=el('div','depth-set');box.append(el('legend','',t('Skim or read closely?','Bạn muốn đọc lướt hay đọc kỹ?')),set);
    levels.forEach(([value,name],at)=>{const label=el('label'),radio=el('input');radio.type='radio';radio.name='depth';radio.value=value;radio.checked=value===levelNow;radio.addEventListener('change',()=>chooseLevel(value));radios.push(radio);const time=minutes(section,at+1);label.append(radio,el('span','',name),el('small','',t(`${time} min`,`${time} phút`)));set.append(label);});
    document.getElementById('route-depth').append(box);
    let kept=null;try{kept=localStorage.getItem(levelKey);}catch{}if(kept&&kept!==levelNow)setLevel(kept);
  }

  // ---------- Links ----------
  // An idea of a stop opens in its place. From there a button goes on to the panel, where its links are; the way back is the panel's own.
  let onlyPanel=false;
  function toPanel(id){onlyPanel=true;try{selectUnit(id);}finally{onlyPanel=false;}}
  // A link in a stop, such as a mark of a chart, opens the idea where it stands, also when the level hides it.
  function openInStop(id,from){
    const near=from.closest('.chapter-note'),nodes=[...document.querySelectorAll('.note-idea')].filter(item=>item.dataset.idea===id),item=nodes.find(node=>near?.contains(node))||nodes[0];if(!item)return false;
    item.classList.add('shown');unfold(item,true);route.hold(doc.stops.findIndex((_,index)=>stopNode(index).contains(item)));
    if(!item.querySelector('.idea-return'))item.querySelector('.idea-more').append(button(t('← Back to the figure','← Về hình'),()=>{item.querySelector('.idea-return').remove();route.hold(doc.stops.findIndex((_,index)=>stopNode(index).contains(from)));bring(from,'center');from.focus({preventScroll:true});},'idea-return'));
    bring(item,'center');item.querySelector('.note-idea-title').focus({preventScroll:true});announce(t('Selected ','Đã chọn ')+units.get(id).title);return true;
  }
  if(digest.failed){
    const why={provider:t('The AI service did not deliver the questions and answers of this document.','Dịch vụ AI không trả về phần câu hỏi và câu trả lời của tài liệu này.'),checks:t('The questions and answers that the AI wrote did not pass Distill’s checks.','Phần câu hỏi và câu trả lời do AI viết không qua được bước kiểm tra của Distill.')}[digest.failed.reason];
    const draw=chapterNotes;chapterNotes=()=>{draw();document.getElementById('chapter-notes').prepend(el('p','digest-failed',`${why} ${t('This page shows the checked ideas.','Trang này chỉ có các ý đã được kiểm tra.')}`));};
  }else{
    chapterNotes=()=>{
      const section=el('section','visual-section chapter-notes'),list=el('div','chapter-list');section.id='chapter-notes';section.dataset.depth='2';
      section.append(el('h2','sr-only',t('The document, section by section','Tài liệu theo từng mục')));
      if(doc.divided)section.append(el('p','source-group-note',docNotes.divided+'.'));
      if(doc.groups.length)section.append(el('p','print-text-note',t('The document’s own words are not printed, except the sections that were open.','Đoạn gốc của tài liệu không được in, trừ các mục đang mở.')));
      list.append(...doc.stops.map(drawStop));section.append(list);document.getElementById('visuals').append(section);if(!editingPage)putTerms(section,2);
    };
    // The mark of an idea in the other views and in the panel.
    {const draw=nodeButton;nodeButton=(id,index)=>{const card=draw(id,index);if(digest.claims?.[id]&&digest.claims[id].owner!=='this_study')card.querySelector('.idea-node').append(claimMark(id));return card;};}
    {const show=selectUnit;selectUnit=id=>{const from=origin?.closest('#chapter-notes')?origin:null;if(from&&!onlyPanel&&!editingPage&&openInStop(id,from))return;show(id);const mark=claimMark(id);if(mark)detail.querySelector(':scope>.status-badge').after(mark);};}
    addEventListener('beforeprint',()=>document.querySelectorAll('#print-reference>section').forEach((part,at)=>{const mark=claimMark(knowledge.units[at].id);if(mark)part.querySelector('.status-badge').after(mark);}));
    // A link to a part that the level hides, such as the figure of a stop, shows it first.
    document.addEventListener('click',event=>{const link=event.target.closest?.('a[href^="#"]'),target=link&&document.getElementById(link.getAttribute('href').slice(1)),hidden=target?.closest('#chapter-notes [data-level]');if(hidden&&!hidden.getClientRects().length)chooseLevel(levels[Number(hidden.dataset.level)-1][0]);},true);
    queueMicrotask(drawSwitch);
  }
