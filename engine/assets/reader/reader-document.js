  // ---------- The page of a document (change paper-profile, T3 and T4) ----------
  // The renderer puts this file into reader.js, before the line that draws the page, only for a piece made from a document.
  // A place is a section and a page. The chapters are the stops of the route (reader-route.js): each holds its ideas, its
  // figures and the document's own words, closed at first. What the AI did not read stays at the end, with the search.
  const doc=data.document,docNotes={divided:t('The document has no clear sections; Distill divided it','Bài không có mục rõ ràng, Distill tự chia'),figures:t('Distill divided this part by its figures','Distill tự chia theo hình'),
    opening:t('The document gives this part no name','Bài không đặt tên cho phần này'),aside:t('Not read by the AI','AI không đọc phần này')};
  const pagesWord=(first,last)=>first===last?t(`page ${first}`,`trang ${first}`):t(`pages ${first}–${last}`,`trang ${first}–${last}`);
  function placeOf(ids){
    const found=[];
    ids.map(id=>doc.places[id]).filter(Boolean).forEach(([section,first,last])=>{const same=found.find(place=>place.section===section);
      if(!same)found.push({section,first,last});else if(first!==null){same.first=same.first===null?first:Math.min(same.first,first);same.last=Math.max(same.last||0,last);}});
    const words=found.map(place=>[place.section,place.first===null?null:pagesWord(place.first,place.last)].filter(Boolean).join(', ')||t('the opening part','phần mở đầu'));
    return words.length>3?`${words[0]} ${t('to','đến')} ${words[words.length-1]}`:words.join('; ');
  }
  // The pages alone, for a line under a text; without pages, the place in words.
  function pagesOf(ids){
    const found=ids.map(id=>doc.places[id]).filter(Boolean);
    if(!found.length||found.some(place=>place[1]===null))return placeOf(ids);
    const runs=[];
    found.map(([,first,last])=>[first,last]).sort((one,other)=>one[0]-other[0]).forEach(([first,last])=>{const run=runs[runs.length-1];
      if(run&&first<=run[1]+1)run[1]=Math.max(run[1],last);else runs.push([first,last]);});
    if(runs.length===1)return pagesWord(...runs[0]);
    const listed=runs.map(([first,last])=>first===last?first:`${first}–${last}`).join(', ');
    return t(`pages ${listed}`,`trang ${listed}`);
  }
  // Every element that names a place carries its passages; in the app a script puts "open the original" on it.
  function placeMark(ids,words=placeOf(ids)){const mark=el('span','source-link',words);if(words&&ids.length)mark.dataset.placeIds=ids.join(' ');return mark;}
  const labelWords=item=>item.number?`${item.number} ${item.name}`:item.name;
  function labelNode(item){const node=el('span','route-name');if(item.number)node.append(el('b','',item.number),document.createTextNode(' '));node.append(document.createTextNode(item.name));return node;}
  // A long way is no pleasure to watch: only a short one moves smoothly.
  function bring(node,block='start'){node.scrollIntoView({block,behavior:Math.abs(node.getBoundingClientRect().top)>innerHeight*2?'instant':'auto'});}
  const chapterIndex=stop=>(knowledge.chapters||[]).findIndex(chapter=>chapter.id===stop.chapter);
  const stopId=index=>{const at=chapterIndex(doc.stops[index]);return at<0?`stop-${index+1}`:`chapter-${at+1}`;};
  const stopNode=index=>document.getElementById(stopId(index));

  // ---------- The document's own words ----------
  function markPassage(node,id){node.dataset.snippetId=id;node.id=`source-${id}`;node.tabIndex=-1;node.classList.toggle('highlight',sourceHighlight.has(id));return node;}
  function passageRow(id){
    const place=doc.places[id],row=markPassage(el('div','source-row'),id),where=el('div','source-place');
    where.append(placeMark([id],place&&place[1]!==null?pagesWord(place[1],place[2]):''));row.append(where,el('p','',snippets.get(id).text));return row;
  }
  // Many sections would outweigh the answer of their stop: more than two stand in one closed box.
  const MOST_BOXES=2;
  function boxedTexts(stop,texts){
    const count=texts.querySelectorAll(':scope>.source-text').length;if(count<=MOST_BOXES)return;
    const box=el('details','source-texts'),line=el('summary');
    line.append(el('span','source-text-lead',t(`Read the original text (${count} parts)`,`Đọc đoạn gốc (${count} phần)`)));
    if(stop.page)line.append(el('span','source-text-pages',pagesWord(stop.page,stop.last_page||stop.page)));
    box.append(line,...texts.childNodes);texts.append(box);
  }
  function openAround(node){for(let box=node.closest('details');box;box=box.parentElement.closest('details'))box.open=true;}
  function sectionText(group){
    const name=!group.heading?t('this part','phần này'):group.number?t(`section ${group.number}`,`mục ${group.number}`):`“${group.words}”`;
    // A heading with nothing under it but other sections has no text to open.
    if(!group.ids.length){const line=el('p','source-head',group.title);return group.head?markPassage(line,group.head):line;}
    const box=el('details','source-text'),line=el('summary');
    // The one box of a stop says neither its name nor its pages to the eye: both stand under the title of the stop already.
    const alone=doc.groups.filter(other=>other.stop===group.stop).length===1,lead=el('span','source-text-lead',alone?t('Read the original text','Đọc đoạn gốc'):t('Read the original text of ','Đọc đoạn gốc ')+name);
    if(alone)lead.append(el('span','sr-only',` ${name}`));
    line.append(lead);
    if(group.heading&&group.number)line.append(el('span',alone?'source-text-title sr-only':'source-text-title',group.words));
    if(group.pages&&!alone)line.append(el('span','source-text-pages',group.pages));
    if(group.head){markPassage(line,group.head);line.removeAttribute('tabindex');}
    box.append(line,...group.ids.filter(id=>snippets.has(id)).map(passageRow));return box;
  }
  const kept=doc.stops.map(()=>null),textNodes=doc.groups.map(()=>null);
  // The figures and the words of a stop are made once: another detail level draws the ideas again and keeps these as they are.
  function keptParts(index){
    if(kept[index])return kept[index];
    const figures=el('div','stop-figures'),texts=el('div','stop-texts');
    doc.groups.forEach((group,at)=>{if(group.stop===index)texts.append(textNodes[at]=sectionText(group));});boxedTexts(doc.stops[index],texts);
    return kept[index]={figures,texts};
  }
  jumpSource=ids=>{
    route.leave();
    sourceHighlight=new Set(ids);document.getElementById('source-search').value='';renderSource();
    document.querySelectorAll('[data-snippet-id]').forEach(node=>node.classList.toggle('highlight',sourceHighlight.has(node.dataset.snippetId)));
    const found=ids.map(id=>document.getElementById(`source-${id}`)).filter(Boolean);
    found.forEach(openAround);
    const first=found[0];if(!first)return;
    route.hold(doc.stops.findIndex((_,index)=>stopNode(index)?.contains(first)));bring(first,'center');first.focus({preventScroll:true});
    announce(t('Showing the passage in the full text','Đang hiển thị đoạn trong tài liệu gốc'));
  };
  // At the end: the parts that the AI did not read, or what a search found in the whole document.
  renderSource=()=>{
    const query=document.getElementById('source-search').value.trim().toLocaleLowerCase(),list=document.getElementById('transcript-list');
    const count=document.getElementById('source-result-count'),load=document.getElementById('load-source');list.replaceChildren();
    if(!query){
      doc.groups.filter(group=>group.aside).forEach(group=>{
        const box=el('section','source-group source-aside'),title=el('h3','source-group-title',group.title);
        title.append(el('span','source-group-note',[group.pages,docNotes.aside].filter(Boolean).join(' · ')));
        box.append(title,...group.ids.filter(id=>snippets.has(id)).map(passageRow));list.append(box);});
      count.textContent='';load.classList.add('hidden');return;
    }
    const order=doc.groups.flatMap(group=>[...(group.head?[group.head]:[]),...group.ids]),found=order.filter(id=>snippets.get(id)?.text.toLocaleLowerCase().includes(query));
    found.slice(0,sourceLimit).forEach(id=>{const row=button('',()=>jumpSource([id]),'source-found');const place=placeMark([id]);place.className='source-found-place';row.append(place,el('span','source-found-text',snippets.get(id).text));list.append(row);});
    const shown=Math.min(sourceLimit,found.length);
    count.textContent=t(`${found.length} passages · showing ${shown}`,`${found.length} đoạn · đang hiển thị ${shown}`);
    load.textContent=t('Show more passages','Hiển thị thêm đoạn');load.classList.toggle('hidden',shown>=found.length);
  };

  // Neighbouring quotes of one place, such as the rows of a table, stand under each other with one place, one button and one
  // context. The renderer calls this for each block of evidence, after the editor has put its eye on every single quote.
  function joinPlaces(block,item){
    const groups=[];
    block.querySelectorAll('.evidence-entry').forEach((box,at)=>{const ids=item.evidence[at].snippet_ids,place=placeOf(ids),last=groups[groups.length-1];
      if(last?.place===place){last.boxes.push(box);last.ids.push(...ids);}else groups.push({place,boxes:[box],ids:[...ids]});});
    groups.filter(({boxes})=>boxes.length>1).forEach(({place,boxes,ids:all})=>{
      const ids=[...new Set(all)],group=el('div','evidence-group'),foot=el('div','evidence-foot'),context=boxes[0].querySelector('.source-context'),shown=new Set();
      // A page that leaves out the full text has no button, and only the cited passages.
      const whole=boxes[0].querySelector(':scope>button.source-link'),beside=whole?1:0;
      const show=whole&&button(t('Show in the full text','Xem trong tài liệu gốc'),()=>jumpSource(ids),'source-link');
      // The context is each cited passage with its neighbours, once and in the order of the document.
      ids.map(id=>snippets.get(id).index).forEach(at=>{for(let near=at-beside;near<=at+beside;near++)if(source.snippets[near])shown.add(near);});
      context.replaceChildren(context.querySelector('summary'),...[...shown].sort((a,b)=>a-b).map(at=>el('p','',source.snippets[at].text)));
      boxes[0].before(group);boxes.forEach(box=>box.querySelectorAll(':scope>.source-link,:scope>.source-context').forEach(node=>node.remove()));
      foot.append(placeMark(ids,place),...(show?[show]:[]),context);group.append(...boxes,foot);});
    return block;
  }

  // ---------- The stops ----------
  // The quotes of an idea stand under it; the renderer puts the call into chapterNotes.
  function quotesOf(unit){
    const ids=[...new Set((unit.evidence||[]).flatMap(entry=>entry.snippet_ids))];if(!ids.length)return '';
    const box=el('details','note-quotes');box.append(el('summary','',t('Evidence: ','Bằng chứng: ')+placeOf(ids)),evidenceBlock(unit,`quotes-${unit.id}`));return box;
  }
  // The place under the name of a stop leads to its heading, or to its first passage when it has none.
  function stopMark(stop,index){
    const groups=doc.groups.filter(group=>group.stop===index),group=groups.find(item=>item.own)||groups[0],id=group&&(group.head||group.ids[0]);
    const mark=placeMark(id?[id]:[],stopPlace(stop));mark.className='stop-place';return mark;
  }
  function chapterPlace(chapter){const stop=doc.stops.find(item=>item.chapter===chapter.id);return stop?stopPlace(stop):'';}
  function stopPlace(stop){
    const pages=stop.page?pagesWord(stop.page,stop.last_page||stop.page):null;
    return [stop.words&&stop.words!==stop.name?t('In the document: ','Trong bài: ')+stop.title:null,pages,stop.by_figures?docNotes.figures:null,stop.kind==='opening'?docNotes.opening:null].filter(Boolean).join(' · ');
  }
  // Called by chapterNotes each time it has drawn the chapters: every stop in the order of the document, also one without ideas.
  function drawStops(list){
    const articles=doc.stops.map((stop,index)=>{
      let article=chapterIndex(stop)<0?null:[...list.children].find(node=>node.id===stopId(index));
      if(!article){article=el('article','chapter-note');article.id=stopId(index);const head=el('header','chapter-head');head.append(el('span','source-link',stopPlace(stop)),el('h3'));article.append(head,el('p','subtle',t('No substantive ideas in this part.','Phần này không có ý tưởng thực chất.')));}
      const head=article.querySelector('.chapter-head'),title=head.querySelector('h3'),{figures,texts}=keptParts(index);
      title.replaceChildren(labelNode(stop.above&&stop.by_figures?{number:null,name:`${labelWords(stop.above)}, ${stop.name}`}:stop));title.tabIndex=-1;head.prepend(title);head.querySelector('.source-link').replaceWith(stopMark(stop,index));
      article.append(figures);if(texts.childNodes.length)article.append(texts);return article;});
    list.append(...articles);
  }
  {const draw=chapterNotes;chapterNotes=()=>{
    draw();
    if(!document.getElementById('chapter-notes')){const section=el('section','visual-section chapter-notes'),list=el('div','chapter-list');section.id='chapter-notes';section.append(list);drawStops(list);document.getElementById('visuals').append(section);}
    document.querySelector('#view-nav a[href="#chapter-notes"]')?.remove();
    if(doc.groups.length)document.querySelector('#chapter-notes .chapter-list').before(el('p','print-text-note',t('The document’s own words are not printed, except the sections that were open.','Đoạn gốc của tài liệu không được in, trừ các mục đang mở.')));
    if(doc.divided)document.querySelector('#chapter-notes .section-heading')?.append(el('p','source-group-note',docNotes.divided+'.'));
  };}

  // ---------- An idea of a stop, in the panel below ----------
  // The panel stands below the stops with the other views. From an idea of a stop it comes into view, and its link leads back.
  let origin=null;
  document.addEventListener('click',event=>{const target=event.target;if(target.closest?.('#chapter-notes'))origin=target.closest('button,a');else if(!target.closest?.('#detail-panel'))origin=null;},true);
  const originStop=()=>doc.stops.findIndex((_,index)=>stopNode(index)?.contains(origin));
  openPanel=()=>{
    const panel=document.getElementById('detail-panel'),index=origin?originStop():-1;panel.classList.add('active');
    if(index>=0){detail.querySelector('.back-link').textContent=t('← Back to ','← Về ')+labelWords(doc.stops[index]);route.hold(index);}
    if(index>=0||innerWidth<=850)bring(panel);
  };
  {const reset=resetFocus;resetFocus=()=>{const from=origin?.isConnected?origin:null,index=from?originStop():-1;origin=null;reset();if(from){route.hold(index);bring(from,'center');from.focus({preventScroll:true});}};}
