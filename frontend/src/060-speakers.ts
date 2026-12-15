/* ---------- Home Assistant speakers ---------- */
class Speaker extends EventTarget{
  constructor(){super();this.entity=null;this.entities=[];this.name='';this.paused=true;this.loop=false;this.playbackRate=1;this.volume=1;this.level=null;
    this.classList={toggle(){},remove(){},add(){},contains:()=>false};this.url='';this.sent=false;this.at=0;this.since=0;this.duration=NaN;this.heard=false;this.turn=0}
  set src(v){this.url=v;this.sent=false;this.at=0;this.heard=false;this.paused=true}
  get src(){return this.url}
  set onloadedmetadata(f){this.resumeAt=null;if(f)f()}
  get currentTime(){return this.paused?this.at:this.at+(Date.now()-this.since)/1000}
  set currentTime(t){this.at=Math.max(0,t);this.since=Date.now();if(this.sent&&!this.paused)this.control('seek',this.at);else this.resumeAt=this.at}
  fire(name){this.dispatchEvent(new Event(name))}
  async control(action,value){const all=await Promise.all((this.entities.length?this.entities:[this.entity]).map(entity=>api('player_control',{entity,action,value})));return all[0]}
  async play(){
    const turn=++this.turn;
    if(!this.sent){
      const m=meta(),v=song()?.versions.find(v=>v.id===cur.version);
      this.duration=cur.kind==='song'?song()?.duration||NaN:this.url.startsWith('/ambient/')?600:NaN;
      const body={src:this.url,title:m?m.title+' - '+m.sub:'',format:v?.format||(this.url.endsWith('.wav')?'wav':'mp3')};
      const sent=await Promise.all((this.entities.length?this.entities:[this.entity]).map(entity=>api('player_play',{...body,entity})));const ok=sent[0]&&sent.some(Boolean);
      if(!ok||turn!==this.turn)return;
      this.sent=true;if(this.resumeAt){await this.control('seek',this.resumeAt);this.at=this.resumeAt;this.resumeAt=null}
    }else if(!await this.control('play'))return;
    this.paused=false;this.since=Date.now();this.fire('play');
  }
  pause(){if(this.paused)return;this.at=this.currentTime;this.paused=true;this.turn++;if(this.sent)this.control('pause');this.fire('pause')}
  removeAttribute(){if(this.sent)this.control('stop');this.sent=false;this.paused=true;this.url='';this.turn++}
  async poll(){
    if(M!==this||!this.sent)return;
    const turn=this.turn,d=await api('player_status',{entity:this.entity});if(!d||turn!==this.turn||M!==this)return;
    if(d.volume!=null)this.level=d.volume;
    if(d.state==='playing'){
      this.heard=true;
      if(d.position!=null){this.at=d.position+(d.updated?Math.max(0,(Date.now()-Date.parse(d.updated))/1000):0);this.since=Date.now()}
      if(this.paused){this.paused=false;this.since=Date.now();this.fire('play')}
    }else if(this.heard&&!this.paused){
      const done=isFinite(this.duration)&&this.currentTime>=this.duration-8;
      if(done&&d.state!=='buffering'){this.heard=false;this.paused=true;this.sent=false;this.fire('ended')}
      else if(d.state==='paused'||d.state==='idle'){this.at=this.currentTime;this.paused=true;this.fire('pause')}
    }
  }
}
const speaker=new Speaker();
setInterval(()=>speaker.poll(),2500);
setInterval(()=>{if(M===speaker&&!speaker.paused)speaker.fire('timeupdate')},500);
function useOutput(players){
  const list=!players?[]:Array.isArray(players)?players:[players],player=list[0];
  const was=cur,at=cur?M.currentTime:0;
  savePlace();stopFade();M.pause();M.removeAttribute('src');
  if(player){speaker.entity=player.entity;speaker.entities=list.map(p=>p.entity);speaker.name=list.map(p=>p.name).join(' + ');speaker.level=null;M=speaker}else{speaker.entity=null;speaker.entities=[];M=media[0]}
  shut();
  if(was?.kind==='song')play(byId.get(was.id),null,null,at);
  else if(was?.kind==='episode')playEpisode({...was.episode,position:at},was.show);
  else if(was?.kind==='radio')playStation(was.station);
  toast(player?'Playing on '+speaker.name:'Playing on this device');
}
async function chooseOutput(){
  const choose=(name,player,on,note)=>item(name,()=>useOutput(player),on?'Selected':note||'');
  const spotify=()=>hasSolo()?item('Spotify on this server',()=>spotifyControl(),'Remote'):null;
  if(!may('speakers')){
    sheet('Play on',choose('This device',null,M!==speaker),
      el('p',{className:'dim',textContent:'Speaker playback is disabled by the server admin.'}));
    return;
  }
  if(!hasHome()&&!hasDlna()&&!hasCast()){
    sheet('Play on',choose('This device',null,M!==speaker),spotify(),
      hasSolo()?null:el('p',{className:'dim',textContent:'No speakers configured. Add Home Assistant, DLNA or Chromecast in Settings > Players to see available speakers.'}));
    return;
  }
  sheet('Play on',choose('This device',null,M!==speaker),el('p',{className:'dim',textContent:'Looking for speakers…'}));
  const d=await api('players',{});if(!d||$('#shade').hidden)return;
  const picked=new Set(M===speaker?speaker.entities:[]);
  const draw=()=>{
    const rows=d.players.map(p=>{
      const on=picked.has(p.entity),b=el('button',{type:'button',className:'item',onclick:()=>{on?picked.delete(p.entity):picked.add(p.entity);draw()}},el('span',{className:'grow'},el('span',{textContent:p.name}),el('small',{className:'dim',textContent:p.kind||(p.music_assistant?'Music Assistant':'Home Assistant')})),(()=>{const sw=el('span',{className:'switch'},el('i'));sw.setAttribute('role','switch');sw.setAttribute('aria-checked',String(on));sw.setAttribute('aria-label',p.name);return sw})());
      return b});
    const chosen=d.players.filter(p=>picked.has(p.entity));
    const same=M===speaker&&chosen.length===speaker.entities.length&&chosen.every(p=>speaker.entities.includes(p.entity));
    sheet('Play on',choose('This device',null,M!==speaker&&!chosen.length),spotify(),rows,
      d.players.length?null:el('p',{className:'dim',textContent:'No speakers answered. Check that they are on and on the same network.'}),
      chosen.length>1?el('p',{className:'dim',textContent:'They start together, but are not kept in sync to the exact moment.'}):null,
      chosen.length&&!same?btn(chosen.length===1?'Play on '+chosen[0].name:'Play on '+chosen.length+' speakers',()=>useOutput(chosen)):null);
  };
  draw();
}

for(const m of [...media,speaker,plain]){
  m.addEventListener('seeked',()=>{if(m===M)tick(true)});
  m.addEventListener('timeupdate',()=>{
    if(m!==M)return;tick();
    if(cur?.kind==='episode'){if(Date.now()-saved>10000){savePlace();savePlayer(true)} else savePlayer(); return}
    if(cur?.kind!=='song'){savePlayer();return}
    savePlayer();
    if(!counted&&M.currentTime>Math.min(30,M.duration/2)){counted=true;const s=song();if(s){s.plays=(s.plays||0)+1;s.last_played=Math.floor(Date.now()/1000)}if(s?.remote)api('scrobble_remote',{title:s.title,artist:s.artist,album:s.album});else api('played',{id:cur.id})}
    crossfade();
  });
  for(const ev of ['play','pause'])m.addEventListener(ev,()=>{
    if(m!==M)return;
    if(ev==='play' && m!==speaker){
      const src=m.currentSrc||m.src||'';
      if(src.startsWith('/')||src.startsWith(location.origin)||src.startsWith('blob:')) attachAnalyser(m);
    }
    drawControls();drawMini();if(ev==='pause')savePlace(M.ended);savePlayer(true); startCoverViz();
  });
  m.addEventListener('seeked',()=>{if(m!==M)return;
    if(xfState.active) stopFade(true);
    lineAt=-1;tick(true);drawWave();savePlayer(true); if(cur?.kind==='song') scheduleCrossfadeSoon();
  });
  m.addEventListener('ended',()=>{
    if(m!==M){
      if(xfState.active && xfState.active.outgoing===m) completeCrossfade();
      return;
    }
    if(party){if(m===M&&!party.ended){party.ended=true;partyCommand('party_ended',{index:party.room.index})}return}
    if(sleep==='end'){sleep=null;if(cur?.kind==='episode')savePlace(true);drawControls();return}
    if(cur?.kind==='radio'&&cur.station.url.startsWith('/ambient/')){M.sent=false;M.play();return}
    if(cur?.kind==='episode'){savePlace(true);return}
    if(P.repeat==='one'){M.currentTime=0;M.play();return}
    if(xfState.active){ completeCrossfade(); return; }
    const s=upcoming();if(s)play(s); else { savePlayer(true); drawControls(); }
  });
}
