  // ---------- The route of a document (change paper-profile, T4) ----------
  // One vertical line at the left of the text, the only way to move between the stops. It fills while the person reads. At 1100
  // pixels or less it is a thin bar at the top that opens the same line. It stands beside reader-document.js in reader.js.
  const route=(()=>{
    const narrow=matchMedia('(max-width:1100px)'),root=document.documentElement,last=doc.stops.length-1,shortPage=page=>page?t(`p. ${page}`,`tr. ${page}`):'';
    const line=el('i','route-line'),fill=el('i','route-fill'),way=el('div','route-way'),list=el('ol'),body=el('div','route-body'),nav=el('nav','route');
    const bar=button('',()=>menu(!nav.classList.contains('open')),'route-bar'),barName=el('span','route-now'),barCount=el('span','route-count'),barFill=el('i','route-progress'),nodes=[],links=[];
    let current=-1,past=false,locked=null,settled=false,timer=0,started=false,appKeeps=false,tails=[];

    // ---------- Drawing ----------
    function linkTo(item,href,go,cls){
      const link=el('a',cls),page=item.time||shortPage(item.page);link.href=href;link.append(labelNode(item));if(page)link.append(el('small','',page));
      if(item.title&&(item.words!==item.name||item.name.length>34))link.title=item.title;  // its own heading, or the end of a long one
      link.addEventListener('click',event=>{event.preventDefault();go();});return link;
    }
    function openText(at){const box=textNodes[at],index=doc.groups[at].stop;menu(false);openAround(box);hold(index);bring(box);(box.querySelector('summary')||box).focus({preventScroll:true});}
    const groupHref=at=>{const group=doc.groups[at];return `#source-${group.head||group.ids[0]}`;};
    function draw(){
      nav.setAttribute('aria-label',docNotes.route||t('Route of the document','Tuyến của tài liệu'));bar.setAttribute('aria-expanded','false');bar.setAttribute('aria-controls','route-body');body.id='route-body';
      bar.innerHTML='<svg viewBox="0 0 20 20" aria-hidden="true" focusable="false"><path d="M5 7.5l5 5 5-5"/></svg>';bar.prepend(barName,barCount);bar.append(barFill);
      const depth=el('div');depth.id='route-depth';body.append(depth);  // the place of the reading switch (M3)
      if(doc.divided)body.append(el('p','route-note',docNotes.divided));
      doc.stops.forEach((stop,index)=>{
        const above=stop.above,before=doc.stops[index-1]?.above;
        if(above&&above.title!==before?.title){
          const group=above.group===null?null:doc.groups[above.group],item=el('li','route-above');
          item.append(group?linkTo({...above,page:group.page},groupHref(above.group),()=>openText(above.group)):labelNode(above));
          if(stop.by_figures)item.append(el('span','route-note',docNotes.figures));list.append(item);
        }
        const item=el('li','route-stop'),link=linkTo(stop,`#${stopId(index)}`,()=>{const small=narrow.matches;menu(false);go(index);(small?stopNode(index).querySelector('h3'):link).focus({preventScroll:true});},'route-link');
        const inside=doc.groups.map((group,at)=>({group,at})).filter(({group,at})=>group.stop===index&&!group.own&&at!==above?.group);item.append(link);
        if(inside.length){const subs=el('ol','route-subs'),top=Math.min(...inside.map(({group})=>group.level));
          inside.forEach(({group,at})=>{const sub=el('li');sub.style.setProperty('--deep',group.level-top);sub.append(linkTo(group,groupHref(at),()=>openText(at)));subs.append(sub);});item.append(subs);}
        nodes.push(item);links.push(link);list.append(item);
      });
      way.append(line,fill,list);body.append(way,tail());nav.append(bar,body);
      const main=document.getElementById('reader'),column=el('div','route-column');column.append(...main.childNodes);main.append(nav,column);main.classList.add('has-route');
    }
    // Under the line: what stands below the stops.
    function tail(){
      const box=el('div','route-tail'),end=(name,target,go)=>{const link=linkTo({name,page:target.page},target.href,()=>{menu(false);go();});box.append(link);tails.push({link,name,node:target.node});};
      const views=document.getElementById('view-nav'),browser=document.getElementById('source-browser');
      if(document.querySelector('#visuals>*'))end(t('Other views','Các góc nhìn khác'),{href:'#view-nav',node:views},()=>bring(views));
      if(!browser.hidden){
        const search=document.getElementById('source-search');
        end(docNotes.search||t('Search the full text','Tìm trong tài liệu gốc'),{href:'#source-browser',node:browser},()=>{browser.open=true;bring(browser);search.focus({preventScroll:true});});
        const asides=doc.groups.filter(group=>group.aside);
        if(asides.length)box.append(el('p','route-note',docNotes.aside));
        asides.forEach((group,at)=>box.append(linkTo(group,groupHref(doc.groups.indexOf(group)),()=>{menu(false);search.value='';renderSource();browser.open=true;const title=browser.querySelectorAll('.source-aside .source-group-title')[at];title.tabIndex=-1;bring(title);title.focus({preventScroll:true});})));
      }
      return box;
    }

    // ---------- The mark ----------
    const top=()=>parseFloat(getComputedStyle(root).getPropertyValue('--route-top'))||0;
    // The app hides its frame when another page of the app comes into view: nothing has a size then, and nobody reads.
    const hiddenFrame=()=>!document.querySelector('.route-column')?.getClientRects().length;
    // The stop that reaches this line is the one being read. When the end of the page leaves no room to bring the last stop up
    // to it, the line goes down to that stop on the last part of the way. On a page that cannot scroll it stays where it is.
    function readingLine(lastTop){const line=top()+132,whole=root.scrollHeight-innerHeight,rest=Math.max(0,whole-scrollY),zone=Math.min(innerHeight*.7,whole),end=Math.max(line,lastTop-rest+1);return rest>=zone?line:line+(end-line)*(1-rest/zone);}
    const dot=index=>links[index].offsetTop+(narrow.matches?22:19);
    function mark(index,after){
      current=index;past=after;
      nodes.forEach((node,at)=>{const here=at===index&&!after;node.classList.toggle('here',here);node.classList.toggle('done',at<index||after);
        if(here)links[at].setAttribute('aria-current','step');else links[at].removeAttribute('aria-current');links[at].tabIndex=at===index?0:-1;});
      // The route scrolls on its own; the page does not move.
      const node=nodes[index],at=way.offsetTop+node.offsetTop;if(at<body.scrollTop+40||at+node.offsetHeight>body.scrollTop+body.clientHeight-40)body.scrollTop=Math.max(0,at-body.clientHeight/2);
    }
    function look(){
      if(!started||hiddenFrame())return;
      const boxes=doc.stops.map((_,index)=>stopNode(index)?.getBoundingClientRect());if(boxes.some(box=>!box))return;const y=readingLine(boxes[last].top);
      let index=0;boxes.forEach((box,at)=>{if(box.top<=y)index=at;});
      if(locked!==null)index=locked;
      const ends=tails.map(({node})=>node.isConnected&&node.getBoundingClientRect().top<=y),after=locked===null&&index===last&&boxes[last].bottom<=y&&ends.some(Boolean);
      if(index!==current||after!==past)mark(index,after);
      const part=after?1:locked!==null?0:Math.max(0,Math.min(1,(y-boxes[index].top)/boxes[index].height));
      const first=dot(0),here=dot(index),next=index<last?dot(index+1):here;
      line.style.top=fill.style.top=`${first}px`;line.style.height=`${dot(last)-first}px`;fill.style.height=`${here-first+(next-here)*part}px`;barFill.style.width=`${(index+part)/doc.stops.length*100}%`;
      const at=after?ends.lastIndexOf(true):-1;tails.forEach(({link},place)=>place===at?link.setAttribute('aria-current','true'):link.removeAttribute('aria-current'));
      barName.textContent=at<0?labelWords(doc.stops[index]):tails[at].name;barCount.textContent=`${index+1}/${doc.stops.length}`;
    }
    // A chosen stop keeps its mark until the person scrolls; the way there is no scroll of the person.
    const settleSoon=wait=>{clearTimeout(timer);timer=setTimeout(()=>{settled=locked!==null;},wait);};
    function hold(index){if(index<0){release();return;}locked=index;settled=false;settleSoon(400);look();remember(index);}
    function release(){locked=null;settled=false;look();}
    function go(index){hold(index);bring(stopNode(index));}

    // ---------- Back to the place ----------
    // A link in the text that leaves the sentence being read (a passage in the full text: "Show in the full text", a hit of the
    // search) keeps that place first: the thing at the reading line, and how far down the window it stands. One small button, "Back",
    // brings the same thing to the same height, with the boxes around it open. The last five places are kept. Moving along the route
    // (its links, the arrow keys, Alt+Down and Alt+Up) keeps nothing: the route is always there to go again. The place is a node, not a
    // number of pixels, because the page changes its height when a box opens.
    const trail=[],MOST_PLACES=5;
    const back=button('',()=>comeBack(),'route-back'),backKey=el('kbd','route-back-key');
    back.append(el('span','route-back-label',t('← Back','← Quay lại')),backKey);back.hidden=true;document.body.append(back);
    function readingNow(){
      const column=document.querySelector('.route-column'),box=column?.getBoundingClientRect();if(!box)return null;
      const x=Math.max(2,Math.min(innerWidth-2,box.left+Math.min(box.width/2,300)));
      let node=document.elementFromPoint(x,innerHeight/3);if(!node||!column.contains(node)||node===column)node=stopNode(Math.max(0,current));
      return node?{node,offset:node.getBoundingClientRect().top}:null;
    }
    function showBack(){back.hidden=!trail.length;}
    function leave(){
      if(!started||hiddenFrame()||root.classList.contains('editing'))return;
      const place=readingNow(),top=trail[trail.length-1];if(!place||(top&&top.node===place.node&&Math.abs(top.offset-place.offset)<40))return;
      trail.push(place);if(trail.length>MOST_PLACES)trail.shift();showBack();
    }
    function comeBack(){
      let place=trail.pop();while(place&&!place.node.isConnected)place=trail.pop();showBack();if(!place)return;
      openAround(place.node);
      scrollBy({top:place.node.getBoundingClientRect().top-place.offset,behavior:'instant'});
      release();if(!place.node.hasAttribute('tabindex'))place.node.tabIndex=-1;place.node.focus({preventScroll:true});
      announce(t('Back at the place you were reading','Đã về chỗ đang đọc'));
    }
    // The shortcuts: Alt+Backspace back to the place, Alt+Down and Alt+Up to the next and the previous section, Alt+F to search the full
    // text. The person can change them in the settings of the app (ui/keys.js), which tells the page. Alt+Left is the browser's own
    // "leave the page", and a single letter would act while a person writes, so a key needs Alt, Ctrl or Meta (or is a function key).
    // They are heard here when the focus is in the page; when the focus is in the window of the app, the app tells the page what to do.
    // A saved file outside the app keeps the defaults.
    const noMods={alt:true,ctrl:false,shift:false,meta:false};
    let shortcuts={back:{code:'Backspace',...noMods},next:{code:'ArrowDown',...noMods},prev:{code:'ArrowUp',...noMods},search:{code:'KeyF',...noMods}};
    const keyName=({code,alt,ctrl,shift,meta})=>[ctrl&&'Ctrl',alt&&'Alt',shift&&'Shift',meta&&'Win',code.replace(/^Key|^Digit/,'').replace('Arrow','')].filter(Boolean).join('+');
    const nameBack=()=>{
      const name=keyName(shortcuts.back);backKey.textContent=name;
      back.title=t('Back to where I was reading','Về chỗ đang đọc')+' ('+name+')';back.setAttribute('aria-label',back.title);
    };nameBack();
    function step(by){const to=Math.max(0,Math.min(last,current+by));if(to===current&&!past)return;go(to);stopNode(to).querySelector('h3')?.focus({preventScroll:true});}
    function searchText(){
      const browser=document.getElementById('source-browser');if(!browser||browser.hidden)return;
      menu(false);browser.open=true;bring(browser);document.getElementById('source-search').focus({preventScroll:true});
    }
    const actions={back:()=>{if(trail.length)comeBack();},next:()=>step(1),prev:()=>step(-1),search:searchText};
    document.addEventListener('keydown',event=>{
      // The right Alt key of many Windows keyboards is AltGr, which the browser reports as Ctrl+Alt: it counts as Alt here.
      const graph=Boolean(event.getModifierState?.('AltGraph')),alt=event.altKey||graph,ctrl=event.ctrlKey&&!graph;
      const name=Object.keys(shortcuts).find(item=>{const key=shortcuts[item];return event.code===key.code&&alt===key.alt&&ctrl===key.ctrl&&event.shiftKey===key.shift&&event.metaKey===key.meta;});
      if(!name||(name==='back'&&!trail.length)||root.classList.contains('editing')&&name!=='back')return;
      // A person who is typing keeps the key: undo, delete a word, and so on. Alt+Up and Alt+Down type nothing, so in a text box
      // (not a list, where Alt+Down opens it) they still move between the sections.
      const moves=alt&&!ctrl&&/^Arrow(Up|Down)$/.test(event.code)&&(name==='next'||name==='prev');
      if(event.target.closest?.(moves?'select, [contenteditable]:not([contenteditable=false])':'input, textarea, select, [contenteditable]:not([contenteditable=false])'))return;
      event.preventDefault();actions[name]();
    });
    addEventListener('message',event=>{
      if(event.source!==window.parent||window.parent===window)return;const data=event.data||{};
      if(data.type==='distill-page-act'&&actions[data.action]&&!(root.classList.contains('editing')&&data.action!=='back'))actions[data.action]();
      if(data.type==='distill-page-keys'&&data.keys){
        for(const name of Object.keys(shortcuts)){const key=data.keys[name];
          if(key&&typeof key.code==='string'&&['alt','ctrl','shift','meta'].every(item=>typeof key[item]==='boolean'))shortcuts[name]={code:key.code,alt:key.alt,ctrl:key.ctrl,shift:key.shift,meta:key.meta};}
        nameBack();
      }
    });
    // A person who scrolls back to the place by hand has no use for the button.
    let drift=0;
    addEventListener('scroll',()=>{clearTimeout(drift);drift=setTimeout(()=>{const top=trail[trail.length-1];if(top&&top.node.isConnected&&Math.abs(top.node.getBoundingClientRect().top-top.offset)<60){trail.pop();showBack();}},300);},{passive:true});
    addEventListener('scroll',()=>{if(hiddenFrame())return;if(locked!==null&&!settled){settleSoon(150);look();return;}locked=null;look();if(started)remember(current);},{passive:true});
    ['wheel','touchmove'].forEach(kind=>addEventListener(kind,event=>{if(locked!==null&&!nav.contains(event.target))locked=null;},{passive:true}));
    addEventListener('resize',look);

    // ---------- The thin bar and the keys ----------
    function menu(open){
      if(!narrow.matches&&open)return;const was=nav.classList.contains('open');nav.classList.toggle('open',open);bar.setAttribute('aria-expanded',String(open));
      if(open&&!was){look();mark(current,past);links[current].focus({preventScroll:true});}
    }
    document.addEventListener('keydown',event=>{if(event.key==='Escape'&&nav.classList.contains('open')){menu(false);bar.focus({preventScroll:true});}});
    document.addEventListener('click',event=>{if(nav.classList.contains('open')&&!nav.contains(event.target))menu(false);});
    nav.addEventListener('keydown',event=>{
      const step={ArrowDown:1,ArrowUp:-1}[event.key],focus=document.activeElement;if(!step||focus===bar||event.altKey||event.ctrlKey||event.metaKey||!way.contains(focus))return;event.preventDefault();
      const from=nodes.findIndex(node=>node.contains(focus)),to=Math.max(0,Math.min(last,(from<0?current:from)+step));go(to);links[to].focus({preventScroll:true});
    });

    // ---------- Coming back ----------
    // A saved file keeps the last stop in the browser that shows it. In the app the page is in a sandbox and can keep nothing, so
    // the app keeps it; the page speaks only after the app has answered it. The start of the document is no place to come back to.
    const key=`distill-stop-${source.content_hash||source.source_id||''}`;
    const tellApp=stop=>window.parent.postMessage({type:'distill-page-stop',stop},'*');
    let kept=0;
    function remember(index){if(index<1||index===kept)return;kept=index;try{localStorage.setItem(key,String(index));}catch{}if(appKeeps)tellApp(index);}
    function offer(index){
      if(!(Number.isInteger(index)&&index>0&&index<=last)||document.querySelector('.route-resume')||root.classList.contains('editing'))return;kept=index;
      const chip=button(t('Continue at ','Đọc tiếp ở ')+labelWords(doc.stops[index]),()=>{chip.remove();go(index);stopNode(index).querySelector('h3').focus({preventScroll:true});},'route-resume');
      document.querySelector('#overview h1').after(chip);
    }
    addEventListener('message',event=>{if(event.source!==window.parent||window.parent===window||event.data?.type!=='distill-page-last')return;appKeeps=true;if(kept)tellApp(kept);else offer(event.data.stop);});

    function start(){
      draw();started=true;
      // The figures whose ideas all belong to one stop. The editor has counted them by now.
      document.querySelectorAll('#visuals>.figure-section').forEach((section,at)=>{if(typeof doc.figures[at]==='number')keptParts(doc.figures[at]).figures.append(section);});
      document.getElementById('chapter-notes').addEventListener('click',event=>{const target=event.target.closest('[data-select-unit]');if(target&&units.has(target.dataset.selectUnit))selectUnit(target.dataset.selectUnit);});
      // The bar of the editor stands above the route and can take more than one line.
      const tools=document.querySelector('.edit-tools');if(tools)new ResizeObserver(()=>{root.style.setProperty('--route-top',`${tools.offsetHeight}px`);look();}).observe(tools);
      new ResizeObserver(look).observe(document.querySelector('.route-column'));look();
      let saved=0;try{saved=Number(localStorage.getItem(key));}catch{}offer(saved);
    }
    return {start,hold,leave};
  })();
  // After the page is drawn, and in the app after the editor has put its controls on it. The stops go above the other views.
  queueMicrotask(()=>{document.getElementById('view-nav').before(document.getElementById('chapter-notes'));route.start();});
