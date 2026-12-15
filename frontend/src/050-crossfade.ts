/* ---------- Crossfade / transition engine ----------
   Dual-deck: two media elements (#va/#vb) routed through Web Audio GainNodes for
   sample-accurate, equal-power fades. Analysis is cached per track version and
   computed in background (local/same-origin files only). Falls back safely when
   analysis or Web Audio is unavailable. */
const XF = {
  mode:()=>{
    if(P.fade===false || P.xfMode==='off') return 'off';
    return P.xfMode==='simple'?'simple':'smart';
  }, // off | simple | smart
  min:()=>Math.max(1, Math.min(12, +P.xfMin||2)),
  max:()=>Math.max(XF.min(), Math.min(12, +P.xfMax||P.fadeLen||8)),
  manual:()=>P.xfManual!==false,
  respectGapless:()=>P.xfGapless!==false,
  beatMatch:()=>P.xfBeat!==false,
  harmonic:()=>P.xfHarmonic!==false,
  levelMatch:()=>P.xfLevel!==false,
  curve:()=>P.xfCurve||'equal-power',
};
const xfState={active:null, planned:null, analyzing:new Set(), cache:new Map(), last:null};
function xfKey(v){ return v?`xf:${v.id}:${v.size||0}:${v.duration||0}`:''; }
function xfLoad(v){
  if(!v) return null;
  const k=xfKey(v);
  if(xfState.cache.has(k)) return xfState.cache.get(k);
  try{ const raw=localStorage.getItem(k); if(raw){ const d=JSON.parse(raw); xfState.cache.set(k,d); return d; } }catch{}
  return null;
}
function xfSave(v,data){
  if(!v||!data) return; const k=xfKey(v); xfState.cache.set(k,data);
  try{ localStorage.setItem(k, JSON.stringify(data)); }catch{}
}
function clamp(n,a,b){ return Math.max(a,Math.min(b,n)); }
function lerp(a,b,t){ return a+(b-a)*t; }
function dbToGain(db){ return Math.pow(10, db/20); }
function gainToDb(g){ return 20*Math.log10(Math.max(1e-6,g)); }
function fadeCurve(from,to,steps=64,type=XF.curve()){
  const out=new Float32Array(steps);
  for(let i=0;i<steps;i++){
    const t=i/(steps-1);
    let a,b;
    if(type==='linear' || type==='equal-gain'){ a=1-t; b=t; }
    else if(type==='s-curve'){ const s=t*t*(3-2*t); a=Math.cos(s*Math.PI/2); b=Math.sin(s*Math.PI/2); }
    else if(type==='logarithmic'){ a=Math.pow(1-t,2); b=Math.pow(t,0.5); }
    else { a=Math.cos(t*Math.PI/2); b=Math.sin(t*Math.PI/2); } // equal-power
    out[i]=from*a + to*b;
  }
  out[0]=from; out[steps-1]=to;
  return out;
}
function ensureAudioGraph(){
  const a=ensureAnalyser(); if(!a||!audioCtx) return null;
  for(const m of media){
    if(vizSrcs.has(m) && vizSrcs.get(m)._xfReady) continue;
    try{
      let src=vizSrcs.get(m);
      if(!src){ src=audioCtx.createMediaElementSource(m); vizSrcs.set(m,src); }
      if(!src._xfReady){
        try{ src.disconnect(); }catch{}
        const gain=audioCtx.createGain(); gain.gain.value = (m===M ? (P.volume??1) : 0);
        const lp=audioCtx.createBiquadFilter(); lp.type='lowpass'; lp.frequency.value=22050; lp.Q.value=0.707;
        const hp=audioCtx.createBiquadFilter(); hp.type='highpass'; hp.frequency.value=20; hp.Q.value=0.707;
        src.connect(hp); hp.connect(lp); const rg=audioCtx.createGain(); lp.connect(rg); rg.connect(gain); gain.connect(eqIn);
        try{ m.volume=1; }catch{}
        src._xfReady=true; src._rg=rg; src._gain=gain; src._lp=lp; src._hp=hp;
      }
    }catch(e){ /* media element may already be attached/tainted */ }
  }
  return audioCtx;
}
function deckNodes(m){
  const src=vizSrcs.get(m); if(!src||!src._xfReady) return null;
  return {gain:src._gain, lp:src._lp, hp:src._hp};
}
function setDeckVolume(m, vol){
  const n=deckNodes(m);
  if(n && audioCtx){
    try{ m.volume=1; }catch{} // WebAudio gain controls loudness; keep element unattenuated
    try{ n.gain.gain.cancelScheduledValues(audioCtx.currentTime); n.gain.gain.setValueAtTime(vol,audioCtx.currentTime); }catch{}
  } else {
    try{ m.volume=clamp(vol,0,1); }catch{} // fallback (iOS may ignore)
  }
}
function resetDeckFilters(m){
  const n=deckNodes(m); if(!n||!audioCtx) return;
  const t=audioCtx.currentTime;
  try{ n.lp.frequency.cancelScheduledValues(t); n.lp.frequency.setValueAtTime(22050,t); n.hp.frequency.cancelScheduledValues(t); n.hp.frequency.setValueAtTime(20,t); }catch{}
}
function currentVolume(){ return clamp(P.volume??1,0,1); }
function applyOutputVolume(){
  const vol=currentVolume();
  if(xfState.active) return; // active fade owns gains
  const n=deckNodes(M);
  if(n && audioCtx){ try{ n.gain.gain.cancelScheduledValues(audioCtx.currentTime); n.gain.gain.setValueAtTime(vol,audioCtx.currentTime); }catch{} }
  else { M.volume=vol; }
  const other=media.find(m=>m!==M); if(other){ const no=deckNodes(other); if(no&&audioCtx){ try{ no.gain.gain.setValueAtTime(0,audioCtx.currentTime);}catch{} } else other.volume=0; }
}

function stopFade(clearIncoming=true){
  const st=xfState.active;
  if(st){
    try{ clearTimeout(st.timer); }catch{}
    try{ clearInterval(st.watch); }catch{}
    if(st.raf) try{ cancelAnimationFrame(st.raf); }catch{}
    const old=st.outgoing, inc=st.incoming;
    if(old && old!==M){ try{ old.pause(); }catch{} try{ old.removeAttribute('src'); old.load(); }catch{} old.classList.remove('picture'); resetDeckFilters(old); setDeckVolume(old,0); }
    if(inc && inc!==M && clearIncoming){ try{ inc.pause(); }catch{} try{ inc.removeAttribute('src'); inc.load(); }catch{} inc.classList.remove('picture'); resetDeckFilters(inc); setDeckVolume(inc,0); }
    resetDeckFilters(M); applyOutputVolume();
    xfState.active=null;
    $('#now')?.classList.remove('xfading');
  } else if(fading){ // legacy safety
    try{clearInterval(fading.timer);}catch{} try{fading.old.pause();fading.old.removeAttribute('src');fading.old.classList.remove('picture');}catch{} fading=null; M.volume=P.volume??1;
  }
}

function prepareDeck(m, src, video, at, autoplay, rate=1){
  const idm=String(src).match(/^\/audio\/(\d+)/);
  const fid=idm?Number(idm[1]):(m._nextFileId||0); m._nextFileId=0;
  setTimeout(()=>loudnessFor(m,fid),0);
  m.loop = cur?.kind==='radio' && String(src).startsWith('/ambient/');
  m.classList.toggle('picture', !!video);
  m.playbackRate = rate;
  m.preservesPitch = true; m.mozPreservesPitch = true; m.webkitPreservesPitch = true;
  if(at){ m.onloadedmetadata=()=>{ try{ m.currentTime=at; }catch{} m.onloadedmetadata=null; if(!autoplay) m.pause(); }; }
  else { m.onloadedmetadata = autoplay ? null : ()=>{ try{m.pause();}catch{} m.onloadedmetadata=null; }; }
  m.src = src;
  const sameOrigin = src.startsWith('/') || src.startsWith(location.origin) || src.startsWith('blob:');
  if(sameOrigin && M!==speaker) { ensureAudioGraph(); attachAnalyser(m); }
  resetDeckFilters(m);
  if(autoplay){
    const p=m.play(); if(p&&p.catch) p.catch(()=>{ if(cur?.kind==='radio') toast('Could not play that station. It may be offline.'); });
  } else {
    try{ m.load(); }catch{}
  }
}
async function start(src,video,at,autoplay=true){
  if(party&&party.hold)autoplay=false;
  stopFade(true);
  if(M!==speaker){
    const remote=!isLocalSrc(src);
    if(remote&&M!==plain){try{M.pause()}catch{}M.classList.remove('picture');setDeckVolume(M,0);M=plain}
    else if(!remote&&M===plain){try{plain.pause()}catch{}plain.classList.remove('picture');M=media[0]}
    if(M===plain){try{plain.muted=false;plain.volume=clamp(P.volume??1,0,1)}catch{}}
  }
  media.forEach(m=>{ if(m!==M){ try{m.pause();}catch{} m.classList.remove('picture'); resetDeckFilters(m); setDeckVolume(m,0); } });
  if(M!==plain){try{plain.pause()}catch{}plain.classList.remove('picture')}
  M.classList.toggle('picture',!!video);
  if(src.startsWith('/audio/')){
    const fileId=Number(src.slice('/audio/'.length));
    src=await offlineMediaSrc(fileId);
    M._nextFileId=fileId;
    if(src.startsWith('/audio/')&&!video)src+=qualityQuery();
  }
  if(src.startsWith('/fedaudio/'))src=await offlineRemoteSrc(src);
  prepareDeck(M, src, video, at, autoplay, cur?.kind==='episode' ? (cur.speed||1) : 1);
  ensureAudioGraph();
  applyOutputVolume();
  xfState.planned=null;
  if(cur?.kind==='song') scheduleCrossfadeSoon();
}

function audioSrcForVersion(v){ if(v.src)return v.src; return '/audio/'+v.id+(isVideo(v)?'':qualityQuery()); }
function sameOriginSrc(src){ return src && (src.startsWith('/')||src.startsWith(location.origin)||src.startsWith('blob:')); }

async function analyzeVersion(v){
  if(!v || !sameOriginSrc(audioSrcForVersion(v))) return null;
  const cached=xfLoad(v); if(cached) return cached;
  const key=xfKey(v);
  if(xfState.analyzing.has(key)) return null;
  xfState.analyzing.add(key);
  try{
    const C=window.OfflineAudioContext||window.webkitOfflineAudioContext; if(!C) return null;
    const res=await fetch(audioSrcForVersion(v), {headers:{'Range':'bytes=0-'}}).catch(()=>null);
    if(!res||!res.ok) { xfState.analyzing.delete(key); return null; }
    const buf=await res.arrayBuffer();
    const ctx=new C(1, 22050* Math.min(60, Math.max(20, Math.ceil((v.duration||60)))) , 22050); // small context
    const tmp=new (window.AudioContext||window.webkitAudioContext)({sampleRate:22050});
    const decoded=await tmp.decodeAudioData(buf.slice(0));
    try{ tmp.close(); }catch{}
    const ch=decoded.getChannelData(0);
    const sr=decoded.sampleRate, dur=decoded.duration;
    const win=Math.floor(sr*0.5), hop=Math.floor(sr*0.25);
    const env=[]; let peak=0;
    for(let i=0;i+win<ch.length;i+=hop){ let sum=0; for(let j=i;j<i+win;j+=16){ const s=ch[j]; sum+=s*s; } const rms=Math.sqrt(sum/Math.max(1,win/16)); env.push(rms); if(rms>peak) peak=rms; }
    const norm=env.map(x=>peak?x/peak:0);
    const thr=0.06;
    let intro=0, outro=dur;
    for(let i=0;i<norm.length;i++){ if(norm[i]>thr){ intro=i*hop/sr; break; } }
    for(let i=norm.length-1;i>=0;i--){ if(norm[i]>thr){ outro=(i*hop/sr)+ (win/sr); break; } }
    outro=clamp(outro,0,dur);
    const avg=norm.reduce((a,b)=>a+b,0)/(norm.length||1);
    const tail=norm.slice(Math.max(0,norm.length-24));
    const head=norm.slice(0,24);
    const tailAvg=tail.reduce((a,b)=>a+b,0)/(tail.length||1);
    const headAvg=head.reduce((a,b)=>a+b,0)/(head.length||1);
    const onset=[]; for(let i=1;i<norm.length;i++) onset.push(Math.max(0,norm[i]-norm[i-1]));
    let bpm=0;
    const minLag=Math.floor(60/180 / (hop/sr));
    const maxLag=Math.floor(60/70 / (hop/sr));
    let best=-1,bestLag=0;
    for(let lag=minLag; lag<=Math.min(maxLag,onset.length-2); lag++){
      let ssum=0,n=0; for(let i=lag;i<onset.length;i++){ ssum+=onset[i]*onset[i-lag]; n++; }
      const score=ssum/(n||1); if(score>best){best=score; bestLag=lag;}
    }
    if(bestLag>0) bpm = clamp(Math.round(60/((bestLag*hop)/sr)), 60, 190);
    const key=null;
    let sumSq=0, cnt=0; for(let i=0;i<ch.length;i+=32){ sumSq+=ch[i]*ch[i]; cnt++; }
    const rms=Math.sqrt(sumSq/(cnt||1));
    const lufs = clamp(-0.691 + 10*Math.log10(rms*rms + 1e-9) * 2.2, -40, -5); // rough proxy
    const data={v:1, id:v.id, dur, intro:clamp(intro,0,10), outro:clamp(outro,0,dur), tailSilence:Math.max(0,dur-outro), avg, tailAvg, headAvg, bpm, key, lufs, analyzedAt:Date.now()};
    xfSave(v,data);
    return data;
  }catch(e){ return null; }
  finally{ xfState.analyzing.delete(key); }
}

function camelot(key){
  if(!key) return null;
  const name=(key.name||'').replace('Db','C#').replace('Eb','Eb').replace('Gb','F#').replace('Ab','Ab').replace('Bb','Bb');
  const mapMajor={C:'8B','C#':'3B',D:'10B',Eb:'5B',E:'12B',F:'7B','F#':'2B',G:'9B',Ab:'4B',A:'11B',Bb:'6B',B:'1B'};
  const mapMinor={C:'5A','C#':'12A',D:'7A',Eb:'2A',E:'9A',F:'4A','F#':'11A',G:'6A',Ab:'1A',A:'8A',Bb:'3A',B:'10A'};
  return (key.mode==='minor'?mapMinor:mapMajor)[name]||null;
}
function harmonicScore(a,b){
  if(!XF.harmonic()) return {score:0,reason:'harmonic off'};
  const ca=camelot(a?.key), cb=camelot(b?.key);
  if(!ca||!cb) return {score:0,reason:'key unknown'};
  if(ca===cb) return {score:1,reason:'same key'};
  const na=parseInt(ca,10), nb=parseInt(cb,10), ma=ca.slice(-1), mb=cb.slice(-1);
  if(na===nb && ma!==mb) return {score:0.8,reason:'relative major/minor'};
  const diff=Math.min(Math.abs(na-nb), 12-Math.abs(na-nb));
  if(ma===mb && diff===1) return {score:0.7,reason:'adjacent key'};
  if(diff<=2 && ma===mb) return {score:0.4,reason:'near key'};
  return {score:-0.2,reason:'key clash'};
}
function transitionDecision(outS, inS, outV, inV, outA, inA, opts={}){
  const mode=XF.mode();
  const manual=!!opts.manual;
  if(mode==='off') return {type:'none',len:0,reason:'crossfade off'};
  if(M===speaker) return {type:'none',len:0,reason:'speaker output'};
  if(outV && isVideo(outV) || inV && isVideo(inV)) return {type:'none',len:0,reason:'video'};
  const durOut=outA?.dur || outV?.duration || outS?.duration || M.duration || 0;
  const durIn=inA?.dur || inV?.duration || inS?.duration || 0;
  if((durOut && durOut < 20) || (durIn && durIn < 20)) return {type:'none',len:0,reason:'short track'};
  const sameAlbum = outS?.album && inS?.album && outS.album===inS.album;
  const consecutive = sameAlbum && (order.indexOf(inS?.id)===order.indexOf(outS?.id)+1);
  const gaplessTag = !!(outV?.gapless || inV?.gapless || outS?.gapless || inS?.gapless);
  if(XF.respectGapless() && (gaplessTag || (consecutive && (outA?.tailSilence??1) < 0.25 && (inA?.intro??1) < 0.15))) {
    return {type:'gapless',len:0,reason: gaplessTag?'tagged gapless':'continuous album tracks'};
  }
  const min=XF.min(), max=XF.max();
  if(mode==='simple'){
    const len=clamp(+P.fadeLen||Math.round((min+max)/2),min,max);
    return {type:'equal-power',len,reason:'simple fixed fade',curve:XF.curve(),lead:len};
  }
  const energyDiff=Math.abs((outA?.tailAvg ?? outA?.avg ?? 0.5) - (inA?.headAvg ?? inA?.avg ?? 0.5));
  const tempoA=outA?.bpm||0, tempoB=inA?.bpm||0;
  const tempoDiff=(tempoA&&tempoB)?Math.abs(tempoA-tempoB)/Math.max(tempoA,tempoB):1;
  const harm=harmonicScore(outA,inA);
  let len = clamp((max+min)/2 + (0.2-energyDiff)*6 - tempoDiff*4 + harm.score*1.5, min, max);
  if(manual) len = Math.min(len, 3, max);
  let style='equal-power';
  let reasonParts=[];
  if(tempoA && tempoB && tempoDiff < 0.06 && XF.beatMatch()){ style='beat-blend'; reasonParts.push(`tempo close (${tempoA}≈${tempoB})`); }
  else if(tempoDiff < 0.12 && energyDiff < 0.25){ style='bass-swap'; reasonParts.push('similar energy/tempo'); }
  else if(tempoDiff > 0.20 || energyDiff > 0.35 || harm.score < 0){ style='filter-sweep'; reasonParts.push('mismatched feel'); }
  else { style='equal-power'; reasonParts.push('safe blend'); }
  if(harm.reason && harm.reason!=='key unknown' && harm.reason!=='harmonic off') reasonParts.push(harm.reason);
  const outro = outA?.outro ?? durOut;
  const intro = inA?.intro ?? 0;
  const tailSilence = Math.max(0, durOut - outro);
  const lead = clamp(Math.max(len, Math.min(len+tailSilence, len+4)), min, max+4);
  const safeLead = Math.min(lead, Math.max(min, durOut - Math.max(0,outro-len) - 0.5));
  const gainDb = XF.levelMatch() && Number.isFinite(outA?.lufs) && Number.isFinite(inA?.lufs) ? clamp((outA.lufs - inA.lufs), -8, 8) : 0;
  return {type:style,len:clamp(len,min,max),lead:clamp(safeLead,min,max+2),curve:XF.curve(),reason:reasonParts.join(', ')||'adaptive blend',tempoA,tempoB,energyDiff:+energyDiff.toFixed(2),harmonic:harm.reason,gainDb,manual};
}

function xfPlanForPair(outSong, outVer, inSong, inVer, opts={}){
  const outA=outVer?xfLoad(outVer):null;
  const inA=inVer?xfLoad(inVer):null;
  const d=transitionDecision(outSong,inSong,outVer,inVer,outA,inA,opts);
  return {decision:d, outAnalysis:outA, inAnalysis:inA};
}

function scheduleCrossfadeSoon(){
  if(xfState.planTimer) clearTimeout(xfState.planTimer);
  xfState.planTimer=setTimeout(()=>{ xfState.planTimer=null; maybePlanCrossfade(); }, 150);
}

function maybePlanCrossfade(opts={}){
  if(xfState.active) return;
  if(XF.mode()==='off') { xfState.planned=null; return; }
  if(!cur || cur.kind!=='song' || M.paused || sleep==='end' || !canFade || M===speaker) { xfState.planned=null; return; }
  if(P.repeat==='one') { xfState.planned=null; return; }
  if(!isFinite(M.duration) || M.duration<=0) return;
  const outSong=song(); if(!outSong) return;
  const outVer=outSong.versions.find(v=>v.id===cur.version) || pick(outSong);
  const next=upcoming(); if(!next || next.id===outSong.id){ xfState.planned=null; return; }
  const inVer=pick(next); if(!inVer) { xfState.planned=null; return; }
  if(!xfLoad(outVer)) analyzeVersion(outVer).then(()=>{ if(cur?.id===outSong.id) scheduleCrossfadeSoon(); });
  if(!xfLoad(inVer)) analyzeVersion(inVer).then(()=>{ if(cur?.id===outSong.id) scheduleCrossfadeSoon(); });
  const plan=xfPlanForPair(outSong,outVer,next,inVer,opts);
  plan.nextSong=next; plan.nextVer=inVer; plan.outSong=outSong; plan.outVer=outVer;
  xfState.planned=plan;
  const d=plan.decision;
  if(d.type==='none' || d.type==='gapless') return;
  const lead=d.lead || d.len || 5;
  const startAt=Math.max(0, (M.duration - lead));
  const timeLeft=M.duration - M.currentTime;
  if(timeLeft <= lead + 15) preloadIncoming(plan);
  if(timeLeft <= lead + 0.25 && !xfState.active){
    beginCrossfade(plan);
  }
}

function preloadIncoming(plan){
  if(!plan||!plan.nextVer) return;
  const incoming = media.find(m=>m!==M);
  if(!incoming) return;
  if(incoming.dataset.preloadedFor === plan.nextVer.id && incoming.src) return;
  const src=audioSrcForVersion(plan.nextVer);
  if(incoming.src && incoming.src.endsWith(src)) { incoming.dataset.preloadedFor=plan.nextVer.id; return; }
  try{
    incoming.pause();
    incoming.classList.remove('picture');
    incoming.preload='auto';
    incoming.src=src;
    incoming.load(); // buffer ahead; do not play yet
    incoming.dataset.preloadedFor=plan.nextVer.id;
    resetDeckFilters(incoming);
    setDeckVolume(incoming,0);
  }catch{}
}

function beginCrossfade(plan){
  if(xfState.active || !plan) return;
  const d=plan.decision; if(!d || d.type==='none' || d.type==='gapless') return;
  if(!cur || cur.kind!=='song' || M.paused || M===speaker) return;
  const incoming=media.find(m=>m!==M); const outgoing=M;
  if(!incoming || !plan.nextVer || !plan.nextSong) return;
  const src=audioSrcForVersion(plan.nextVer);
  if(incoming.dataset.preloadedFor !== plan.nextVer.id || !incoming.src || !incoming.src.endsWith(src)){
    try{ incoming.pause(); }catch{}
    incoming.preload='auto';
    incoming.src=src; incoming.load();
    incoming.dataset.preloadedFor = plan.nextVer.id;
  }
  ensureAudioGraph();
  resetDeckFilters(outgoing); resetDeckFilters(incoming);
  const vol=currentVolume();
  const inGain = clamp(vol * dbToGain(d.gainDb||0), 0, 1);
  const outDur=Math.max(0.5, d.len || 4);
  const nowCtx = audioCtx ? audioCtx.currentTime : 0;
  setDeckVolume(outgoing, vol);
  setDeckVolume(incoming, 0);
  try{ incoming.currentTime = Math.max(0, plan.inAnalysis?.intro || 0); }catch{}
  incoming.playbackRate = 1;
  outgoing.playbackRate = outgoing.playbackRate || 1;
  incoming.preservesPitch=true; incoming.mozPreservesPitch=true; incoming.webkitPreservesPitch=true;
  const playP = incoming.play();
  if(playP && playP.catch) playP.catch(()=>{ /* if incoming fails, cancel crossfade */ stopFade(true); });

  if(audioCtx && deckNodes(outgoing) && deckNodes(incoming)){
    const og=deckNodes(outgoing).gain.gain;
    const ig=deckNodes(incoming).gain.gain;
    const startT=nowCtx + 0.05;
    const endT=startT + outDur;
    try{
      og.cancelScheduledValues(nowCtx); ig.cancelScheduledValues(nowCtx);
      og.setValueAtTime(vol, nowCtx);
      ig.setValueAtTime(0, nowCtx);
      const outCurve = fadeCurve(vol, 0, 128, d.curve||'equal-power');
      const inCurve  = fadeCurve(0, inGain, 128, d.curve||'equal-power');
      og.setValueCurveAtTime(outCurve, startT, outDur);
      ig.setValueCurveAtTime(inCurve, startT, outDur);
      const oN=deckNodes(outgoing), iN=deckNodes(incoming);
      if(d.type==='filter-sweep'){
        oN.lp.frequency.setValueAtTime(22050,startT); oN.lp.frequency.exponentialRampToValueAtTime(900, endT);
        iN.hp.frequency.setValueAtTime(20,startT);
      } else if(d.type==='bass-swap'){
        oN.lp.frequency.setValueAtTime(22050,startT); oN.lp.frequency.exponentialRampToValueAtTime(180, endT);
        iN.hp.frequency.setValueAtTime(180,startT); iN.hp.frequency.exponentialRampToValueAtTime(20,endT);
      } else if(d.type==='beat-blend' && XF.beatMatch() && d.tempoA && d.tempoB){
        const ratio = clamp(d.tempoA/d.tempoB, 0.92, 1.08);
        incoming.playbackRate = ratio;
        setTimeout(()=>{ try{ incoming.playbackRate=1; }catch{} }, outDur*1000+300);
      }
    }catch(e){ /* fallback below */ }
  } else {
    outgoing.volume=vol; incoming.volume=0;
  }

  const prevCur = {...cur};
  M = incoming;
  xfState.active={outgoing, incoming, started:performance.now(), dur:outDur*1000, decision:d, plan, prevCur};
  $('#now')?.classList.add('xfading');

  index = queue.indexOf(plan.nextSong.id);
  cur = {kind:'song', id:plan.nextSong.id, version:plan.nextVer.id};
  counted=false;
  showNow(); render(); savePlayer(true);
  xfState.last = {at:Date.now(), from:outSongMeta(prevCur), to:{title:plan.nextSong.title, artist:plan.nextSong.artist}, decision:d};
  const xb=$('#xfBadge'); if(xb) xb.textContent=`Crossfading • ${d.type||'blend'}`;

  const watch=setInterval(()=>{
    const st=xfState.active; if(!st) { clearInterval(watch); return; }
    const elapsed=performance.now()-st.started;
    const k=clamp(elapsed/st.dur,0,1);
    if(!(audioCtx && deckNodes(st.outgoing) && deckNodes(st.incoming))){
      const outVol = vol * Math.cos(k*Math.PI/2);
      const inVol  = inGain * Math.sin(k*Math.PI/2);
      try{ st.outgoing.volume=clamp(outVol,0,1); st.incoming.volume=clamp(inVol,0,1);}catch{}
    }
    if(k>=1){ clearInterval(watch); completeCrossfade(); }
  }, 60);
  xfState.active.watch=watch;
}

function outSongMeta(curSnap){
  if(!curSnap || curSnap.kind!=='song') return null;
  const s=byId.get(curSnap.id); return s?{title:s.title,artist:s.artist}:{id:curSnap.id};
}
function completeCrossfade(){
  const st=xfState.active; if(!st) return;
  try{ clearInterval(st.watch); }catch{}
  const old=st.outgoing;
  try{ old.pause(); }catch{}
  try{ old.removeAttribute('src'); old.load(); }catch{}
  old.classList.remove('picture');
  resetDeckFilters(old); setDeckVolume(old,0);
  if(st.incoming && M!==st.incoming){ M=st.incoming; }
  resetDeckFilters(M); applyOutputVolume();
  xfState.active=null; xfState.planned=null;
  $('#now')?.classList.remove('xfading');
  showNow(); drawControls(); savePlayer(true);
  scheduleCrossfadeSoon();
}

function savePlace(done){
  if(cur?.kind!=='episode'||!M.currentTime&&!done)return;
  const e=cur.episode;e.position=done?0:M.currentTime;e.at=Math.floor(Date.now()/1000);if(done)e.played=1;saved=Date.now();
  if(e.id)api('episode',{id:e.id,position:e.position,played:!!e.played});
}
function play(s,list,version,at){
  if(typeof appleMK!=='undefined'&&appleMK?.isPlaying)appleMK.pause();
  if(party&&!party.driving){toast('You are in a listening party. Leave it to play your own music.');return}
  let v=version||pick(s);
  if(v&&M===speaker&&isVideo(v))v=s.versions.find(x=>!isVideo(x))||v;  // speakers play sound only
  if(!v){toast('This browser cannot play any copy of that song.');return}
  claimPlayback();savePlace();
  if(list){queue=list.map(x=>x.id);order=queue.slice();if(P.shuffle)shuffleFrom(s.id)}
  if(!queue.includes(s.id)){queue=[s.id];order=[s.id]}
  index=queue.indexOf(s.id);cur={kind:'song',id:s.id,version:v.id};counted=false;
  start(v.src||'/audio/'+v.id,isVideo(v),at);showNow();render();savePlayer(true,true);
}
function playEpisode(e,show){if(party){toast('You are in a listening party. Leave it to play your own music.');return}claimPlayback();savePlace();cur={kind:'episode',episode:e,show,speed:cur?.speed||1};queue=[];order=[];index=-1;start(e.url,e.video,e.position);showNow();render();savePlayer(true,true);}
function playStation(st){if(party){toast('You are in a listening party. Leave it to play your own music.');return}claimPlayback();savePlace();cur={kind:'radio',station:st};queue=[];order=[];index=-1;start(st.url,false);showNow();render();savePlayer(true,true);}
function enqueue(s,next){
  if(!pick(s)){toast('This browser cannot play any copy of that song.');return}
  if(cur?.kind!=='song'){play(s,[s]);return}
  if(s.id===cur.id){toast('That song is playing now');return}
  queue=queue.filter(x=>x!==s.id);order=order.filter(x=>x!==s.id);
  index=queue.indexOf(cur.id);
  queue.splice(next?index+1:queue.length,0,s.id);
  order.splice(next?order.indexOf(cur.id)+1:order.length,0,s.id);
  if(panel==='queue')loadText();
  savePlayer();
  toast(next?'Plays next: '+s.title:'Added to the queue: '+s.title);
}
function shuffleFrom(id){
  const rest=order.filter(x=>x!==id&&!byId.get(x)?.disliked);
  for(let i=rest.length-1;i>0;i--){const j=Math.floor(Math.random()*(i+1));[rest[i],rest[j]]=[rest[j],rest[i]]}
  queue=[id,...rest];index=0;
}
function upcoming(dir=1,wrap=P.repeat==='all',refilled=false){
  for(let step=1,i=index+dir;step<=queue.length;step++,i+=dir){
    if(i<0||i>=queue.length){if(!wrap)break;i=(i+queue.length)%queue.length}
    const s=byId.get(queue[i]);if(s&&!s.disliked&&pick(s))return s;
  }
  if(dir>0&&P.autoplay&&!refilled&&!wrap&&cur?.kind==='song'&&autoplayRefill())return upcoming(dir,wrap,true);
  return null;
}
function autoplayRefill(){
  const inQ=new Set(queue),now=song();
  const pool=S.songs.filter(x=>!inQ.has(x.id)&&!x.disliked&&pick(x)&&x.in_library);
  const src=pool.length?pool:S.songs.filter(x=>!inQ.has(x.id)&&!x.disliked&&pick(x));
  if(!src.length)return false;
  const same=src.filter(x=>now&&x.artist===now.artist),rest=src.filter(x=>!same.includes(x));
  for(const a of [same,rest])for(let i=a.length-1;i>0;i--){const j=Math.floor(Math.random()*(i+1));[a[i],a[j]]=[a[j],a[i]]}
  const add=[...same.slice(0,3),...rest].slice(0,15).map(x=>x.id);
  queue.push(...add);order=[...order,...add.filter(id=>!order.includes(id))];
  return true;
}
function clearQueueHistory(){
  if(index<=0)return;
  const keep=queue.slice(index);
  order=order.filter(id=>keep.includes(id));
  queue=keep;index=0;xfState.planned=null;
  savePlayer(true);
  if(panel==='queue')loadText();
}
function clearQueueUpcoming(){
  if(index<0||index>=queue.length-1)return;
  const keep=queue.slice(0,index+1);
  order=order.filter(id=>keep.includes(id));
  queue=keep;xfState.planned=null;
  if(xfState.planTimer){clearTimeout(xfState.planTimer);xfState.planTimer=null}
  savePlayer(true);
  if(panel==='queue')loadText();
}
function skip(dir){
  if(party&&!party.driving){partyCommand(dir>0?'party_next':'party_prev');return}
  playbackOwner=true;
  if(cur?.kind==='episode'){M.currentTime+=dir*30;savePlayer();return}
  if(dir<0&&M.currentTime>4){ if(xfState.active) stopFade(true); seekTo(0);savePlayer();return}
  if(xfState.active) stopFade(true);
  if(dir>0&&cur?.kind==='song'&&!counted&&M.currentTime<Math.min(30,(M.duration||60)/2)){if(!song()?.remote)api('skipped',{id:cur.id})};
  const s=upcoming(dir); if(!s) return;
  if(dir>0 && XF.manual() && XF.mode()!=='off' && cur?.kind==='song' && canFade && M!==speaker && !M.paused){
    const outSong=song(); const outVer=outSong?.versions.find(v=>v.id===cur?.version)||pick(outSong);
    const inVer=pick(s);
    const plan=xfPlanForPair(outSong,outVer,s,inVer,{manual:true});
    plan.nextSong=s; plan.nextVer=inVer; plan.outSong=outSong; plan.outVer=outVer;
    if(plan.decision.type==='gapless' || plan.decision.type==='none') { play(s); return; }
    plan.decision.len=Math.min(plan.decision.len||2, 2.5); plan.decision.lead=plan.decision.len;
    xfState.planned=plan; preloadIncoming(plan);
    beginCrossfade(plan);
    return;
  }
  play(s);
}
const toggle=()=>{if(!cur)return;
  if(party&&!party.driving){partyCommand(M.paused?'party_play':'party_pause');return}
  const claim=M.paused;
  if(claim)claimPlayback();else playbackOwner=true;
  if(M.paused){
    if(M!==speaker) attachAnalyser(M);
    const p=M.play();
    if(p&&p.catch) p.catch(()=>{if(cur.kind==='radio')toast('Could not play that station. It may be offline.')});
    if(xfState.active?.incoming && xfState.active.incoming!==M){ try{ xfState.active.incoming.play().catch(()=>{}); }catch{} }
    if(cur?.kind==='song') scheduleCrossfadeSoon();
  } else {
    M.pause();
    if(xfState.active?.incoming && xfState.active.incoming!==M){ try{ xfState.active.incoming.pause(); }catch{} }
  }
  savePlayer(true,claim);
};
function stop(){claimPlayback();savePlace();stopFade(true);try{M.pause();}catch{} try{M.removeAttribute('src');M.load();}catch{} [...media,plain].forEach(m=>{try{m.pause();}catch{} try{m.removeAttribute('src');m.load();}catch{} m.classList.remove('picture'); resetDeckFilters(m); setDeckVolume(m,0);}); M=media[0]; cur=null;queue=[];order=[];index=-1;xfState.planned=null;clearPlayer(true);closeNow();drawMini();wash(null);render()}
let sleep=null,sleepTimer=null;
function setSleep(choice){
  clearTimeout(sleepTimer);
  sleep=typeof choice==='number'?Date.now()+choice*60000:choice;
  if(typeof choice==='number')sleepTimer=setTimeout(()=>{sleep=null;stopFade();M.pause();if(cur)drawControls();toast('Sleep timer: paused')},choice*60000);
  shut();if(cur)drawControls();
}
function sleepMenu(){
  const left=typeof sleep==='number'?Math.max(1,Math.round((sleep-Date.now())/60000))+' min left':'';
  sheet('Sleep timer',left?el('p',{className:'dim',textContent:left}):null,[15,30,45,60,90].map(n=>item(n+' minutes',()=>{setSleep(n);toast('Pausing in '+n+' minutes')})),
    cur?.kind==='radio'?null:item(cur?.kind==='episode'?'End of this episode':'End of this song',()=>setSleep('end'),sleep==='end'?'Selected':''),
    sleep?item('Turn off',()=>setSleep(null)):null);
}
function crossfade(){
  maybePlanCrossfade();
}
