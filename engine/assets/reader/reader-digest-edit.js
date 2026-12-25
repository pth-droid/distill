  // ---------- The digest in the editor (change paper-profile, T8) ----------
  // The renderer puts this file after reader-edit.js, only for a piece with a digest. Its questions, answers, lines of the card
  // and meanings are texts of the page like all others: changed in place, hidden with an eye, undone, and given to Ask AI.
  if(!digest.failed){
    Object.assign(partNames,{question:['question','câu hỏi'],answer:['answer','câu trả lời'],card:['line','dòng'],meaning:['meaning','nghĩa']});
    // A meaning opens at the first use of its term; here all of them stand in a list, so that each can be reached.
    function meaningList(){
      const box=el('section','digest-terms'),list=el('dl');box.append(el('h3','',t('Meanings of the terms','Nghĩa của các thuật ngữ')),el('p','subtle-note',t('A reader opens each one at the first use of its term.','Người đọc mở từng nghĩa ở chỗ thuật ngữ xuất hiện lần đầu.')),list);
      digest.terms.forEach((term,at)=>{
        const row=el('div'),text=el('dd'),words=el('p','card-text',term.meaning),id=term.term,own=term.source==='document';
        text.append(words,proofLine(digestPart(`term.${id}`,term),`term-${at}`,own?null:withIcon('claim-mark','distill',t('Added by Distill, not in the document','Distill thêm, không có trong bài'))));row.append(el('dt','',id),text);list.append(row);
        digestTexts.push({node:words,holder:term,key:'meaning',field:`digest.term.${at}`,limit:'meaning',where:()=>`Meaning of “${id}”`,mark:{part:'meaning',id},box:row,place:text});
      });
      if(digest.terms.length)document.getElementById('chapter-notes').append(box);
    }
    // A quote goes with its text; and a quote of the digest that shares its words with a hidden one is left out too, as the
    // engine does it (digest_page.rs).
    const ownerMark={stop:'answer',card:'card',term:'meaning'},phrase=text=>text.split(' ').length>=4;
    {const why=impliedBy;impliedBy=m=>{
      if(m.part!=='quote'||m.of!=='digest')return why(m);
      const [,kind,id]=m.id.match(/^(\w+)\.(.*)$/s),words=wordsOf(quoteOf(m));
      if(marksOf(ownerMark[kind]).some(mark=>mark.id===id))return t('Hidden with its text','Ẩn cùng phần chữ của nó');
      return marksOf('quote').map(mark=>wordsOf(quoteOf(mark))).some(gone=>gone!==words&&(phrase(gone)&&words.includes(gone)||phrase(words)&&gone.includes(words)))?t('Hidden: it shares words with a hidden quote','Đang ẩn: có lời của một trích dẫn đang ẩn'):'';
    };}
    {const show=showElsewhere;showElsewhere=(field,node)=>{show(field,node);document.querySelectorAll('[data-idea-text]').forEach(other=>{if(other.dataset.ideaText===field)other.textContent=editTexts.get(field).text;});};}
    {const paint=paintHidden;paintHidden=()=>{paint();document.querySelectorAll('#chapter-notes .note-idea').forEach(item=>item.classList.toggle('idea-hidden',ideaHidden(item.dataset.idea)));};}
    {const start=startEditing;startEditing=()=>{
      meaningList();
      digestTexts.forEach(({node,field,holder,key,limit,where,mark,box,place})=>{if(node)editable(node,field,holder,key,where,limits.digest[limit]);hideControl(mark,box,place);});
      start();
    };}
  }
