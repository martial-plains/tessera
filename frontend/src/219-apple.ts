let appleInfo=null,appleMK=null,appleAsked=false;
const appleOn=()=>!!appleInfo?.configured;
async function loadApple(){
  appleAsked=true;
  appleInfo=(await quiet('apple_info',{}))||{configured:false};
  if(page==='sources')render();
}
function loadMusicKit(){
  return new Promise((done,fail)=>{
    if(window.MusicKit)return done(true);
    document.addEventListener('musickitloaded',()=>done(true),{once:true});
    document.head.append(el('script',{src:'https://js-cdn.music.apple.com/musickit/v3/musickit.js',async:true,
      onload:()=>{if(window.MusicKit)done(true)},onerror:()=>fail(new Error('load'))}));
  });
}
async function appleStart(){
  if(!appleOn())throw new Error('off');
  await loadMusicKit();
  if(!appleMK){await MusicKit.configure({developerToken:appleInfo.token,app:{name:'Tessera',build:'1'}});appleMK=MusicKit.getInstance()}
  return appleMK;
}
async function appleSignIn(){
  try{const mk=await appleStart();await mk.authorize();toast('Signed in to Apple Music');render()}
  catch(e){toast('Could not sign in to Apple Music')}
}
const appleMatches=new Map();
function appleFor(s,again){
  const have=appleMatches.get(s.id);
  if(have===undefined){
    appleMatches.set(s.id,'busy');
    fetch('/api/apple_match/'+s.id+'?sf='+(appleMK?.storefrontId||'us')).then(r=>r.ok?r.json():null).catch(()=>null).then(d=>{appleMatches.set(s.id,d?.id||null);again()});
    return null;
  }
  return have==='busy'?null:have;
}
async function applePlay(s){
  try{
    const mk=await appleStart();
    if(!mk.isAuthorized)await mk.authorize();
    const m=await api('apple_match/'+s.id+'?sf='+(mk.storefrontId||'us'));
    if(!m)return;
    if(!m.id){toast('Apple Music does not have this song');return}
    if(typeof M!=='undefined'&&M&&!M.paused)M.pause();
    await mk.setQueue({song:m.id});await mk.play();
    appleSheet(s);
  }catch(e){toast('Could not play from Apple Music')}
}
function appleSheet(s){
  const mk=appleMK;
  const state=el('p',{className:'dim'});
  const paint=()=>{state.textContent=mk?.isPlaying?'Playing in your browser':'Paused'};
  paint();
  sheet('Apple Music',el('p',{},el('b',{textContent:s.title}),el('br'),el('span',{className:'dim',textContent:s.artist})),state,
    el('div',{className:'bar'},
      btn('Pause',async()=>{await mk.pause();paint()}),btn('Resume',async()=>{await mk.play();paint()}),btn('Stop',async()=>{await mk.stop();shut()})));
}
function appleCard(){
  if(!appleAsked)loadApple();
  const admin=canAdmin('integrations');
  if(!appleOn()&&!admin)return null;
  const token=el('input',{className:'field',type:'text',placeholder:'Paste the token made from your MusicKit key',autocomplete:'off',spellcheck:false,ariaLabel:'Developer token'});
  const signed=appleMK?.isAuthorized;
  return [heading('Plays in your browser'),
    el('div',{className:'apple'},gpanel(null,
      el('div',{className:'ahead2'},el('div',{},el('b',{textContent:'Apple Music'}),
        el('p',{className:'dim',textContent:'Plays in your browser, not through the server. Needs an Apple Developer account once, and each listener needs Apple Music.'})),
        el('span',{className:'tag'+(appleOn()?'':' warn'),textContent:appleOn()?'Browser only':'Not set up'})),
      admin?[el('label',{className:'lab inline',textContent:'Developer token'}),token,
        el('div',{className:'bar'},btn('Save token',async()=>{if(!token.value.trim()){toast('Paste the token first');return}if(await act('apple_save',{token:token.value})){toast('Token saved');loadApple()}}),
          appleOn()?btn('Remove token',async()=>{if(await act('apple_remove',{})){appleMK=null;appleMatches.clear();toast('Token removed');loadApple()}}):null)]:null,
      appleOn()?el('div',{className:'bar'},btn(signed?'Signed in to Apple Music':'Sign in to Apple Music',appleSignIn)):null))];
}
const facts={};
function artistFacts(name){
  const line=el('p',{className:'dim afacts'});
  const fill=d=>{if(d?.parts?.length){line.replaceChildren(d.parts.join(' · ')+' · ',el('span',{textContent:'From'}),' '+d.source)}};
  if(facts[name])fill(facts[name]);else if(has('Wikidata'))api('artist_facts/'+encodeURIComponent(name)).then(d=>{if(d){facts[name]=d;fill(d)}});
  return line;
}
let lbPicks;
function lbShelf(){
  if(lbPicks===undefined){lbPicks=null;quiet('lb_picks',{}).then(d=>{lbPicks=d||false;if(page==='discover')render()})}
  const d=lbPicks;
  if(!d||!d.connected||!(d.have.length||d.missing.length))return null;
  const list=d.have.map(i=>byId.get(i)).filter(Boolean);
  const left=d.total-list.length-Math.min(d.missing.length,3);
  return [heading('Picked for you by ListenBrainz'),
    el('p',{className:'dim',textContent:'Based on what you have played. Songs you own play; the rest are only listed.'}),
    list.length?el('div',{className:'ranks'},list.slice(0,6).map(s=>rankRow('',s.album||s.title,s.id,s.title,s.artist,()=>play(s,list),ib('more','More options for '+s.title,()=>songMenu(s))))):null,
    d.missing.length?el('p',{className:'dim lbmiss'},el('span',{textContent:'Not in your library'}),': '+d.missing.slice(0,3).map(m=>m.artist+', '+m.title).join(' · ')+(left>0?' · '+left+' ':''),left>0?el('span',{textContent:'more'}):null):null];
}
