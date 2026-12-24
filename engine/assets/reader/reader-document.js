  // ---------- The page of a document (change paper-profile, T3) ----------
  // The renderer puts this file into reader.js, before the line that draws the page, only for a piece made from a
  // document: its full text stands in the groups of its sections, and a place is a section and a page.
  const doc=data.document,docNotes={divided:t('The document has no clear sections; Distill divided it','Bài không có mục rõ ràng, Distill tự chia'),figures:t('Distill divided this part by its figures','Distill tự chia theo hình'),aside:t('Not read by the AI','AI không đọc phần này')};
  const pagesWord=(first,last)=>first===last?t(`page ${first}`,`trang ${first}`):t(`pages ${first}–${last}`,`trang ${first}–${last}`);
  function placeOf(ids){
    const found=[];
    ids.map(id=>doc.places[id]).filter(Boolean).forEach(([section,first,last])=>{const same=found.find(place=>place.section===section);
      if(!same)found.push({section,first,last});else if(first!==null){same.first=same.first===null?first:Math.min(same.first,first);same.last=Math.max(same.last||0,last);}});
    const words=found.map(place=>[place.section,place.first===null?null:pagesWord(place.first,place.last)].filter(Boolean).join(', ')||t('the opening part','phần mở đầu'));
    return words.length>3?`${words[0]} ${t('to','đến')} ${words[words.length-1]}`:words.join('; ');
  }
  function chapterPlace(chapter,index){const own=doc.chapters[chapter.id]||{};return [t(`Chapter ${index+1}`,`Chương ${index+1}`),own.pages,own.by_figures?docNotes.figures:null].filter(Boolean).join(' · ');}
  // The passages in the order of the groups: the parts that the AI did not read come last.
  const docOrder=new Map(doc.groups.flatMap(group=>[...(group.head?[group.head]:[]),...group.ids]).map((id,index)=>[id,index]));
  jumpSource=ids=>{
    document.getElementById('source-browser').open=true;sourceHighlight=new Set(ids);document.getElementById('source-search').value='';
    sourceLimit=Math.max(80,...ids.map(id=>(docOrder.get(id)??0)+10));renderSource();
    const row=document.querySelector('#transcript-list .highlight');if(row){row.scrollIntoView({behavior:'smooth',block:'center'});row.focus({preventScroll:true});}
    announce(t('Showing the passage in the full text','Đang hiển thị đoạn trong toàn văn'));
  };
  renderSource=()=>{
    const query=document.getElementById('source-search').value.trim().toLocaleLowerCase(),list=document.getElementById('transcript-list');
    const matches=id=>snippets.has(id)&&(!query||snippets.get(id).text.toLocaleLowerCase().includes(query));
    const mark=(node,id)=>{node.classList.toggle('highlight',sourceHighlight.has(id));node.dataset.snippetId=id;node.id=`source-${id}`;node.tabIndex=-1;return node;};
    let matched=0,shown=0;list.replaceChildren();
    if(doc.divided)list.append(el('p','source-group-note',docNotes.divided));
    doc.groups.forEach(group=>{
      const head=group.head&&matches(group.head),ids=group.ids.filter(matches);
      // A section that only holds other sections keeps its heading; a search leaves out the groups without a match.
      if(!head&&!ids.length)return;
      matched+=ids.length+(head?1:0);
      if(shown>=sourceLimit)return;
      const box=el('section','source-group'+(group.aside?' source-aside':'')),title=el(`h${Math.min(group.level+2,6)}`,'source-group-title',group.title);
      if(group.head)mark(title,group.head);
      const note=[group.pages,group.by_figures?docNotes.figures:null,group.aside?docNotes.aside:null].filter(Boolean).join(' · ');
      if(note)title.append(el('span','source-group-note',note));
      box.append(title);if(head)shown+=1;
      ids.slice(0,sourceLimit-shown).forEach(id=>{const place=doc.places[id],row=mark(el('div','source-row'),id);
        row.append(el('span','source-link',place&&place[1]!==null?pagesWord(place[1],place[2]):''),el('p','',snippets.get(id).text));row.firstChild.dataset.placeIds=id;box.append(row);shown+=1;});
      list.append(box);
    });
    document.getElementById('source-result-count').textContent=t(`${matched} passages · showing ${shown}`,`${matched} đoạn · đang hiển thị ${shown}`);
    const load=document.getElementById('load-source');load.textContent=t('Show more passages','Hiển thị thêm đoạn');load.classList.toggle('hidden',shown>=matched);
  };
  if(doc.divided){const draw=chapterNotes;chapterNotes=()=>{draw();const heading=document.querySelector('#chapter-notes .section-heading');if(heading)heading.append(el('p','source-group-note',docNotes.divided+'.'));};}
