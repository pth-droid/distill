  // ---------- A page with left-out parts (change editor-finishing, M2) ----------
  // The renderer puts this file into reader.js, before the line that draws the page, only when a person hid the
  // transcript or all quotes of an idea. What is hidden is not in the page data at all; this keeps the rest working.
  const leftOut=data.reader.left_out,noQuotes=new Set(leftOut.without_quotes||[]);
  {const draw=evidenceBlock;evidenceBlock=(item,targetId)=>{
    const block=draw(item,targetId);
    // The idea has evidence that this page does not show: the usual "no reliable passage" would be untrue.
    if(noQuotes.has(item.id)){const line=block.querySelector('.subtle');if(line)line.textContent=t('This page does not show the quotes for this point.','Trang này không hiển thị trích dẫn của ý này.');}
    if(leftOut.transcript)block.querySelectorAll('.evidence-entry').forEach((box,i)=>{
      box.querySelectorAll(':scope>button').forEach(b=>b.remove());
      // Only the cited passages are in the file, so they are all the context there is.
      const context=box.querySelector('.source-context');context.querySelectorAll('p').forEach(p=>p.remove());
      item.evidence[i].snippet_ids.map(id=>snippets.get(id)).forEach(s=>{const p=el('p');if(s.speaker)p.append(el('strong','',s.speaker+': '));p.append(document.createTextNode(s.text));context.append(p);});
    });
    return block;};}
  if(leftOut.transcript){
    // A citation opens the video at its time, or only names it when there is no video.
    inlineCitations=item=>{const refs=el('sup','inline-citations');(item.evidence||[]).forEach((e,i)=>{const first=snippets.get(e.snippet_ids[0]),link=videoLink(first.start,`[${first.start===null?i+1:time(first.start)}]`);link.className='inline-citation';refs.append(link);});return refs;};
    renderSource=()=>{};jumpSource=()=>{};
    {const show=showSection;showSection=section=>{show(section);detail.querySelector(':scope>button:last-child').remove();};}
    {const draw=chapterNotes;chapterNotes=()=>{draw();const list=document.querySelector('.chapter-list');if(!list)return;
      const plain=()=>list.querySelectorAll('.condensed-note button').forEach(b=>b.replaceWith(el('span','',b.textContent)));plain();new MutationObserver(plain).observe(list,{childList:true});};}
  }
