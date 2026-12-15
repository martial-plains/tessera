/* ---------- Sources: everything music comes from, and where each one plays ---------- */
const SOURCE_WAY={folder:'Local',share:'Local',plex:'Server',jellyfin:'Server',subsonic:'Server',webdav:'Server',bandcamp:'Server',archive:'Stream',radio:'Stream',tunein:'Stream',sveriges:'Stream',ambient:'Made here',rss:'Stream',itunes:'Search'};
const quiet=async(path,body)=>{try{const r=await fetch('/api/'+path,{method:'POST',headers:{'X-Crate':'1'},body:JSON.stringify(body||{})});return r.ok?await r.json():null}catch{return null}};
const dayText=t=>new Date(t*1000).toLocaleDateString(LOC(),{day:'numeric',month:'short'});

ICON.ring='<circle cx="12" cy="12" r="8"/>';
let solo=null,soloHost=null,miniHost=null,soloTimer=0,fedNodes=null;
const soloLink=el('input',{className:'field',type:'text',placeholder:'https://open.spotify.com/track/…',autocomplete:'off',ariaLabel:'Spotify link'});
const hasSolo=()=>S.providers.some(p=>p.kind==='player'&&p.name==='Spotify Soloist');

async function loadSolo(){
  if(!hasSolo()){solo=null;return}
  const d=await quiet('soloist_status');
  if(d){solo=d;drawSolo()}
}
function watchSolo(){
  clearInterval(soloTimer);
  soloTimer=setInterval(()=>{if(page!=='sources'||!soloHost?.isConnected){clearInterval(soloTimer);return}if(document.activeElement!==soloLink&&document.activeElement?.type!=='range')loadSolo()},4000);
}
async function soloDo(command,extra={}){
  const d=await api('soloist_command',{command,...extra});
  if(d){solo={...solo,state:d.state};drawSolo()}
  return !!d;
}
async function soloAdmin(name,args={},say){
  const d=await api(name,args);if(!d)return false;
  if(say)toast(say);
  await load();await new Promise(r=>setTimeout(r,900));await loadSolo();if(page==='sources')render();
  return true;
}

function soloSteps(x){
  const step=(done,text,note)=>el('div',{className:'sstep'+(done?' done':'')},icon(done?'check':'ring'),el('div',{},el('b',{textContent:text}),note?el('small',{className:'dim',textContent:note}):null));
  const expiry=x.update_by?(x.update_by*1000<Date.now()?'This build has expired. Install a newer one.':'Update by about '+dayText(x.update_by)+'. Builds stop working after 90 days.'):'Builds stop working 90 days after they are made.';
  return [
    step(x.has_key||!!x.address,x.address?'Using the Soloist at '+x.address:'Soloist key saved',x.address?'Started by you, outside Tessera.':'Made with a Premium account. It stays on this server.'),
    step(x.running||(!!x.address&&x.reachable),x.expired?'Soloist has expired':x.running||x.reachable?'Soloist is running':'Soloist is stopped',x.managed?expiry:null),
    step(x.logged_in,x.logged_in?'Paired as '+x.device:'Choose “'+x.device+'” in the Spotify app',x.logged_in?null:'Open Spotify on your phone, tap the speaker icon, and pick it once.')
  ];
}
function soloNow(x){
  const st=x.state;
  const bar=(label,pic,fn)=>{const b=ib(pic,label,fn);return b};
  const playing=!!st?.playing;
  const vol=el('input',{type:'range',min:0,max:100,step:1,value:st?.volume??50,className:'vol',onchange:()=>soloDo('set_volume',{volume:+vol.value})});vol.setAttribute('aria-label','Spotify volume');
  return el('div',{className:'snow glass'},
    el('span',{className:'ptile',ariaHidden:'true'},icon('music')),
    el('div',{className:'sinfo'},el('b',{textContent:st?.title||'Nothing playing'}),
      el('small',{className:'dim',textContent:st?[st.artist,st.album].filter(Boolean).join(', ')||'Plays on this server':'Pick a song in the Spotify app, or paste a link below.'})),
    el('div',{className:'sctl'},bar('Previous song','prev',()=>soloDo('skip_prev')),
      bar(playing?'Pause':'Play',playing?'pause':'play',()=>soloDo(playing?'pause':'play')),
      bar('Next song','next',()=>soloDo('skip_next')),
      ib('shuffle','Shuffle',()=>soloDo('set_shuffle',{enabled:!st?.shuffle}),!!st?.shuffle)),
    el('label',{className:'svol'},icon('volume'),vol));
}
function drawSolo(first){
  if(miniHost?.isConnected&&solo?.state&&document.activeElement!==miniHost.box&&document.activeElement?.type!=='range')miniHost.replaceChildren(...soloMini(solo,miniHost.box));
  if(!soloHost||!first&&!soloHost.isConnected)return;
  const x=solo;
  if(!x?.configured){soloHost.replaceChildren(emptyState('music','Spotify is not set up','Spotify plays through Spotify Soloist on the computer running Tessera. It needs a Spotify Premium account once, to make a key.',S.user.admin||canAdmin('integrations')?btn('Set up Spotify',()=>spotifyForm(),'main'):null));return}
  const ready=x.logged_in&&(x.running||x.reachable);
  const warn=x.expired||x.update_by&&x.update_by*1000-Date.now()<14*864e5&&x.managed;
  const chips=[el('span',{className:'tag',textContent:'Connect only'}),
    x.expired?el('span',{className:'tag warn',textContent:'Build expired'}):x.managed&&x.update_by?el('span',{className:'tag'+(warn?' warn':''),textContent:'Update by '+dayText(x.update_by)}):null,
    x.stopped?el('span',{className:'tag warn',textContent:'Stopped with an error'}):null];
  const admin=S.user.admin||canAdmin('integrations');
  soloHost.replaceChildren(...[
    el('div',{className:'shead2'},el('span',{className:'ptile',ariaHidden:'true'},icon('music')),
      el('div',{className:'grow'},el('b',{textContent:'Spotify'}),el('small',{className:'dim',textContent:ready?'On '+x.device+', this server’s speakers':x.running||x.reachable?'Waiting to be paired':'Soloist is not running'})),
      el('div',{className:'chips2'},chips)),
    ready?[soloNow(x),el('form',{className:'slink',onsubmit:e=>{e.preventDefault();playLink(soloLink)}},
      soloLink,btn('Play on server',()=>{},'')),
      el('p',{className:'dim note',textContent:'Spotify plays through this server’s speakers, not in your browser, so it does not mix with the rest of your queue.'})]:el('div',{className:'ssteps'},soloSteps(x)),
    admin?el('div',{className:'bar sbar'},
      x.managed?(x.running?btn('Stop Soloist',()=>soloAdmin('soloist_stop',{},'Soloist stopped')):btn('Start Soloist',()=>soloAdmin('soloist_start',{},'Starting Soloist…'),'main')):null,
      btn('Settings',()=>spotifyForm(null,x))):null].flat(Infinity).filter(Boolean));
  const submit=soloHost.querySelector('.slink .btn');if(submit)submit.type='submit';
}
function spotifyForm(back,x){
  const old=x||solo||{};
  const device=input('Speaker name','Kitchen speaker',old.device||'Tessera');
  const binary=input('Path to Soloist','/opt/soloist/soloist',old.binary||'');
  const key=input('Soloist key',old.has_key?'Saved. Leave empty to keep it':'Paste the key','',true);
  const address=input('Address of a Soloist that is already running (optional)','127.0.0.1:9090',old.address||'');
  const auto=el('input',{type:'checkbox',checked:!!old.auto});auto.setAttribute('aria-label','Start Soloist when Tessera starts');
  const autoRow=el('label',{className:'lab inline'},auto,'Start Soloist when Tessera starts');
  form('Spotify',back||null,'music','Soloist is Spotify’s own program for playing on a computer with no screen. Make a key at Spotify for Developers, under Spotify Soloist (needs Premium once), then download Soloist for this computer. Tessera cannot include it for you.',
    [device,binary,key,address],{saveText:'Save',more:autoRow,
    save:async()=>{const ok=await act('soloist_save',{device:device.value,binary:binary.value,key:key.value,address:address.value,auto:auto.checked});if(ok){await loadSolo();if(page==='sources')render()}return ok},
    remove:old.configured?()=>{if(confirm('Remove Spotify from Tessera? Soloist itself is not deleted.')){shut();soloAdmin('soloist_remove',{},'Spotify removed')}}:null});
}

const SRC_NOTE={folder:'Folder',share:'Drive',plex:'Plex',jellyfin:'Jellyfin',subsonic:'Subsonic',webdav:'WebDAV',bandcamp:'Bandcamp',archive:'Internet Archive'};
function sourceCard(x){
  const t=MUSIC[x.type]||{icon:'music',name:'Source'};
  const sub=x.single?'On':songsFrom(x.source);
  return el('button',{type:'button',className:'srccard glass',onclick:()=>musicForm(x.type,x)},
    el('div',{className:'sname'},icon(t.icon),el('b',{textContent:x.name})),
    el('small',{className:'dim'},el('span',{className:'dot good',ariaHidden:'true'}),sub),
    el('span',{className:'tag',textContent:SOURCE_WAY[x.type]||'Source'}));
}
function sourcesPage(){
  if(fedNodes===null){fedNodes=[];quiet('fed_connected').then(d=>{fedNodes=d?.nodes||[];if(page==='sources')render()})}
  const list=sources();
  const cards=list.map(sourceCard);
  for(const r of (S.remotes||[]).filter(r=>r.kind==='Add-on'))cards.push(el('button',{type:'button',className:'srccard glass',onclick:()=>document.querySelector('.addons')?.scrollIntoView({behavior:'smooth',block:'center'})},el('div',{className:'sname'},icon('plug'),el('b',{textContent:r.user})),
    el('small',{className:'dim'},el('span',{className:'dot good',ariaHidden:'true'}),songsFrom('remote:'+r.id)),el('span',{className:'tag',textContent:'Add-on'})));
  if(S.stations?.length)cards.push(el('button',{type:'button',className:'srccard glass',onclick:()=>go('radio')},el('div',{className:'sname'},icon('radio'),el('b',{textContent:'Radio stations'})),
    el('small',{className:'dim'},el('span',{className:'dot good',ariaHidden:'true'}),plural(S.stations.length,'station')),el('span',{className:'tag',textContent:'Stream'})));
  cards.push(el('button',{type:'button',className:'srccard glass',onclick:()=>{go('settings');drill('federation')}},el('div',{className:'sname'},icon('servers'),el('b',{textContent:'Other servers'})),
    el('small',{className:'dim'},el('span',{className:'dot '+(fedNodes.length?'good':''),ariaHidden:'true'}),fedNodes.length?fedNodes.length+' connected':'None connected'),el('span',{className:'tag',textContent:'Federation'})));
  soloHost=el('section',{className:'spotify glass'});
  if(hasSolo()){drawSolo(true);loadSolo();watchSolo()}else{solo=null;drawSolo(true)}
  return [pageHead('sources','Sources','Everything your music comes from, and where each source plays.',btn('Add source',addMusic,'main')),
    heading('Plays in Tessera'),el('div',{className:'srcgrid'},cards),
    heading('Plays on this server'),soloHost,
    appleCard(),
    canAdmin('integrations')?addonsSection():[heading('Other services'),
    el('div',{className:'srcnote glass'},icon('integrations'),el('div',{},el('b',{textContent:'Tidal, Qobuz and YouTube Music are not built in'}),
      el('p',{className:'dim',textContent:'They only work through unofficial access that breaks when the service changes and can go against its terms. If you run Navidrome or Jellyfin, add that above. Bandcamp works through the Subsonic login on its Fan Settings page.'})))]];
}

const playLink=async box=>{if(!box.value.trim()){toast('Paste a Spotify link first');return}if(await soloDo('play',{uri:box.value.trim()}))box.value=''};
const soloMini=(x,box)=>[soloNow(x),el('form',{className:'slink',onsubmit:e=>{e.preventDefault();playLink(box)}},
  box,el('button',{type:'submit',className:'btn',textContent:'Play on server'})),
  el('p',{className:'dim note',textContent:'Plays through this server’s speakers, not in your browser.'})];
const linkBox=()=>el('input',{className:'field',type:'text',placeholder:'https://open.spotify.com/track/…',autocomplete:'off',ariaLabel:'Spotify link'});
async function spotifyControl(){
  sheet('Spotify on this server',el('p',{className:'dim',textContent:'Looking…'}));
  const d=await api('soloist_status',{});if(!d||$('#shade').hidden)return;
  solo=d;
  if(!d.logged_in){sheet('Spotify on this server',el('div',{className:'ssteps'},soloSteps(d)));return}
  const hold=el('div'),box=linkBox();hold.replaceChildren(...soloMini(solo,box));miniHost=hold;hold.dataset.box='1';hold.box=box;
  sheet('Spotify on this server',hold);
}

const spotifyLinks=new Map();
function songSources(s,again){
  if(s.remote)return null;
  const rows=[];
  if(S.server.federation==='on'){
    const found=remoteLookup('tracks',s.title,again);
    for(const sv of found||[])for(const r of (sv.results||[]).filter(x=>x.src&&normText(x.title)===normText(s.title)&&(!s.artist||normText(x.artist)===normText(s.artist))).slice(0,1))
      rows.push(item('On '+(sv.name||'another server'),()=>{shut();playRemote(r,sv.name||'Another server',[r],sv.node_id)},String(r.format||'').toUpperCase()||'Plays here'));
  }
  if(appleOn()){
    const id=appleFor(s,again);
    if(id)rows.push(item('Apple Music',()=>{shut();applePlay(s)},'Plays in your browser'));
  }
  if(hasSolo()||canAdmin('library')){
    const have=spotifyLinks.get(s.id);
    if(have===undefined){spotifyLinks.set(s.id,'busy');quiet('song_spotify',{id:s.id}).then(d=>{spotifyLinks.set(s.id,d?.uri||null);again()})}
    else if(have&&have!=='busy'){
      if(hasSolo())rows.push(item('Spotify',async()=>{shut();if(await soloDo('play',{uri:have}))toast('Playing on the server')},'Plays on server'));
      if(canAdmin('library'))rows.push(item('Change the Spotify link…',()=>spotifyLinkFor(s,have,again),''));
    }else if(have===null&&canAdmin('library')&&hasSolo())rows.push(item('Add a Spotify link…',()=>spotifyLinkFor(s,'',again),''));
  }
  return rows.length?[group('Also plays from'),rows]:null;
}
async function spotifyLinkFor(s,old,again){
  const text=prompt('Paste a Spotify link to “'+s.title+'”. Leave empty to remove it.',old?'https://open.spotify.com/track/'+old.split(':').pop():'');
  if(text===null)return;
  if(await act('song_spotify_set',{id:s.id,link:text})){spotifyLinks.delete(s.id);again()}
}
