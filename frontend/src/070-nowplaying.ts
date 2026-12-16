/* ---------- Now Playing ---------- */
let panel=null,lines=[],lineAt=-1,textFor=null,peaks=null,waveFor=null,dragAt=null;
const openNow=(opts={})=>{if(!cur)return;$('#now').classList.remove('closed');if(opts.fullscreen){ setNowFullscreen(true); const root=document.documentElement; if(!document.fullscreenElement && root.requestFullscreen) root.requestFullscreen({navigationUI:'hide'}).catch(()=>{}); } loadWave();drawCoverViz(true);startCoverViz();};
const closeNow=()=>{leaveNowFullscreen(true);$('#now').classList.add('closed');};
let nowFS=false,userScrollingLyrics=false,lyricsScrollTimer=null;
function setNowFullscreen(on){
  nowFS=!!on;
  $('#now').classList.toggle('fs',nowFS);
  const b=$('#fsbtn'); if(b){b.setAttribute('aria-label', nowFS?'Exit fullscreen':'Fullscreen'); b.title=nowFS?'Exit fullscreen':'Fullscreen'; b.replaceChildren(icon(nowFS?'exitfull':'full')); }
  $('#close').replaceChildren(icon(nowFS?'down':'down'));
}
async function enterNowFullscreen(){
  if(!cur) return;
  if($('#now').classList.contains('closed')) openNow();
  setNowFullscreen(true);
  const root=document.documentElement;
  try{ if(!document.fullscreenElement && root.requestFullscreen) await root.requestFullscreen({navigationUI:'hide'}); }catch{}
}
async function leaveNowFullscreen(exitBrowser=true){
  setNowFullscreen(false);
  try{ if(exitBrowser && document.fullscreenElement && document.exitFullscreen) await document.exitFullscreen(); }catch{}
}
document.addEventListener('fullscreenchange',()=>{ if(!document.fullscreenElement) setNowFullscreen(false); });
function meta(){
  if(cur.kind==='song'){const s=song(),v=s?.versions.find(v=>v.id===cur.version);return s?{title:s.title,sub:s.artist,key:s.album||s.title,id:s.id,quality:[s.track_number>0?'Track '+s.track_number+(s.disc_number>1?', disc '+s.disc_number:''):'',v?label(v)+', '+where(v):''].filter(Boolean).join(' · ')}:null}
  if(cur.kind==='episode')return {title:cur.episode.title,sub:cur.show,key:cur.show,image:cur.episode.image||feedOf(cur.episode)?.image||'',quality:cur.episode.remote?'From another server':cur.episode.video?'Video podcast':'Podcast'};
  return {title:cur.station.name,sub:cur.station.detail||'Radio',key:cur.station.name,image:cur.station.logo||'',quality:cur.station.url.startsWith('/ambient/')?'Repeats until you stop it':'Live'};
}
function showNow(){
  const m=cur&&meta();if(!m){stop();return}
  $('#title').textContent=m.title;$('#artist').textContent=m.sub;$('#quality').textContent=m.quality+(M===speaker?', on '+speaker.name:'');
  const xf=$('#xfBadge'); if(xf){ if(xfState.active){ const d=xfState.active.decision||{}; xf.textContent=`Crossfading • ${d.type||'blend'}`; } else if(xfState.last && Date.now()-(xfState.last.at||0)<15000){ const d=xfState.last.decision||{}; xf.textContent=d.type&&d.type!=='none'&&d.type!=='gapless'?`Last: ${d.type}`:''; } else xf.textContent=''; }
  const picKey=m.key+m.id+(m.image||'');
  if($('#pic').dataset.key!==picKey){
    $('#pic').dataset.key=picKey;$('#pic').replaceChildren(m.image?cover(m.key,m.image):art(m.key,m.id));
    const a=$('#pic .art'); if(a&&motionOn()){a.animate([{opacity:.2,transform:'scale(.94)'},{opacity:1,transform:'scale(1)'}],{duration:420,easing:'cubic-bezier(.2,.8,.2,1)'});}
  }
  colour(m.key,m.id,m.image);
  const video=!!M.classList?.contains?.('picture');
  $('#now').classList.toggle('wave',cur.kind==='song'&&M!==plain&&!video&&look().on);
  $('#now').classList.toggle('video',video);
  const vizOn=coverVizOn()&&!video;
  $('#now').classList.toggle('viz',vizOn);
  if(!vizOn) $('#now').classList.remove('show-art');
  const showArt=!vizOn || $('#now').classList.contains('show-art');
  const label=cur.kind!=='song'||M===plain ? 'The visualiser comes back when music plays' : !coverVizOn()||video ? 'Choose a cover visualiser in Settings > Now Playing' : (showArt?'Show visualiser':'Show album art');
  $('#pic').setAttribute('aria-label',label);
  $('#pic').setAttribute('aria-pressed',vizOn && !showArt);
  $('#viz').setAttribute('aria-label',label);
  $('#seek').hidden=cur.kind==='radio';
  if(cur.kind==='radio')panel=null;
  if(cur.kind==='episode'&&!cur.info){const id=cur.episode.id;ensureInfo(cur.episode)?.then(d=>{if(d&&cur?.kind==='episode'&&cur.episode.id===id){cur.info=d;drawControls();if(panel==='text')loadText()}})}
  drawControls();drawMini();loadText();loadWave();drawCoverViz(true); startCoverViz();
  if('mediaSession' in navigator){navigator.mediaSession.metadata=new MediaMetadata({title:m.title,artist:m.sub,artwork:m.id?[{src:U('/art/'+m.id)}]:m.image?[{src:m.image}]:[]})}
}
if('mediaSession' in navigator)for(const [a,f] of [['play',toggle],['pause',toggle],['previoustrack',()=>skip(-1)],['nexttrack',()=>skip(1)]])navigator.mediaSession.setActionHandler(a,f);
function setPanel(p){panel=panel===p?null:p;P.panel=panel;pref();drawControls();loadText()}
function drawControls(){
  $('#now').classList.toggle('playing',!M.paused);
  if(!cur)return;
  const music=cur.kind==='song',s=song(),playIcon=M.paused?'play':'pause';
  const big=morphPlay('big',ib(playIcon,M.paused?'Play':'Pause',toggle,undefined,true),M.paused);big.classList.add('big');document.documentElement.classList.toggle('is-paused',M.paused);
  const shuffle=ib('shuffle','Shuffle',()=>{P.shuffle=!P.shuffle;pref();if(P.shuffle)shuffleFrom(cur.id);else{queue=order.slice();index=queue.indexOf(cur.id)}drawControls();loadText()},!!P.shuffle);
  const rep=ib('repeat','Repeat: '+({all:'all',one:'one'}[P.repeat]||'off'),()=>{P.repeat=P.repeat==='all'?'one':P.repeat==='one'?null:'all';pref();drawControls()},!!P.repeat);
  if(P.repeat==='one')rep.append(el('small',{textContent:'1',style:'position:absolute;font-size:9px'}));
  shuffle.classList.add('more');rep.classList.add('more');
  $('#transport').replaceChildren(...(music?[shuffle,ib('prev','Previous',()=>skip(-1),undefined,true),big,ib('next','Next',()=>skip(1),undefined,true),rep]
    :cur.kind==='episode'?[btn('−30 s',()=>skip(-1)),big,btn('+30 s',()=>skip(1))]:[big]));
  const away=M===speaker;
  const range=el('input',{type:'range',min:0,max:1,step:.01,value:away?speaker.level??.5:P.volume??1,
    oninput(){if(away)return;P.volume=+this.value; if(!xfState.active) applyOutputVolume(); pref()},onchange(){if(away){speaker.level=+this.value;speaker.control('volume',speaker.level)}}});range.setAttribute('aria-label','Volume');
  $('#vol').replaceChildren(icon('volume'),range);$('#vol').hidden=!canFade&&!away;
  const extras=[];
  if(music&&s){
    const fadeOn=XF.mode()!=='off';
    const fade=ib('fade',canFade?'Crossfade':'Crossfade is not available in this browser',()=>{
      const wasOn=XF.mode()!=='off';
      if(wasOn){ P.fade=false; }
      else { P.fade=true; if(P.xfMode!=='simple'&&P.xfMode!=='smart') P.xfMode='smart'; }
      xfState.planned=null;
      if(xfState.planTimer){ clearTimeout(xfState.planTimer); xfState.planTimer=null; }
      pref(); drawControls(); scheduleCrossfadeSoon();
      toast(wasOn?'Crossfade off':'Crossfade on');
    },fadeOn);
    fade.disabled=!canFade;fade.classList.add('more');
    extras.push(s.remote?ib('heart','Save to From other servers',()=>{toggleSave(s);drawControls()},isSaved(s),isSaved(s)):ib('heart','Favourite',()=>act('favourite',{id:s.id,value:!s.favourite}),!!s.favourite,!!s.favourite),
      ib('lyrics','Lyrics',()=>setPanel('text'),panel==='text'),ib('queue','Playlist',()=>setPanel('queue'),panel==='queue'));
  }
  if(cur.kind==='episode'){
    extras.push(btn((cur.speed||1)+'×',()=>{cur.speed={1:1.25,1.25:1.5}[cur.speed||1]||1;M.playbackRate=cur.speed;drawControls()}),
      ib('lyrics','Transcript',()=>setPanel('text'),panel==='text'),
      cur.info?.chapters?.length?ib('chapters','Chapters',chapterSheet):null,
      ib('info','Episode details',()=>episodeSheet(cur.episode,cur.show)));
  }
  extras.push(ib('speaker',away?'Playing on '+speaker.name+'. View available players':'View available players',chooseOutput,away));
  extras.push(ib('moon','Sleep timer',sleepMenu,!!sleep),(()=>{const b=ib('stop','Stop',stop,undefined,true);b.classList.add('more');return b})());
  $('#extras').replaceChildren(...extras);
  $('#dots').hidden=!music;
}
function parseLrc(text){
  const out=[];
  for(const row of text.split('\n')){
    const stamps=[...row.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)];const words=row.replace(/\[[^\]]*\]/g,'').trim();
    for(const t of stamps)out.push({t:+t[1]*60+ +t[2],text:words||'♪'});
  }
  return out.sort((a,b)=>a.t-b.t);
}
function parseCues(text){
  const out=[];
  for(const block of text.replace(/\r/g,'').split('\n\n')){
    const rows=block.split('\n'),i=rows.findIndex(r=>r.includes('-->'));if(i<0)continue;
    const t=rows[i].split('-->')[0].trim().split(':').reduce((a,x)=>a*60+parseFloat(x.replace(',','.')),0);
    let words=rows.slice(i+1).join(' '),who='';const v=words.match(/<v[^ >]* ([^>]+)>/);if(v)who=v[1]+': ';
    words=words.replace(/<[^>]*>/g,'').trim();if(words)out.push({t,text:who+words});
  }
  return out;
}
let textData=null;
let lyricScrollRAF=0;
function lyricEaseScroll(box,to,force=false){
  if(!box) return;
  if(lyricScrollRAF){ cancelAnimationFrame(lyricScrollRAF); lyricScrollRAF=0; }
  const maxTop=Math.max(0, box.scrollHeight - box.clientHeight);
  to=Math.max(0, Math.min(maxTop, to));
  const lyricMotion=document.documentElement.dataset.lyricsMotion;
  if(!motionOn()||lyricMotion==='off'){ box.scrollTop=to; return; }
  const from=box.scrollTop, dist=to-from;
  if(Math.abs(dist)<2){ box.scrollTop=to; return; }
  const dur=Math.min(lyricMotion==='gentle'?820:560, Math.max(lyricMotion==='gentle'?380:260, Math.abs(dist)*0.42));
  const start=performance.now();
  const ease=t=>1-Math.pow(1-t,4);
  const step=now=>{
    if(!force && userScrollingLyrics){ lyricScrollRAF=0; return; }
    const k=Math.min(1,(now-start)/dur);
    box.scrollTop=from+dist*ease(k);
    if(k<1) lyricScrollRAF=requestAnimationFrame(step);
    else lyricScrollRAF=0;
  };
  lyricScrollRAF=requestAnimationFrame(step);
}
function centerLyricPadding(box){
  if(!box)return;
  if(panel!=='text'){box.style.paddingBlock='';return}
  const first=box.querySelector('.say');
  const half=Math.max(0,(box.clientHeight-(first?.getBoundingClientRect().height||48))/2);
  box.style.paddingBlock=`${half}px`;
}
function lyricScrollTarget(box,line){
  if(!box||!line)return 0;
  const boxRect=box.getBoundingClientRect(),lineRect=line.getBoundingClientRect();
  return Math.max(0,Math.min(box.scrollHeight-box.clientHeight,
    box.scrollTop+lineRect.top-boxRect.top-box.clientHeight*.42+lineRect.height/2));
}
function followCurrentLyric(force=false){
  const box=$('#lines'),line=box?.children?.[lineAt];
  if(line&&line.classList.contains('say'))lyricEaseScroll(box,lyricScrollTarget(box,line),force);
}
function pauseLyricFollow(){
  if(panel!=='text')return;
  userScrollingLyrics=true;
  $('#lines').classList.add('user-scroll');
  if(lyricScrollRAF){cancelAnimationFrame(lyricScrollRAF);lyricScrollRAF=0}
  clearTimeout(lyricsScrollTimer);
  lyricsScrollTimer=setTimeout(()=>{
    userScrollingLyrics=false;
    $('#lines').classList.remove('user-scroll');
    followCurrentLyric();
  },4500);
}
function resumeLyricFollow(){
  clearTimeout(lyricsScrollTimer);
  userScrollingLyrics=false;
  $('#lines').classList.remove('user-scroll');
  followCurrentLyric(true);
}
function renderLyricLines(){
  const box=$('#lines');
  const kids=lines.map((l,idx)=>{
    const words = Array.isArray(l.words) && l.words.length ? l.words : null;
    const btn=el('button',{type:'button',className:'say lyric-enter',style:`animation-delay:${Math.min(idx*18,220)}ms`,
      onclick:()=>{if(party){partySeek(l.t);return}seekTo(l.t);M.play();resumeLyricFollow();}
    });
    if(words){
      words.forEach((w,wi)=>{
        const span=el('span',{className:'w',textContent:(wi?' ':'')+ (w.text||w)});
        span.dataset.t = String(w.t ?? '');
        btn.append(span);
      });
    } else if(cur?.kind==='episode'){
      const same=idx>0&&lines[idx-1].who===l.who;
      if(l.who&&!same)btn.append(el('span',{className:'who',textContent:l.who}));
      btn.append(el('span',{className:'txt',textContent:l.text}));
    } else {
      btn.textContent=l.text;
    }
    return btn;
  });
  box.replaceChildren(...kids);
  paintRoman();drawLyricBar();
  box.scrollTop=0;
  centerLyricPadding(box);
  const animate=motionOn()&&document.documentElement.dataset.lyricsMotion!=='off';
  box.animate?.([{opacity:.25,transform:'translateY(8px)'},{opacity:1,transform:'translateY(0)'}],{duration:animate?260:1,easing:'ease-out'});
}
function updateLyricClasses(active){
  const box=$('#lines'); if(!box) return;
  [...box.children].forEach((n,i)=>{
    if(n.id==='jumpNowBtn') return;
    n.classList.toggle('on', i===active);
    const d=Math.abs(i-active);
    n.classList.toggle('past', active>=0 && i<active && d>1);
    n.classList.toggle('near', active>=0 && d===1);
    n.classList.toggle('far', active>=0 && d>2);
    if(Array.isArray(lines[i]?.words) && lines[i].words.length){
      const t=M.currentTime;
      n.querySelectorAll('.w').forEach((w,wi)=>{
        const wt=+(lines[i].words[wi]?.t ?? lines[i].t);
        const next=lines[i].words[wi+1]?.t ?? lines[i+1]?.t ?? (wt+99);
        w.classList.toggle('lit', t+0.05>=wt && t<next+0.05);
      });
    }
  });
}
async function loadText(){
  $('#now').classList.toggle('panel',!!panel);
  $('#now').classList.toggle('lyrics-view',panel==='text'&&cur?.kind==='song');
  $('#now').classList.toggle('queue-view',panel==='queue');
  $('#side2').hidden=!panel;
  const box=$('#lines');box.className=cur?.kind==='episode'?'talk':'';
  box.onscroll=null;
  $('#side2').querySelectorAll('.q-glass,.tbar,.lbar').forEach(x=>x.remove());
  if(!panel||!cur)return;
  if(panel==='queue'){
    lines=[];textFor=null;box.style.paddingBlock='';
    const at=Math.max(0,index);
    const toSongs=ids=>ids.map(id=>byId.get(id)).filter(Boolean);
    const hist=toSongs(queue.slice(0,at));
    const rest=toSongs(queue.slice(at));
    let xf=null;
    if(xfState.last?.decision){ xf=pill('Transition info',()=>{ const p=xfState.last,d=p.decision||{}; sheet('Last transition', el('p',{className:'dim',textContent:(p.from?`${p.from.title} → ${p.to?.title||''}`:'Transition')}), el('p',{className:'dim',textContent:`${d.type||'none'} • ${(d.len?d.len.toFixed(1)+'s':'no fade')} • ${d.reason||''}`})); }); }
    const section=(title,items,name,actions=[])=>{
      const head=el('div',{className:'q-head'},el('h2',{textContent:title}),
        el('div',{className:'q-actions'},...actions.filter(Boolean)));
      return el('section',{className:'q-section'},head,
        items.length?endless(name,items,s=>songRow(s,null,{queue:true})):el('p',{className:'dim',textContent:'Nothing here yet.',style:'margin:4px 10px'}));
    };
    const histActions=hist.length?[el('button',{type:'button',className:'q-clear',textContent:'Clear',onclick:clearQueueHistory})]:[];
    const nextActions=[xf,rest.length>1?el('button',{type:'button',className:'q-clear',textContent:'Clear',onclick:clearQueueUpcoming}):null];
    const fadeOn=XF.mode()!=='off';
    const mode=(name,label,on,fn)=>{const b=el('button',{type:'button',className:'q-mode'+(on?' on':''),onclick:fn},icon(name),label);b.setAttribute('aria-pressed',!!on);return b};
    const glass=el('div',{className:'q-glass'},
      mode('infinity','Autoplay',!!P.autoplay,()=>{P.autoplay=!P.autoplay;pref();toast(P.autoplay?'Autoplay is on. Music keeps playing when the queue ends.':'Autoplay is off');loadText()}),
      mode('fade','Crossfade',fadeOn&&canFade,()=>{if(!canFade){toast('Crossfade is not available in this browser');return}if(fadeOn)P.fade=false;else{P.fade=true;if(P.xfMode!=='simple'&&P.xfMode!=='smart')P.xfMode='smart'}xfState.planned=null;pref();drawControls();scheduleCrossfadeSoon();loadText()}));
    const modes=el('div',{className:'q-modes','aria-hidden':'true'});
    $('#side2').append(glass);
    const place=()=>{const r=$('#side2'),l=box;const cs=getComputedStyle(l),pl=parseFloat(cs.paddingLeft)||0,pr=parseFloat(cs.paddingRight)||0;glass.style.top=l.offsetTop+'px';glass.style.left=(l.offsetLeft+pl)+'px';glass.style.width=(l.clientWidth-pl-pr)+'px'};
    place();requestAnimationFrame(place);
    box._ro?.disconnect();box._ro=new ResizeObserver(()=>{if(glass.isConnected)place()});box._ro.observe(box);
    box.replaceChildren(modes,...(hist.length?[section('History',hist,'queueHist',histActions)]:[]),section('Playing next',rest,'queueNext',nextActions));
    const stick=()=>{box.classList.toggle('scrolled',box.scrollTop>4);const top=box.getBoundingClientRect().top;box.querySelectorAll('.q-head').forEach(h=>h.classList.toggle('stuck',box.scrollTop>2&&h.getBoundingClientRect().top<=top+(parseFloat(getComputedStyle(h).top)||0)+1.5))};
    box.onscroll=stick;stick();return;
  }
  const episodeId=cur.kind==='episode'?Number(cur.episode?.id):0;
  const key=cur.kind==='song'?'s'+cur.id:episodeId?'e'+episodeId:'e'+cur.episode?.url;
  if(textFor!==key){
    textFor=key;textData=null;lines=[];lineAt=-1;endLearn();$('#side2').querySelectorAll('.lbar').forEach(x=>x.remove());userScrollingLyrics=false;clearTimeout(lyricsScrollTimer);box.classList.remove('user-scroll');
    box.replaceChildren(el('p',{className:'dim lyric-enter',textContent:'Looking…'}));
    const d=cur.kind==='song'?(song()?.remote?await remoteLyrics(song()):await api('lyrics/'+cur.id)):episodeId?await api('transcript/'+episodeId):{};
    if(textFor!==key)return;textData=d||{};
  }
  if(!textData)return;
  const raw=textData.text||'';
  lines=cur.kind==='song'?parseLrc(textData.synced||''):(textData.cues||[]).map(c=>({t:c.t,text:c.text,who:c.who||''}));lineAt=-1;
  if(lines.length) { renderLyricLines(); }
  else{
    const plain=textData.plain||raw;
    const node = plain?el('pre',{className:'lyric-enter',textContent:plain}):el('p',{className:'dim lyric-enter',textContent:cur.kind==='episode'?'This episode has no transcript.':
      'No lyrics found. Put an .lrc file next to the song'+(has('LRCLIB')?'.':', or ask an admin to add the LRCLIB provider.')});
    box.replaceChildren(node);
  }
  if(cur.kind==='episode')drawTalkBar();
  tick();
}
function drawTalkBar(){
  const side=$('#side2'),box=$('#lines');
  side.querySelectorAll('.tbar').forEach(x=>x.remove());
  const q=field('Search transcript',{type:'search',maxLength:80,className:'field tsearch'});
  const count=el('small',{className:'dim tcount',textContent:''});
  let hits=[],at=-1;
  const paint=(b,l,term)=>{
    const t=b.querySelector('.txt');if(!t)return;
    const low=l.text.toLowerCase();
    if(!term||!low.includes(term)){t.textContent=l.text;return}
    const out=[];let i=0,j;
    while((j=low.indexOf(term,i))>=0){out.push(l.text.slice(i,j),el('mark',{textContent:l.text.slice(j,j+term.length)}));i=j+term.length}
    out.push(l.text.slice(i));t.replaceChildren(...out);
  };
  const go=n=>{
    if(!hits.length)return;
    at=(n+hits.length)%hits.length;
    [...box.children].forEach((b,i)=>b.classList.toggle('hit-on',i===hits[at]));
    count.textContent=(at+1)+' of '+hits.length;
    userScrollingLyrics=true;clearTimeout(lyricsScrollTimer);box.classList.add('user-scroll');
    lyricEaseScroll(box,lyricScrollTarget(box,box.children[hits[at]]),true);
  };
  const run=()=>{
    const term=q.value.trim().toLowerCase();
    hits=[];at=-1;
    lines.forEach((l,i)=>{const b=box.children[i];if(!b)return;const hit=term.length>1&&l.text.toLowerCase().includes(term);if(hit)hits.push(i);b.classList.toggle('hit',hit);b.classList.remove('hit-on');paint(b,l,term.length>1?term:'')});
    count.textContent=term.length>1&&!hits.length?'No matches':'';
    if(hits.length){const now=Math.max(0,hits.findIndex(i=>i>=lineAt));go(now)}
    else if(!term)resumeLyricFollow();
  };
  q.oninput=run;
  q.onkeydown=ev=>{if(ev.key==='Enter'){ev.preventDefault();go(at+(ev.shiftKey?-1:1))}};
  const chapters=cur.info?.chapters?.length?pill('Chapters',chapterSheet):null;
  const bar=el('div',{className:'tbar'},lines.length?el('div',{className:'row1'},q,count,ib('above','Previous match',()=>go(at-1)),ib('below','Next match',()=>go(at+1))):null,el('div',{className:'row2'},chapters,el('div',{className:'tchap dim'}),(()=>{const f=pill('Follow',resumeLyricFollow);f.classList.add('follow');return f})()));
  side.insertBefore(bar,box);
  chapterTick(playhead());
}
function syncLyrics(t,jump){
  if(!lines.length||panel!=='text')return;
  let i=-1;while(i+1<lines.length&&lines[i+1].t<=t+.2)i++;
  if(i!==lineAt||jump){
    lineAt=i; updateLyricClasses(i);
    const box=$('#lines'); const e=box?.children[i];
    if(e && (jump||!userScrollingLyrics)){
      const target=lyricScrollTarget(box,e);
      if(jump){ if(lyricScrollRAF){cancelAnimationFrame(lyricScrollRAF);lyricScrollRAF=0} box.scrollTop=target }
      else if(Math.abs(box.scrollTop-target)>18)lyricEaseScroll(box,target);
    }
  } else if(Array.isArray(lines[i]?.words)) updateLyricClasses(i);
}
let lyricRAF=0;
function lyricLoop(){
  lyricRAF=0;
  if(panel!=='text'||M.paused||!lines.length)return;
  syncLyrics(M.currentTime);
  lyricRAF=requestAnimationFrame(lyricLoop);
}
let pendingSeek=null,pendingSeekAt=0;
function playhead(){
  if(pendingSeek!=null){
    if(Date.now()-pendingSeekAt>2500||(!M.seeking&&Math.abs(M.currentTime-pendingSeek)<.75))pendingSeek=null;
    else return pendingSeek;
  }
  return M.currentTime;
}
function seekTo(t){
  if(!isFinite(M.duration))return;
  t=Math.max(0,Math.min(M.duration,t));
  pendingSeek=t;pendingSeekAt=Date.now();
  try{M.currentTime=t}catch{}
  lineAt=-1;tick(true);
}
function tick(jump){
  const d=M.duration,t=playhead(),k=isFinite(d)&&d?t/d:0;
  if(!scrubbing){$('#range').value=k*1000;$('#at').textContent=time(t);$('#len').textContent=time(d);drawWave()}
  const bar=$('#mini .line i');if(bar)bar.style.width=k*100+'%';
  syncLyrics(t,jump===true);
  learnTick(t);
  chapterTick(t);
  if(panel==='text'&&!M.paused&&!lyricRAF)lyricRAF=requestAnimationFrame(lyricLoop);
}
let scrubbing=false,lastTick=0;
function chapterTick(t){
  const label=document.querySelector('#side2 .tchap');if(!label)return;
  const c=chapterAt(cur?.info?.chapters,t),text=c?c.title:'';
  if(label.textContent!==text)label.textContent=text;
}
$('#range').oninput=function(){if(party){if(isFinite(M.duration))partySeek(this.value/1000*M.duration);return}if(isFinite(M.duration)){seekTo(this.value/1000*M.duration);syncLyrics(playhead(),true)}};
const BARS={fine:[2,1],medium:[3,2],bold:[5,3]},HEIGHT={short:52,normal:76,tall:108};
const look=()=>{const o={on:matchMedia('(max-width:760px)').matches,bars:'fine',height:'normal',colour:'accent',reflect:true,scroll:true,mode:'bars',...P.wave}; if(o.mode==='simple') o.on=false; if(!o.on) o.mode='simple'; if(o.on&&o.mode==='simple') o.mode='bars'; return o};
const step=()=>BARS[look().bars][0]+BARS[look().bars][1];
const barCount=()=>Math.round(Math.min(1500,Math.max(240,(isFinite(M.duration)?M.duration:60)*6)));
const position=()=>dragAt??(isFinite(M.duration)&&M.duration?playhead()/M.duration:0);
const span=()=>look().scroll?barCount()*step():$('#wave').clientWidth;
let artHue=14;
function paintWave(c,done,shape,count){
  const o=look(),w=c.clientWidth,h=HEIGHT[o.height];if(!w)return;
  c.style.height=h+'px';
  const ratio=devicePixelRatio||1;
  if(c.width!==Math.round(w*ratio)||c.height!==Math.round(h*ratio)){c.width=Math.round(w*ratio);c.height=Math.round(h*ratio)}
  const g=c.getContext('2d'),[bar,gap]=BARS[o.bars],pitch=bar+gap,base=o.reflect?h*.68:h-1;
  const rest=getComputedStyle(c).color,dark=document.documentElement.dataset.theme==='dark';
  const played={accent:getComputedStyle(document.documentElement).getPropertyValue('--accent'),art:`hsl(${artHue} 80% ${dark?65:45}%)`,plain:rest}[o.colour];
  const n=o.scroll?count:Math.floor(w/pitch),at=done*n,left=o.scroll?w/2-at*pitch:0;
  g.setTransform(ratio,0,0,ratio,0,0);g.clearRect(0,0,w,h);
  const val=i=>{let p=.16;if(shape){const from=Math.floor(i/n*shape.length),to=Math.max(from+1,Math.floor((i+1)/n*shape.length));let sum=0;for(let j=from;j<to;j++)sum+=shape[j];p=sum/(to-from)/99} return p;};
  const mode=o.mode||'bars';
  if(mode==='line'){
    const mid=(o.reflect?base:h-2)/2;
    g.lineWidth=Math.max(1.5,bar*.75); g.lineJoin='round'; g.lineCap='round';
    for(let i=Math.max(0,Math.floor(-left/pitch));i<Math.min(n,Math.ceil((w-left)/pitch));i++){
      const p=val(i),p2=val(i+1),x=left+i*pitch+bar/2,x2=left+(i+1)*pitch+bar/2,past=i<at;
      const y=mid-p*(mid-3), y2=mid-p2*(mid-3);
      g.strokeStyle=past?played:rest; g.globalAlpha=past?1:(o.colour==='plain'?.35:.6);
      g.beginPath(); g.moveTo(x,y); g.lineTo(x2,y2); g.stroke();
      if(o.reflect){ g.globalAlpha=past?.35:.18; g.beginPath(); g.moveTo(x,mid+(mid-y)); g.lineTo(x2,mid+(mid-y2)); g.stroke(); }
    }
  } else if(mode==='dots'){
    const mid=(o.reflect?base:h-2)/2, r=Math.max(1.5,bar*0.55);
    for(let i=Math.max(0,Math.floor(-left/pitch));i<Math.min(n,Math.ceil((w-left)/pitch));i++){
      const p=val(i),x=left+i*pitch+bar/2,up=Math.max(2,p*(mid-4)),past=i<at;
      g.fillStyle=past?played:rest; g.globalAlpha=past?1:(o.colour==='plain'?.35:.55);
      g.beginPath(); g.arc(x,mid-up,r,0,Math.PI*2); g.fill();
      if(o.reflect){ g.globalAlpha=past?.35:.18; g.beginPath(); g.arc(x,mid+up,r,0,Math.PI*2); g.fill(); }
    }
  } else {
    const mirror=mode==='mirror', mid=mirror?((o.reflect?base:h-2)/2):base;
    for(let i=Math.max(0,Math.floor(-left/pitch));i<Math.min(n,Math.ceil((w-left)/pitch));i++){
      const p=val(i),x=left+i*pitch,up=Math.max(2,p*((mirror?mid:base)-2)),past=i<at;
      g.fillStyle=past?played:rest; g.globalAlpha=past?1:o.colour==='plain'?.3:.55;
      if(mirror){
        g.fillRect(x,mid-up,bar,up); g.fillRect(x,mid,bar,up);
        if(o.reflect){ g.globalAlpha=past?.16:.08; g.fillRect(x,mid+up,bar,Math.max(1,up*.25)); }
      } else {
        g.fillRect(x,base-up,bar,up);
        if(o.reflect){g.globalAlpha=past?.45:.2;g.fillRect(x,base+1,bar,up*.42)}
      }
    }
  }
  g.globalAlpha=1;
  if(o.scroll){g.fillStyle=rest;g.fillRect(w/2-.5,0,1,h)}
}
const drawWave=()=>paintWave($('#wave'),position(),peaks,barCount());
const SAMPLE=Array.from({length:600},(_,i)=>Math.round(8+88*Math.abs(Math.sin(i/9)*Math.sin(i/47))*(.65+.35*Math.abs(Math.sin(i*1.7)))));
function stored(key){try{const v=localStorage.getItem('wave2:'+key);return v?v.split(',').map(Number):null}catch{return null}}
async function loadWave(){
  const key=cur?.kind==='song'?cur.version:'';
  if(waveFor!==key){waveFor=key;peaks=key?stored(key):null}
  drawWave();
  if(!key||peaks||$('#now').classList.contains('closed')||!look().on)return;
  const v=song()?.versions.find(v=>v.id===key);if(!v||isVideo(v)||(v.path||'').startsWith('http'))return;
  try{
    const url=v.src||'/audio/'+key;
    const head=await fetch(url,{headers:{Range:'bytes=0-0'}});
    if(+(head.headers.get('Content-Range')||'/0').split('/')[1]>60e6)return;
    const ctx=new (window.OfflineAudioContext||window.webkitOfflineAudioContext)(1,1,22050);
    const audio=await ctx.decodeAudioData(await (await fetch(url)).arrayBuffer());
    const data=audio.getChannelData(0),n=Math.round(Math.min(1500,Math.max(240,audio.duration*6))),step=data.length/n;
    const raw=Array.from({length:n},(_,i)=>{let sum=0,count=0;for(let j=Math.floor(i*step);j<(i+1)*step;j+=4,count++)sum+=data[j]*data[j];return Math.sqrt(sum/(count||1))});
    const top=raw.reduce((a,b)=>Math.max(a,b),0)||1;
    const shape=raw.map(p=>Math.round(Math.pow(p/top,1.6)*99));
    try{localStorage.setItem('wave2:'+key,shape.join(','))}catch{}
    if(waveFor===key){peaks=shape;drawWave()}
  }catch{}
}
(function glide(){
  if((!M.paused||pendingSeek!=null)&&!scrubbing&&!$('#now').classList.contains('closed'))drawWave();
  requestAnimationFrame(glide);
})();
let grab=null;
$('#wave').onpointerdown=e=>{
  if(!isFinite(M.duration))return;
  scrubbing=true;grab={x:e.clientX,from:position(),moved:false};dragAt=grab.from;lastTick=Math.floor(dragAt*barCount()/4);
  try{$('#wave').setPointerCapture(e.pointerId)}catch{}
};
$('#wave').onpointermove=e=>{
  if(!scrubbing)return;
  const dx=e.clientX-grab.x;if(Math.abs(dx)>3)grab.moved=true;
  dragAt=Math.min(1,Math.max(0,grab.from-(look().scroll?dx:-dx)/span()));
  const t=Math.floor(dragAt*barCount()/4);if(t!==lastTick){lastTick=t;navigator.vibrate?.(5)}
  $('#at').textContent=time(dragAt*M.duration);drawWave();
  if(isFinite(M.duration))syncLyrics(dragAt*M.duration,true);
};
$('#wave').onpointerup=e=>{
  if(!scrubbing)return;
  const r=$('#wave').getBoundingClientRect(),x=e.clientX-r.left;
  if(!grab.moved)dragAt=Math.min(1,Math.max(0,look().scroll?grab.from+(x-r.width/2)/span():x/r.width));
  const to=dragAt*M.duration;
  if(party){partySeek(to);scrubbing=false;dragAt=null;drawWave()}else{scrubbing=false;dragAt=null;seekTo(to)}
};
$('#wave').onpointercancel=()=>{scrubbing=false;dragAt=null;drawWave()};

let vizPeak=0.6,vizRAF=0,vizPhase=0,vizLast=0,vizSmooth=0,vizBars=[],vizCaps=[],vizLevel=0;
let vizPalNow=null,vizPalTo=null,vizPalT=1;
const VIZ_BARS=96;
const coverVizMode=()=>({ring:'radial',bars:'spectrum',orbit:'radial',glow:'bloom'}[P.coverViz]||P.coverViz||'off');
const coverVizOn=()=>coverVizMode()!=='off' && !!cur && cur.kind==='song' && M!==plain && !M.classList?.contains?.('picture');
function vizCssColor(v,a=1){
  if(Array.isArray(v)) return `rgba(${v[0]},${v[1]},${v[2]},${a})`;
  return v||`rgba(212,175,104,${a})`;
}
function vizPaletteTarget(){
  const cols=(artColors&&artColors.length?artColors:[`hsl(${artHue} 72% 58%)`,`hsl(${(artHue+38)%360} 72% 52%)`,`hsl(${(artHue+210)%360} 65% 56%)`]).slice(0,3);
  return {a:cols[0],b:cols[1]||cols[0],c:cols[2]||cols[1]||cols[0]};
}
function syncVizPalette(force){
  const to=vizPaletteTarget();
  if(force||!vizPalNow){ vizPalNow=to; vizPalTo=null; vizPalT=1; return; }
  const same=JSON.stringify(to)===JSON.stringify(vizPalTo||vizPalNow);
  if(same) return;
  vizPalTo=to; vizPalT=0;
}
function vizPalette(){
  if(vizPalTo){
    const t=Math.min(1,vizPalT);
    return {a:vizPalTo.a,b:vizPalTo.b,c:vizPalTo.c,_from:vizPalNow,_t:t};
  }
  return vizPalNow||vizPaletteTarget();
}
function sampleVizLevel(bars){
  if(bars && bars.length){ let sum=0; for(const v of bars) sum+=v; return sum/bars.length; }
  if(!M.paused && peaks && peaks.length && isFinite(M.duration) && M.duration){
    const i=Math.min(peaks.length-1,Math.max(0,Math.floor((M.currentTime/M.duration)*peaks.length)));
    const a=peaks[Math.max(0,i-2)]||0,b=peaks[i]||0,c=peaks[Math.min(peaks.length-1,i+2)]||0;
    return ((a+b*2+c)/4)/99;
  }
  return 0;
}
function sampleVizBars(audio,n=VIZ_BARS){
  const out=new Array(n).fill(0);
  if(audio && audio.freq && audio.freq.length){
    const bins=audio.freq.length;
    const lo=0.012, hi=0.9;
    const at=x=>{const f=Math.min(bins-1,Math.max(0,x)),i=Math.floor(f),j=Math.min(bins-1,i+1);return audio.freq[i]+(audio.freq[j]-audio.freq[i])*(f-i)};
    let top=0;
    for(let i=0;i<n;i++){
      const a=lo + Math.pow(i/n,1.6)*(hi-lo);
      const b=lo + Math.pow((i+1)/n,1.6)*(hi-lo);
      const s0=a*bins, s1=Math.max(s0+1,b*bins);
      let v;
      if(s1-s0<=1.5) v=at((s0+s1)/2);
      else{let sum=0,c=0;for(let j=Math.floor(s0);j<Math.ceil(s1)&&j<bins;j++){sum+=audio.freq[j];c++}v=sum/(c||1)}
      const raw=v/255;
      const tilt=0.6 + Math.pow(i/(n-1),0.75)*0.9;
      out[i]=raw*tilt; if(out[i]>top)top=out[i];
    }
    vizPeak=top>vizPeak?top:vizPeak*0.995+top*0.005;
    const gain=1/Math.max(0.45,vizPeak);
    for(let i=0;i<n;i++)out[i]=Math.min(1,Math.pow(out[i]*gain,1.15));
    return out;
  }
  if(!M.paused && peaks && peaks.length && isFinite(M.duration) && M.duration){
    const at=Math.floor((M.currentTime/M.duration)*peaks.length);
    for(let i=0;i<n;i++){
      const idx=Math.min(peaks.length-1, Math.max(0, at - Math.floor((n-i)*0.35)));
      out[i]=(peaks[idx]||0)/99;
    }
  }
  return out;
}
function drawCoverViz(force){
  const c=$('#viz'); if(!c) return;
  const on=coverVizOn();
  const now=$('#now');
  if(now) now.classList.toggle('viz',on && !now.classList.contains('video'));
  const g0=c.getContext('2d'); if(!g0) return;
  if(!on){ g0.clearRect(0,0,c.width||0,c.height||0); vizLevel*=0.85; vizBars=[]; vizCaps=[]; if(vizRAF){cancelAnimationFrame(vizRAF);vizRAF=0;} return; }
  if(document.hidden || $('#now')?.classList.contains('closed')){ if(vizRAF){cancelAnimationFrame(vizRAF);vizRAF=0;} return; }
  const r=c.getBoundingClientRect(); if(!r.width||!r.height) return;
  const dpr=Math.min(2, window.devicePixelRatio||1);
  const w=Math.round(r.width*dpr), h=Math.round(r.height*dpr);
  if(c.width!==w||c.height!==h){ c.width=w; c.height=h; }
  const g=c.getContext('2d');
  g.setTransform(dpr,0,0,dpr,0,0);
  g.clearRect(0,0,r.width,r.height);

  const nowT=performance.now();
  const dt=Math.min(0.05, Math.max(0.001,(nowT-(vizLast||nowT))/1000));
  vizLast=nowT;
  const paused=!!M.paused;
  const reduce=!motionOn();
  const audio=paused?null:readVizAudio();
  const targetBars=sampleVizBars(audio,VIZ_BARS);
  if(vizBars.length!==targetBars.length) vizBars=new Array(targetBars.length).fill(0);
  if(vizCaps.length!==targetBars.length) vizCaps=new Array(targetBars.length).fill(0);
  const amp = reduce ? 0.55 : 1;
  const attack = 1-Math.exp(-dt/(reduce?0.09:0.035));
  const decay  = 1-Math.exp(-dt/(reduce?0.28:0.14));
  for(let i=0;i<targetBars.length;i++){
    const t=Math.min(1,(targetBars[i]||0)*amp);
    const v=vizBars[i]||0;
    vizBars[i] = t>v ? v + (t-v)*attack : v + (t-v)*decay;
    const cap=vizCaps[i]||0;
    if(vizBars[i] >= cap) vizCaps[i]=vizBars[i];
    else vizCaps[i]=Math.max(vizBars[i], cap - dt*(reduce?0.10:0.22));
  }
  const raw=sampleVizLevel(vizBars);
  vizSmooth += (raw-vizSmooth)*(1-Math.exp(-dt/(paused?0.2:(reduce?0.15:0.08))));
  vizLevel = vizSmooth;
  if(!paused) vizPhase += dt*(reduce?0.25:(0.7+vizLevel*2.0));
  if(paused){ for(let i=0;i<vizCaps.length;i++) vizCaps[i]=Math.max(vizBars[i], (vizCaps[i]||0)-dt*0.35); }

  syncVizPalette(!!force);
  if(vizPalTo){ vizPalT=Math.min(1,vizPalT + dt*(reduce?0.5:1.2)); if(vizPalT>=1){ vizPalNow=vizPalTo; vizPalTo=null; } }
  const pal=vizPalette();
  const from=pal._from||pal;
  const mix = pal._t==null ? 1 : pal._t;
  const canMix = (typeof CSS!=='undefined' && CSS.supports && CSS.supports('color','color-mix(in srgb, red 50%, blue 50%)'));
  const blend=(a,b)=>`color-mix(in srgb, ${a} ${Math.round((1-mix)*100)}%, ${b} ${Math.round(mix*100)}%)`;
  const colA=canMix?blend(from.a,pal.a):pal.a;
  const colB=canMix?blend(from.b,pal.b):pal.b;
  const colC=canMix?blend(from.c,pal.c):pal.c;
  const paint=(A,B,C,alpha=1)=>{
    g.save(); g.globalAlpha=alpha;
    const mode=coverVizMode();
    const cx=r.width/2, cy=r.height/2, min=Math.min(r.width,r.height);
    const wash=g.createRadialGradient(cx,cy,min*0.05,cx,cy,min*0.5);
    const clear=c=>rgbaOf(c,0);
    wash.addColorStop(0,A); wash.addColorStop(0.55,B); wash.addColorStop(1,clear(B));
    g.globalAlpha=alpha*(reduce?0.08:0.14); g.fillStyle=wash; g.fillRect(0,0,r.width,r.height); g.globalAlpha=alpha;

    if(mode==='wave'){
      const mid=r.height*0.58, amp=min*(reduce?0.05:(0.10+vizLevel*0.18));
      if(audio && audio.time && audio.time.length){
        g.beginPath();
        for(let x=0;x<=r.width;x+=2){
          const idx=Math.floor((x/r.width)*audio.time.length);
          const v=(audio.time[idx]-128)/128;
          const y=mid + v*amp*1.6;
          if(x===0) g.moveTo(x,y); else g.lineTo(x,y);
        }
        g.globalAlpha=alpha*0.9; g.lineWidth=2.2; g.strokeStyle='rgba(255,255,255,.92)'; g.stroke();
      } else {
        g.beginPath(); g.moveTo(0,mid); g.lineTo(r.width,mid);
        g.globalAlpha=alpha*0.22; g.lineWidth=2; g.strokeStyle='rgba(255,255,255,.7)'; g.stroke();
      }
      g.restore(); return;
    }
    if(mode==='radial'){
      const n=vizBars.length||VIZ_BARS;
      const inner=min*(0.24 - vizLevel*(reduce?0.01:0.03));
      const maxLen=min*(reduce?0.14:(0.16 + vizLevel*0.10));
      for(let i=0;i<n;i++){
        const p=vizBars[i]||0;
        const ang=(i/n)*Math.PI*2 - Math.PI/2;
        const len=4 + p*maxLen;
        const x1=cx+Math.cos(ang)*inner, y1=cy+Math.sin(ang)*inner;
        const x2=cx+Math.cos(ang)*(inner+len), y2=cy+Math.sin(ang)*(inner+len);
        const grad=g.createLinearGradient(x1,y1,x2,y2); grad.addColorStop(0,B); grad.addColorStop(1,A);
        g.strokeStyle=grad; g.globalAlpha=alpha*(0.22 + p*0.75); g.lineWidth=Math.max(2,(Math.PI*2*inner/n)-2);
        g.lineCap='round'; g.beginPath(); g.moveTo(x1,y1); g.lineTo(x2,y2); g.stroke();
        const cp=(vizCaps[i]||0), cl=4+cp*maxLen;
        const px=cx+Math.cos(ang)*(inner+cl), py=cy+Math.sin(ang)*(inner+cl);
        g.fillStyle='rgba(255,255,255,.88)'; g.globalAlpha=alpha*(0.35+cp*0.35);
        g.beginPath(); g.arc(px,py,Math.max(1.2,g.lineWidth*0.28),0,Math.PI*2); g.fill();
      }
      g.globalAlpha=1; g.lineCap='butt'; g.restore(); return;
    }
    if(mode==='bloom'){
      const blob=(x,y,rad,color,a2)=>{
        const rg=g.createRadialGradient(x,y,rad*0.05,x,y,rad);
        rg.addColorStop(0,color); rg.addColorStop(0.5,rgbaOf(color,0.45)); rg.addColorStop(1,rgbaOf(color,0));
        g.globalAlpha=alpha*a2; g.fillStyle=rg; g.beginPath(); g.arc(x,y,rad,0,Math.PI*2); g.fill();
      };
      blob(cx-min*0.12, cy-min*0.08, min*(0.34+vizLevel*(reduce?0.06:0.16)), A, 0.5);
      blob(cx+min*0.16, cy+min*0.06, min*(0.28+vizLevel*(reduce?0.05:0.12)), B, 0.42);
      blob(cx, cy+min*0.18, min*(0.24+vizLevel*(reduce?0.04:0.10)), C, 0.34);
      g.restore(); return;
    }
    const n=vizBars.length||VIZ_BARS;
    const pad=Math.max(10, r.width*0.05);
    const usableW=r.width - pad*2;
    const gap=Math.max(2, usableW*0.008);
    const barW=Math.max(2,(usableW - gap*(n-1))/n);
    const base=r.height*0.82;
    const maxH=r.height*(reduce?0.30:0.48);
    const radius=Math.min(barW/2, 8);
    for(let i=0;i<n;i++){
      const p=vizBars[i]||0;
      const hgt=Math.max(2, p*maxH);
      const x=pad + i*(barW+gap);
      const y=base-hgt;
      g.save();
      const grad=g.createLinearGradient(x,base,x,y);
      grad.addColorStop(0,C); grad.addColorStop(0.55,B); grad.addColorStop(1,A);
      g.fillStyle=grad; g.globalAlpha=alpha*0.85;
      roundRect(g,x,y,barW,hgt,radius); g.fill(); g.restore();
      g.globalAlpha=alpha*0.18; g.fillStyle='rgba(255,255,255,.75)';
      roundRect(g,x,y,barW,Math.min(hgt,5),radius); g.fill();
      const cp=vizCaps[i]||0;
      const capY=base - Math.max(2, cp*maxH) - 3;
      g.globalAlpha=alpha*(0.5 + cp*0.28);
      g.fillStyle='rgba(255,255,255,.92)';
      roundRect(g,x,capY,barW,Math.max(2,Math.min(4,barW*0.28)),2); g.fill();
    }
    g.restore();
  };

  if(!canMix && vizPalTo && vizPalNow){
    paint(vizPalNow.a,vizPalNow.b,vizPalNow.c,1-mix);
    paint(vizPalTo.a,vizPalTo.b,vizPalTo.c,mix);
  } else {
    paint(colA,colB,colC,1);
  }

}
const rgbaCache=new Map();let rgbaCtx=null;
function rgbaOf(c,a){
  let k=rgbaCache.get(c);
  if(!k){
    try{
      rgbaCtx=rgbaCtx||Object.assign(document.createElement('canvas'),{width:1,height:1}).getContext('2d',{willReadFrequently:true});
      rgbaCtx.clearRect(0,0,1,1);rgbaCtx.fillStyle='#000';rgbaCtx.fillStyle=c;rgbaCtx.fillRect(0,0,1,1);
      const d=rgbaCtx.getImageData(0,0,1,1).data;k=[d[0],d[1],d[2]];
    }catch{k=[255,255,255]}
    if(rgbaCache.size>300)rgbaCache.clear();
    rgbaCache.set(c,k);
  }
  return `rgba(${k[0]},${k[1]},${k[2]},${a})`;
}
function roundRect(g,x,y,w,h,r){
  const rr=Math.min(r,w/2,h/2);
  g.beginPath(); g.moveTo(x+rr,y); g.arcTo(x+w,y,x+w,y+h,rr); g.arcTo(x+w,y+h,x,y+h,rr); g.arcTo(x,y+h,x,y,rr); g.arcTo(x,y,x+w,y,rr); g.closePath();
}
function startCoverViz(){
  if(vizRAF) cancelAnimationFrame(vizRAF);
  const run=()=>{
    vizRAF=0;
    if($('#now').classList.contains('closed') || !coverVizOn() || document.hidden){ drawCoverViz(true); return; }
    drawCoverViz();
    if(!M.paused && coverVizOn() && !$('#now').classList.contains('closed') && !document.hidden){
      vizRAF=requestAnimationFrame(run);
    } else {
      drawCoverViz(true);
    }
  };
  vizRAF=requestAnimationFrame(run);
}
document.addEventListener('visibilitychange',()=>{ if(!document.hidden) startCoverViz(); });
$('#close').append(icon('down'));$('#close').onclick=()=>{ if(nowFS) leaveNowFullscreen(); else closeNow(); };
$('#fsbtn').append(icon('play'));$('#fsbtn').onclick=()=>{ if(nowFS) leaveNowFullscreen(); else enterNowFullscreen(); };
function toggleCoverVisualiser(){
  const now=$('#now');
  if(cur?.kind!=='song'){toast('The visualiser is for music. It comes back when a song plays.');return}
  if(M===plain){toast("The visualiser can't hear this song because it is playing from another address. Details: "+(M.currentSrc||M.src||'no source').slice(0,80));return}
  if(!coverVizOn()||M.classList?.contains?.('picture')){toast('Choose a cover visualiser in Settings > Now Playing.');return}
  now.classList.toggle('show-art');
  const showArt=now.classList.contains('show-art');
  const label=showArt?'Show visualiser':'Show album art';
  $('#pic').setAttribute('aria-label',label);
  $('#pic').setAttribute('aria-pressed',!showArt);
  $('#viz').setAttribute('aria-label',label);
  if(!showArt) startCoverViz(); else drawCoverViz(true);
}
$('#pic').onclick=toggleCoverVisualiser;
$('#pic').onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();toggleCoverVisualiser()}};
$('#viz').setAttribute('role','button');$('#viz').setAttribute('tabindex','0');$('#viz').style.pointerEvents='auto';
$('#viz').onclick=toggleCoverVisualiser;
$('#viz').onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();toggleCoverVisualiser()}};
(()=>{ let y0=null,x0=null; const zone=$('#nowtop'); const start=e=>{ const t=e.touches?.[0]; if(!t) return; y0=t.clientY; x0=t.clientX; };
  const end=e=>{ const t=e.changedTouches?.[0]; if(y0==null||!t) return; const dy=t.clientY-y0, dx=Math.abs(t.clientX-x0); y0=null; if(dy>70 && dx<80){ if(nowFS) leaveNowFullscreen(); else closeNow(); } };
  zone.addEventListener('touchstart',start,{passive:true}); zone.addEventListener('touchend',end,{passive:true});
})();
const jumpBtn=document.createElement('button'); jumpBtn.className='pill'; jumpBtn.id='jumpNowBtn'; jumpBtn.type='button'; jumpBtn.textContent='Jump to current';
const jumpBtnHandler=()=>{resumeLyricFollow();updateLyricClasses(lineAt)};
jumpBtn.onclick=jumpBtnHandler;
$('#lines').after(jumpBtn);
const linesBox=$('#lines');
linesBox.addEventListener('wheel',pauseLyricFollow,{passive:true});
linesBox.addEventListener('touchmove',pauseLyricFollow,{passive:true});
linesBox.addEventListener('pointerdown',e=>{
  if(e.pointerType==='mouse'&&e.clientX>=linesBox.getBoundingClientRect().right-18)pauseLyricFollow();
});
linesBox.addEventListener('keydown',e=>{
  if(['ArrowUp','ArrowDown','PageUp','PageDown','Home','End'].includes(e.key))pauseLyricFollow();
});
new ResizeObserver(()=>centerLyricPadding(linesBox)).observe($('#side2'));
$('#dots').append(icon('more'));$('#dots').onclick=()=>{const s=song();if(s)songMenu(s)};
function tellApp(m){
  const app=window.CrateAndroid;if(!app)return;
  if(m)app.playing(m.title,m.sub||'',m.id?'/art/'+m.id:'',!M.paused);else app.stopped();
}
function drawMini(){
  const m=cur&&meta(),box=$('#mini');tellApp(m);
  if(!m){drawRemoteMini(box);return}
  remoteMiniKey='';
  box.hidden=!$('#gate').hidden;
  const s=song();
  const prev=ib('prev','Previous',()=>skip(-1),undefined,true),heart=s&&favButton(s);
  prev.classList.add('wide');heart?.classList.add('wide');
  const playBtn=morphPlay('mini',ib(M.paused?'play':'pause',M.paused?'Play':'Pause',toggle,undefined,true),M.paused);
  const artBtn=el('button',{type:'button',className:'miniart',ariaLabel:'Open Now Playing',onclick:(e)=>{e.stopPropagation(); openNow();}},m.image?cover(m.key,m.image):art(m.key,m.id));
  box.replaceChildren(artBtn,el('button',{type:'button',className:'grow',onclick:openNow},el('div',{className:'name',textContent:m.title}),el('div',{className:'sub',textContent:m.sub})),
    heart||'',cur.kind==='song'?prev:'',playBtn,cur.kind==='song'?ib('next','Next',()=>skip(1),undefined,true):'',
    el('div',{className:'line'},el('i')));
  const old=box.dataset.playing; box.dataset.playing=String(!M.paused);
  tick();
}
function drawRemoteMini(box=$('#mini')){
  const p=sharedPlayer(),state=sharedPlayback?.state;
  if(!p?.cur||!state||!$('#gate').hidden){box.hidden=true;remoteMiniKey='';return}
  const c=p.cur;
  const s=c.kind==='song'?byId.get(c.id):null;
  const title=s?.title||c.episode?.title||c.station?.name||'Now playing';
  const artist=s?.artist||c.show||c.station?.detail||'';
  const active=sharedPlayback.active===true;
  const key=[sharedPlayback.device,c.kind,c.id||c.episode?.id||c.station?.url,state.playing,active].join(':');
  if(remoteMiniKey===key){box.hidden=false;return}
  remoteMiniKey=key;box.hidden=false;
  const coverId=s?.id;
  const play=ib(state.playing?'pause':'play',state.playing?'Pause on active device':'Resume on active device',
    ()=>remotePlaybackCommand(state.playing?'pause':'play'),undefined,true);
  const prev=c.kind==='song'?ib('prev','Previous on active device',()=>remotePlaybackCommand('previous'),undefined,true):null;
  const next=c.kind==='song'?ib('next','Next on active device',()=>remotePlaybackCommand('next'),undefined,true):null;
  if(!active){play.disabled=true;if(prev)prev.disabled=true;if(next)next.disabled=true}
  const take=el('button',{type:'button',className:'takeover',title:active?'Move playback to this device':'Resume the saved playback here',
    onclick:takeOverPlayback},icon('speaker'),active?'Play here':'Resume here');
  prev?.classList.add('wide');next?.classList.add('wide');
  box.replaceChildren(
    el('div',{className:'miniart',ariaHidden:'true'},art(s?.album||title,coverId)),
    el('div',{className:'grow'},el('div',{className:'name',textContent:title}),
      el('div',{className:'sub',textContent:(artist?artist+' · ':'')+(active?'Playing on '+(sharedPlayback.state.device_name||'another device'):'Last played on '+(sharedPlayback.state.device_name||'another device'))})),
    prev||'',play,next||'',take,el('div',{className:'line'},el('i'))
  );
  box.dataset.playing=String(!!state.playing);
}

async function remoteLyrics(s){
  const [,node,file]=String(s.id).split(':');
  try{
    const r=await fetch('/api/discover_remote_detail',{method:'POST',headers:{'X-Crate':'1'},body:JSON.stringify({node,kind:'lyrics',id:Number(file)})});
    const d=r.ok?await r.json():null;
    return d&&(d.synced||d.plain)?d:{};
  }catch{return {}}
}
