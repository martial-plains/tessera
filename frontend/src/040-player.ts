/* ---------- Player ---------- */
const media=[$('#va'),$('#vb')];let M=media[0];
const plain=$('#vc'),isLocalSrc=u=>u.startsWith('/')||u.startsWith(location.origin)||u.startsWith('blob:');
for(const deck of media){
  deck.addEventListener('error',()=>{
    const source=deck.currentSrc||deck.src||'';
    api('stream_report',{source:source.slice(0,200),detail:'Browser playback failed: '+(deck.error?.message||'media error')});
  });
}
let eqIn=null, eqNodes=[], eqPre=null, monoNode=null, limiter=null;
let audioCtx=null, analyser=null, vizDelay=null, vizFreq=null, vizTime=null, vizSrcs=new Map();
const EQ_TYPES={bell:['Bell','peaking'],lowshelf:['Low shelf','lowshelf'],highshelf:['High shelf','highshelf'],lowcut:['Low cut','highpass'],highcut:['High cut','lowpass'],notch:['Notch','notch']};
const EQ_COLORS=['#8e8e93','#ff6b6b','#ffa94d','#ffd43b','#69db7c','#38d9a9','#4dabf7','#b197fc'];
const EQ_BASE=[{on:false,type:'lowcut',f:30,g:0,q:.71},{on:true,type:'lowshelf',f:100,g:0,q:.71},{on:true,type:'bell',f:250,g:0,q:1},{on:true,type:'bell',f:800,g:0,q:1},
  {on:true,type:'bell',f:2500,g:0,q:1},{on:true,type:'bell',f:6000,g:0,q:1},{on:true,type:'highshelf',f:10000,g:0,q:.71},{on:false,type:'highcut',f:18000,g:0,q:.71}];
const eqMake=(gains,over={})=>EQ_BASE.map((b,i)=>({...b,...(i>=1&&i<=6?{g:gains[i-1]||0}:{}),...(over[i]||{})}));
const EQ_PRESETS={flat:['Flat',eqMake([0,0,0,0,0,0])],bass:['Bass boost',eqMake([6,4,1,0,0,0])],treble:['Treble boost',eqMake([0,0,0,1,3,5])],
  vocal:['Vocal',eqMake([-2,-2,1,3,2,-1])],night:['Late night',eqMake([-3,0,2,2,0,-3],{0:{on:true,f:40}})],rock:['Rock',eqMake([4,1,-2,2,3,4])]};
const eqBands=()=>{const b=P.eqb;return Array.isArray(b)&&b.length===8?b.map(x=>({...x})):EQ_BASE.map(x=>({...x}))};
const eqShaped=b=>b.type==='bell'||b.type==='lowshelf'||b.type==='highshelf';
function applySound(){
  if(!audioCtx||!eqNodes.length)return;
  const t=audioCtx.currentTime,on=P.eqOn!==false,bands=eqBands();
  eqNodes.forEach((n,i)=>{
    const b=bands[i],live=on&&b.on;
    n.type=live?EQ_TYPES[b.type][1]:'peaking';
    n.frequency.setTargetAtTime(b.f,t,.02); n.Q.setTargetAtTime(b.q,t,.02);
    n.gain.setTargetAtTime(live&&eqShaped(b)?b.g:0,t,.03);
  });
  const boost=on?Math.max(0,...bands.filter(b=>b.on&&eqShaped(b)).map(b=>b.g)):0;
  eqPre.gain.setTargetAtTime(P.noclip!==false?Math.pow(10,-boost/20):1,t,.05);
  monoNode.channelCount=P.mono?1:2;
  const lim=P.noclip!==false;
  limiter.threshold.value=lim?-1:0; limiter.knee.value=0; limiter.ratio.value=lim?20:1; limiter.attack.value=.003; limiter.release.value=.12;
}
function eqBandDb(b,f,fs=48000){
  const w0=2*Math.PI*b.f/fs,cw=Math.cos(w0),sw=Math.sin(w0),A=Math.pow(10,b.g/40),al=sw/(2*b.q);
  let b0,b1,b2,a0,a1,a2;
  switch(b.type){
    case 'bell':b0=1+al*A;b1=-2*cw;b2=1-al*A;a0=1+al/A;a1=-2*cw;a2=1-al/A;break;
    case 'notch':b0=1;b1=-2*cw;b2=1;a0=1+al;a1=-2*cw;a2=1-al;break;
    case 'lowcut':b0=(1+cw)/2;b1=-(1+cw);b2=(1+cw)/2;a0=1+al;a1=-2*cw;a2=1-al;break;
    case 'highcut':b0=(1-cw)/2;b1=1-cw;b2=(1-cw)/2;a0=1+al;a1=-2*cw;a2=1-al;break;
    default:{const k=2*Math.sqrt(A)*al,hi=b.type==='highshelf',s=hi?1:-1;
      b0=A*((A+1)+s*(A-1)*cw+k);b1=-2*s*A*((A-1)+s*(A+1)*cw);b2=A*((A+1)+s*(A-1)*cw-k);
      a0=(A+1)-s*(A-1)*cw+k;a1=2*s*((A-1)-s*(A+1)*cw);a2=(A+1)-s*(A-1)*cw-k}
  }
  const w=2*Math.PI*f/fs,c1=Math.cos(w),s1=Math.sin(w),c2=Math.cos(2*w),s2=Math.sin(2*w);
  const nr=b0+b1*c1+b2*c2,ni=-(b1*s1+b2*s2),dr=a0+a1*c1+a2*c2,di=-(a1*s1+a2*s2);
  return 10*Math.log10((nr*nr+ni*ni)/(dr*dr+di*di));
}
const loudCache=new Map();
function applyLoudness(m,info){
  const n=vizSrcs.get(m)?._rg; if(!n||!audioCtx)return;
  const mode=P.level||'track';
  let db=0;
  if(mode!=='off'&&info&&info.source!=='none'&&info.source!=='pending'){
    db=Number((mode==='album'&&info.album!=null?info.album:info.track)||0);
    if(P.noclip!==false&&info.peak>0)db=Math.min(db,-20*Math.log10(info.peak));
    db=Math.max(-18,Math.min(12,db));
  }
  n.gain.setTargetAtTime(Math.pow(10,db/20),audioCtx.currentTime,.05);
}
async function loudnessFor(m,fileId){
  m._loudFor=fileId;
  if(!fileId||(P.level||'track')==='off'){applyLoudness(m,null);return}
  let info=loudCache.get(fileId);
  if(!info){
    info=await fetch('/api/loudness/'+fileId).then(r=>r.ok?r.json():{source:'none'}).catch(()=>({source:'none'}));
    if(loudCache.size>500)loudCache.clear();
    loudCache.set(fileId,info);
  }
  if(m._loudFor===fileId)applyLoudness(m,info);
}
function ensureAnalyser(){
  const C=window.AudioContext||window.webkitAudioContext; if(!C) return null;
  if(!audioCtx){ audioCtx=new C(); analyser=audioCtx.createAnalyser(); analyser.fftSize=1024; analyser.smoothingTimeConstant=.18; analyser.minDecibels=-95; analyser.maxDecibels=-10; vizDelay=audioCtx.createDelay(1); vizDelay.connect(analyser);
    eqIn=audioCtx.createGain(); eqPre=audioCtx.createGain(); monoNode=audioCtx.createGain(); monoNode.channelCountMode='explicit'; monoNode.channelCount=2; monoNode.channelInterpretation='speakers';
    limiter=audioCtx.createDynamicsCompressor();
    eqNodes=EQ_BASE.map(b=>{const n=audioCtx.createBiquadFilter(); n.type='peaking'; n.frequency.value=b.f; n.Q.value=b.q; n.gain.value=0; return n});
    let last=eqIn; for(const n of eqNodes){ last.connect(n); last=n }
    last.connect(eqPre); eqPre.connect(monoNode); monoNode.connect(limiter); limiter.connect(audioCtx.destination); limiter.connect(vizDelay);
    applySound(); vizFreq=new Uint8Array(analyser.frequencyBinCount); vizTime=new Uint8Array(analyser.fftSize); }
  if(audioCtx.state==='suspended') audioCtx.resume().catch(()=>{});
  return analyser;
}
function attachAnalyser(m){
  if(!m || m===speaker) return;
  const srcUrl=m.currentSrc||m.src||'';
  if(srcUrl && !(srcUrl.startsWith('/') || srcUrl.startsWith(location.origin) || srcUrl.startsWith('blob:'))) return;
  const a=ensureAnalyser(); if(!a) return;
  try{
    ensureAudioGraph(); // routes through gain/filter -> analyser (single connection)
    if(audioCtx.state==='suspended') audioCtx.resume().catch(()=>{});
  }catch(e){ /* cross-origin/tainted media cannot be analysed */ }
}
function syncVizDelay(){
  if(!audioCtx||!vizDelay) return;
  const lag=Math.min(.5,Math.max(0,(audioCtx.outputLatency||0)+(audioCtx.baseLatency||0)));
  try{ vizDelay.delayTime.setTargetAtTime(lag,audioCtx.currentTime,.25) }catch{}
}
function readVizAudio(){
  if(M===speaker||M.paused||!coverVizOn()) return null;
  const srcUrl=M.currentSrc||M.src||'';
  const local=srcUrl.startsWith('/')||srcUrl.startsWith(location.origin)||srcUrl.startsWith('blob:');
  if(local) attachAnalyser(M);
  if(!analyser||!vizFreq||!audioCtx) return null;
  syncVizDelay();
  if(audioCtx.state==='suspended'){ audioCtx.resume().catch(()=>{}); return null; }
  try{ analyser.getByteFrequencyData(vizFreq); analyser.getByteTimeDomainData(vizTime); return {freq:vizFreq,time:vizTime}; }catch{ return null; }
}
let queue=[],order=[],index=-1,cur=null,counted=false,fading=null,saved=0,playStateTimer=0;
let playbackDeviceId='',playbackDeviceName='',playbackOwner=false,playbackClaimPending=false,sharedPlayback=null,playbackPollTimer=0,playbackWriteTimer=0,playbackSyncSeq=0,lastCommandId=0,lastCommandAck=null,remoteMiniKey='';
const song=()=>cur&&cur.kind==='song'?byId.get(cur.id):null;
function deviceIdForUser(){
  const key='crate-device:'+S.user.id;
  try{
    let id=sessionStorage.getItem(key);
    if(!id){id=crypto.randomUUID?.()||('d'+Math.random().toString(36).slice(2)+Date.now().toString(36));sessionStorage.setItem(key,id)}
    return id;
  }catch{return 'd'+Math.random().toString(36).slice(2)+Date.now().toString(36)}
}
function deviceName(){
  const ua=navigator.userAgent;
  const platform=/iPhone/i.test(ua)?'iPhone':
    /iPad/i.test(ua)||(/Macintosh/i.test(ua)&&navigator.maxTouchPoints>1)?'iPad':
    /Android/i.test(ua)?(/Mobile/i.test(ua)?'Android phone':'Android tablet'):
    /Macintosh|Mac OS X/i.test(ua)?'Mac':
    /Windows/i.test(ua)?'Windows PC':
    /CrOS/i.test(ua)?'Chromebook':
    /Linux/i.test(ua)?'Linux PC':'device';
  const browser=/Firefox\//i.test(ua)?'Firefox':
    /Edg\//i.test(ua)?'Edge':
    /CriOS|Chrome\//i.test(ua)?'Chrome':
    /Safari\//i.test(ua)?'Safari':'Browser';
  return `${browser} tab on ${platform}`;
}
async function playbackRequest(path,body){
  const r=await fetch('/api/'+path,body===undefined?{cache:'no-store'}:{
    method:'POST',headers:{'X-Crate':'1','Content-Type':'application/json'},body:JSON.stringify(body)
  }).catch(()=>null);
  if(!r?.ok)return null;
  return r.json().catch(()=>null);
}
function playbackSnapshot(){
  return {player:P.player||null,playing:!!cur&&!M.paused,device_name:playbackDeviceName};
}
function syncPlayback(claim=false){
  if(!playbackDeviceId||!S.user?.id)return Promise.resolve(null);
  const seq=++playbackSyncSeq;
  return playbackRequest('playback_sync',{device:playbackDeviceId,state:playbackSnapshot(),claim,command_ack:lastCommandAck})
    .then(d=>{
      if(seq!==playbackSyncSeq)return d;
      if(d){
        sharedPlayback=d;
        if(d.accepted===false&&d.device!==playbackDeviceId&&!playbackClaimPending){playbackOwner=false;yieldLocalPlayback();drawMini()}
        if(claim&&d.accepted!==false)playbackClaimPending=false;
      }
      return d;
    });
}
function schedulePlaybackSync(force=false,claim=false){
  clearTimeout(playbackWriteTimer);
  if(!playbackOwner)return;
  claim=claim||playbackClaimPending;
  if(force){syncPlayback(claim);return}
  playbackWriteTimer=setTimeout(()=>syncPlayback(claim),900);
}
function claimPlayback(){playbackOwner=true;playbackClaimPending=true}
function sharedPlayer(){
  const state=sharedPlayback?.state;
  return state?.player||null;
}
function remotePlaybackCommand(command,value){
  if(!sharedPlayback?.device)return;
  playbackRequest('playback_command',{device:sharedPlayback.device,command,value}).then(d=>{
    if(d){sharedPlayback=d;drawMini()}
    else toast('The active player is no longer available.');
  });
}
function yieldLocalPlayback(){
  if(!cur)return;
  try{M.pause()}catch{}
  if(M===speaker)speaker.control('pause');
  media.forEach(m=>{try{m.pause();m.removeAttribute('src');m.load()}catch{}});
  cur=null;queue=[];order=[];index=-1;xfState.active=null;xfState.planned=null;
  closeNow();
}
async function pollPlayback(){
  clearTimeout(playbackPollTimer);
  if(!playbackDeviceId||!S.user?.id)return;
  const d=await playbackRequest('playback');
  if(d){
    sharedPlayback=d;
    if(d.device===playbackDeviceId){
      playbackOwner=true;
      syncPlayback(playbackClaimPending);
      const id=d.command_id||0;
      if(id>lastCommandId&&d.command){
        lastCommandId=id;
        const c=d.command;
        if(c.action==='play')togglePlayback(true);
        else if(c.action==='pause')togglePlayback(false);
        else if(c.action==='toggle')toggle();
        else if(c.action==='seek'&&Number.isFinite(c.value))M.currentTime=Math.max(0,c.value);
        else if(c.action==='next')skip(1);
        else if(c.action==='previous')skip(-1);
        else if(c.action==='stop')stop();
        lastCommandAck=id;
        savePlayer(true);
        syncPlayback();
      }
    }else if(playbackClaimPending){
      syncPlayback(true,true);
    }else{
      if(playbackOwner||cur)yieldLocalPlayback();
      playbackOwner=false;
      lastCommandId=d.command_id||0;
      drawMini();
    }
  }
  playbackPollTimer=setTimeout(pollPlayback,1800);
}
function togglePlayback(playing){
  if(!cur)return;
  if(playing&&!M.paused)return;
  if(!playing&&M.paused)return;
  toggle();
}
async function takeOverPlayback(){
  const p=sharedPlayer();if(!p)return;
  const snapshot={...p};
  if(sharedPlayback.state.playing&&snapshot.at)snapshot.t=Math.max(0,(+snapshot.t||0)+(Date.now()-snapshot.at)/1000);
  P.player=snapshot;claimPlayback();lastCommandId=sharedPlayback.command_id||0;
  restorePlayer(snapshot,true);
  await syncPlayback(true,true);
  drawMini();
}
function savePlayer(force,claim=false){
  if(!S.user?.id) return;
  clearTimeout(playStateTimer);
  const write=()=>{
    if(!cur){ delete P.player; pref(); schedulePlaybackSync(true); return; }
    const t=M===speaker?(speaker.currentTime||0):(M.currentTime||0);
    const base={kind:cur.kind,t:Math.max(0,t||0),at:Date.now(),queue:queue.slice(),order:order.slice(),index};
    base.remote=queue.filter(id=>remoteSongs.has(id)).map(id=>remoteSongs.get(id));
    if(cur.kind==='song') base.cur={kind:'song',id:cur.id,version:cur.version};
    else if(cur.kind==='episode') base.cur={kind:'episode',show:cur.show,speed:cur.speed||1,episode:{id:cur.episode.id,url:cur.episode.url,title:cur.episode.title,video:!!cur.episode.video,seconds:cur.episode.seconds||0,position:Math.max(0,t||0),played:!!cur.episode.played,feed:cur.episode.feed,image:cur.episode.image||''}};
    else if(cur.kind==='radio') base.cur={kind:'radio',station:{...cur.station}};
    P.player=base; pref();schedulePlaybackSync(force,claim);
  };
  if(force) return write();
  playStateTimer=setTimeout(write,400);
}
function clearPlayer(claim=false){ clearTimeout(playStateTimer); delete P.player; pref(); schedulePlaybackSync(true,claim); }
function restorePlayer(p=P.player,autoplay=false){
  if(!p||!p.cur) return;
  for(const r of Array.isArray(p.remote)?p.remote:[]){if(r&&r.remote&&String(r.id).startsWith('r:')&&r.versions?.[0]?.src?.startsWith('/fedaudio/')){remoteSongs.set(r.id,r);byId.set(r.id,r)}}
  queue=Array.isArray(p.queue)?p.queue.filter(id=>byId.has(id)):[];
  order=Array.isArray(p.order)?p.order.filter(id=>byId.has(id)):[];
  index=Number.isInteger(p.index)?p.index:-1;
  const t=Math.max(0,+p.t||0);
  if(p.cur.kind==='song'){
    const s=byId.get(p.cur.id); if(!s) {clearPlayer(); return;}
    let v=s.versions.find(v=>v.id===p.cur.version)||pick(s);
    if(v&&isVideo(v)&&M===media[0]){/* keep */} 
    if(!v){clearPlayer(); return;}
    if(!queue.includes(s.id)){queue=[s.id];order=[s.id];index=0;}
    if(index<0||index>=queue.length) index=Math.max(0,queue.indexOf(s.id));
    cur={kind:'song',id:s.id,version:v.id}; counted=t>30;
    start('/audio/'+v.id,isVideo(v),t,autoplay);
  } else if(p.cur.kind==='episode' && p.cur.episode?.url){
    const e={...p.cur.episode,position:t}; cur={kind:'episode',episode:e,show:p.cur.show||e.title||'Podcast',speed:p.cur.speed||1}; queue=[]; order=[]; index=-1;
    start(e.url,!!e.video,t,autoplay);
  } else if(p.cur.kind==='radio' && p.cur.station?.url){
    cur={kind:'radio',station:p.cur.station}; queue=[]; order=[]; index=-1;
    start(cur.station.url,false,0,autoplay);
  } else { clearPlayer(); return; }
  showNow(); render();
}
const canFade=(()=>{probe.volume=.5;return probe.volume===.5})();  // iPhones do not let a page set volume
