/* ---------- Other servers: browse and play what connected servers share ---------- */
ICON.servers='<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>';
let srv={people:null,pbusy:false,handle:'',err:''};
function remoteSong(t,server,node){
  const fid=String(t.src||'').split('/').pop();
  const id='r:'+(node||'')+':'+fid;
  let s=remoteSongs.get(id);
  if(!s){s={id,title:t.title,artist:t.artist||'',album:t.album||'',duration:t.seconds||0,remote:true,server,in_library:false,disliked:false,plays:0,
    versions:[{id,format:String(t.format||'MP3').toUpperCase(),src:t.src}]};remoteSongs.set(id,s)}
  byId.set(id,s);return s;
}
function playRemote(t,server,list,node){
  if(party){toast('Listening parties play songs from this server. Leave the party to play this.');return}
  const all=(list||[t]).filter(x=>x.src).map(x=>remoteSong(x,server,node));
  const s=remoteSong(t,server,node);
  if(!pick(s)){toast('This browser cannot play that format.');return}
  P.shuffle=false;play(s,all);
}
function remoteRow(t,server,list,node){
  const s=remoteSong(t,server,node);
  return el('div',{className:'row'},art(t.album||t.title),
    el('button',{type:'button',className:'grow',onclick:()=>playRemote(t,server,list,node)},el('div',{className:'name',textContent:t.title}),
      el('div',{className:'sub'},[t.artist,t.album].filter(Boolean).join(', ')+' ',el('span',{className:'pill',textContent:server}))),
    s.duration?el('small',{textContent:time(s.duration)}):null,
    ib('heart','Save '+t.title+' to From other servers',()=>{toggleSave(s)},isSaved(s),isSaved(s)),
    ib('more','More options for '+t.title,()=>remoteMenu(s)));
}
function remoteMenu(s){
  sheet(s.title,el('p',{className:'dim',textContent:[s.artist,s.album,'on '+s.server].filter(Boolean).join(', ')}),
    el('div',{className:'bar'},btn('Play next',()=>{shut();enqueue(s,true)}),btn('Add to queue',()=>{shut();enqueue(s,false)}),
      btn(isSaved(s)?'Remove from saved':'Save',()=>{shut();toggleSave(s)}),
      btn(remoteOffline(s)?'Downloaded':'Download for offline',()=>{shut();downloadRemote(s)})));
}
/* Songs you keep from other servers: saved with your profile, so every device sees them. */
const savedList=()=>S.layout.saved||[];
const isSaved=s=>savedList().some(x=>x.id===s.id);
function toggleSave(s){
  const on=isSaved(s),v=s.versions[0];
  const entry={id:s.id,title:s.title,artist:s.artist,album:s.album,seconds:s.duration,format:v.format,src:v.src,server:s.server};
  saveLayout({saved:on?savedList().filter(x=>x.id!==s.id):[entry,...savedList()].slice(0,500)});
  toast(on?'Removed from From other servers':'Saved to From other servers');
}
const entrySong=e=>remoteSong({title:e.title,artist:e.artist,album:e.album,seconds:e.seconds,format:e.format,src:e.src},e.server,String(e.src).split('/')[2]);
function savedPage(){
  const list=savedList();
  if(!list.length)return el('p',{className:'dim',textContent:'Tap the heart on a song from another server to keep it here. It stays playable as long as that server is connected and sharing.'});
  const songs=list.map(e=>({title:e.title,artist:e.artist,album:e.album,seconds:e.seconds,format:e.format,src:e.src,server:e.server}));
  return [el('div',{className:'bar'},btn('Play all',()=>playRemote(songs[0],songs[0].server,songs,String(songs[0].src).split('/')[2]),'main'),
      btn('Shuffle',()=>{const a=[...songs].sort(()=>Math.random()-.5);playRemote(a[0],a[0].server,a,String(a[0].src).split('/')[2])})),
    gpanel(null,songs.map(t=>remoteRow(t,t.server||'Another server',songs,String(t.src).split('/')[2])))];
}
/* Offline copies of songs from other servers, kept in the same browser store as your other downloads. */
const offlineKey=src=>'/offline'+src;
const remoteOffline=s=>{try{return JSON.parse(localStorage.getItem('tessera-remote-offline')||'[]').includes(s.versions[0].src)}catch{return false}};
async function downloadRemote(s){
  if(!('caches' in window)){toast('Offline downloads are not supported by this browser');return}
  const src=s.versions[0].src;toast('Downloading…',true);
  const r=await fetch(src).catch(()=>null);
  if(!r?.ok){toast('Could not download that song');return}
  const blob=await r.blob(),c=await caches.open('crate-media-v1');
  await c.put(new Request(offlineKey(src)),new Response(blob,{headers:{'Content-Type':r.headers.get('Content-Type')||'audio/mpeg'}}));
  try{const l=JSON.parse(localStorage.getItem('tessera-remote-offline')||'[]');if(!l.includes(src))l.push(src);localStorage.setItem('tessera-remote-offline',JSON.stringify(l))}catch{}
  toast('Downloaded for offline');
}
async function offlineRemoteSrc(src){
  if(!('caches' in window))return src;
  try{const c=await caches.open('crate-media-v1'),hit=await c.match(new Request(offlineKey(src)));if(hit)return URL.createObjectURL(await hit.blob())}catch{}
  return src;
}
async function srvOpen(node,server,kind,item,title,sub){
  const body=el('div',{},el('p',{className:'dim',textContent:'Loading…'}));
  sheet(title,body);
  const d=await api('discover_remote_detail',kind==='album'?{node,kind,album:item.album,artist:item.artist}:{node,kind,id:item.id});
  if(!d){body.replaceChildren(el('p',{className:'dim',textContent:'Could not load this from '+server+'.'}));return}
  const tracks=d.tracks||[];
  body.replaceChildren(el('p',{className:'dim',textContent:sub}),
    tracks.length?gpanel(null,tracks.map((t,i)=>el('div',{className:'row'},el('b',{textContent:kind==='album'?(t.track||i+1):i+1,style:'width:28px'}),
      el('div',{className:'grow'},el('div',{className:'name',textContent:t.title}),el('div',{className:'sub',textContent:[t.artist,t.album].filter(Boolean).join(' · ')})),
      t.src?btn('Play',()=>{shut();playRemote(t,server,tracks.filter(x=>x.src),node)}):el('span',{className:'sub',textContent:'Streaming is off'})))):el('p',{className:'dim',textContent:'Nothing to show.'}));
}
async function loadPeople(){if(srv.pbusy)return;srv.pbusy=true;const d=await api('social_following',{});srv.pbusy=false;srv.people=d?d.people:[];if(page==='social'||page==='home')render()}
async function openPerson(p){
  const body=el('div');const server=p.server||'another server';
  const draw=()=>body.replaceChildren(...[
    p.bio?el('p',{textContent:p.bio}):null,
    el('p',{className:'dim',textContent:p.handle?p.handle:p.name+' on '+server}),
    el('div',{className:'bar'},btn(p.following?'Following':'Follow',async()=>{const r=await api('social_follow',{node:p.node_id,name:p.name,on:!p.following});if(r){p.following=r.following;toast(r.following?'Following '+p.name:'Unfollowed');srv.people=null;draw()}},p.following?'':'main')),
    p.playlists?.length?[heading('Public playlists'),gpanel(null,p.playlists.map(l=>el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>openPersonList(p,l,server)},
      el('div',{className:'grow'},el('div',{className:'name',textContent:l.name}),el('div',{className:'sub',textContent:[l.description,l.tracks+(l.tracks===1?' song':' songs')].filter(Boolean).join(' · ')})))))]:el('p',{className:'dim',textContent:'No public playlists.'})].flat(4).filter(Boolean));
  draw();sheet(p.name,body);
}
async function openPersonList(p,l,server){
  const body=el('div',{},el('p',{className:'dim',textContent:'Loading…'}));sheet(l.name,body);
  const d=await api('social_playlist',{node:p.node_id,name:p.name,id:l.id});
  if(!d){body.replaceChildren(el('p',{className:'dim',textContent:'Could not load this playlist.'}));return}
  const tracks=d.tracks||[];
  body.replaceChildren(el('p',{className:'dim',textContent:'By '+p.name+' on '+server}),
    tracks.length?gpanel(null,tracks.map((t,i)=>el('div',{className:'row'},el('b',{textContent:i+1,style:'width:28px'}),
      el('div',{className:'grow'},el('div',{className:'name',textContent:t.title}),el('div',{className:'sub',textContent:[t.artist,t.album].filter(Boolean).join(' · ')})),
      t.src?btn('Play',()=>{shut();playRemote(t,server,tracks.filter(x=>x.src),p.node_id)}):el('span',{className:'sub',textContent:'Streaming is off'})))):el('p',{className:'dim',textContent:'Nothing here yet.'}),
    el('div',{className:'bar',style:'margin-top:12px'},btn('Copy to my playlists',async()=>{const r=await api('social_playlist_copy',{node:p.node_id,name:p.name,id:l.id});if(r){toast('Copied '+r.added+' of '+r.total+' songs you have');await refresh()}},'main')));
}

/* ---------- People, inside Social ---------- */
function peopleBlock(){
  if(!srv.people&&!srv.pbusy)loadPeople();
  const h=field('name@server.example.org',{type:'search',value:srv.handle,autocomplete:'off',autocapitalize:'none',spellcheck:false});
  const form=el('form',{className:'bar fieldrow',onsubmit:async e=>{e.preventDefault();srv.handle=h.value.trim();const d=await api('social_find',{handle:srv.handle});if(d)openPerson(d)}},h,worded(el('button',{className:'btn main',textContent:'Find'}),'Find'));
  const following=srv.people;
  return [form,
    !following?el('p',{className:'dim',textContent:'Loading…'}):
    following.length?gpanel(null,following.map(p=>el('button',{type:'button',className:'row',style:'width:100%',disabled:!!p.error,onclick:()=>openPerson({...p,following:true,handle:p.name+' on '+(p.server||'another server')})},
      el('div',{className:'grow'},el('div',{className:'name',textContent:p.name}),el('div',{className:'sub',textContent:p.error?p.error:[p.server,p.bio].filter(Boolean).join(', ')}))))):
      el('p',{className:'dim',textContent:'You are not following anyone yet. Look someone up by their address, like name@server.example.org.'}),
    heading('Your profile'),...[socialNetwork()].flat(4).filter(Boolean)];
}
/* ---------- Songs and albums from other servers, inside Search and album pages ---------- */
const remoteFound=new Map();
function remoteLookup(kind,q,done){
  const key=kind+'|'+q;
  if(remoteFound.has(key)){const v=remoteFound.get(key);if(v!=='busy')return v;return null}
  remoteFound.set(key,'busy');
  api('discover_remote',{kind,q}).then(d=>{remoteFound.set(key,d?d.servers.filter(s=>!s.error):[]);done()});
  return null;
}
function remoteSongsBlock(q,again){
  if(S.server.federation!=='on'||q.length<2)return null;
  const tracks=remoteLookup('tracks',q,again),artists=remoteLookup('artists',q,again),lists=remoteLookup('playlists',q,again);
  if(tracks===null||artists===null||lists===null)return el('p',{className:'dim',role:'status',textContent:'Looking on connected servers…'});
  const songs=tracks.flatMap(s=>(s.results||[]).filter(r=>r.src).slice(0,8).map(r=>({r,s})));
  const people=artists.flatMap(s=>(s.results||[]).slice(0,3).map(r=>({r,s})));
  const mixes=lists.flatMap(s=>(s.results||[]).slice(0,3).map(r=>({r,s})));
  if(!songs.length&&!people.length&&!mixes.length)return null;
  const rows=[
    ...songs.map(({r,s})=>remoteRow(r,s.name||'Another server',songs.filter(x=>x.s===s).map(x=>x.r),s.node_id)),
    ...people.map(({r,s})=>el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>openRemoteArtist(s.node_id,s.name||'Another server',r.name)},icon('user'),
      el('div',{className:'grow'},el('div',{className:'name',textContent:r.name}),el('div',{className:'sub'},plural(r.albums,'album')+' ',el('span',{className:'pill',textContent:s.name||'Another server'}))))),
    ...mixes.map(({r,s})=>el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>srvOpen(s.node_id,s.name||'Another server','playlist',r,r.name,r.description||plural(r.tracks,'song'))},icon('playlists'),
      el('div',{className:'grow'},el('div',{className:'name',textContent:r.name}),el('div',{className:'sub'},'Playlist, '+plural(r.tracks,'song')+' ',el('span',{className:'pill',textContent:s.name||'Another server'})))))];
  return el('div',{},heading('On other servers'),gpanel(null,rows));
}
async function openRemoteArtist(node,server,name){
  const body=el('div',{},el('p',{className:'dim',textContent:'Loading…'}));sheet(name,body);
  const d=await api('discover_remote',{kind:'albums',q:name});
  const mine=d?(d.servers.find(s=>s.node_id===node)?.results||[]).filter(a=>normText(a.artist).includes(normText(name))):[];
  body.replaceChildren(el('p',{className:'dim',textContent:'On '+server}),mine.length?gpanel(null,mine.map(a=>el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>{shut();srvOpen(node,server,'album',a,a.album,a.artist+(a.year?', '+a.year:''))}},
    icon('album'),el('div',{className:'grow'},el('div',{className:'name',textContent:a.album}),el('div',{className:'sub',textContent:plural(a.tracks,'song')+(a.year?', '+a.year:'')}))))):el('p',{className:'dim',textContent:'No albums to show.'}));
}
function alsoOnBlock(album,artist,mine,again){
  if(S.server.federation!=='on'||!album)return null;
  const servers=remoteLookup('albums',album,again);
  if(!servers)return null;
  const out=[];
  for(const s of servers){
    const r=(s.results||[]).find(x=>normText(x.album)===normText(album)&&(!artist||normText(x.artist)===normText(artist)));
    if(r)out.push(el('div',{className:'row'},icon('servers'),el('div',{className:'grow'},el('div',{className:'name',textContent:'Also on '+(s.name||'another server')}),
      el('div',{className:'sub',textContent:r.tracks+(r.tracks===1?' song':' songs')+(mine?', you have '+mine:'')})),
      btn('Open',()=>srvOpen(s.node_id,s.name||'Another server','album',r,r.album,r.artist+(r.year?', '+r.year:'')))));
  }
  return out.length?gpanel(null,out):null;
}
/* ---------- Home rows ---------- */
let homeNet=null,homeNetAt=0;
function homeNetworkTop(){
  if(!homeNet||Date.now()-homeNetAt>60000){homeNetAt=Date.now();api('network_chart',{week:'this',scope:'global',genre:'',rising:false}).then(d=>{homeNet=d||{tracks:[]};if(page==='home')render()})}
  const t=(homeNet?.tracks||[]).slice(0,5);
  if(!t.length)return null;
  return [heading('Top on the network this week','Charts',()=>go('charts')),gpanel(null,t.map(c=>{const own=c.mine&&S.songs.find(s=>s.id===c.mine);
    return el('div',{className:'row'},el('b',{textContent:c.rank,style:'width:28px'}),el('div',{className:'grow'},el('div',{className:'name',textContent:c.title}),
      el('div',{className:'sub',textContent:[c.artist,c.listeners+(c.listeners===1?' listener':' listeners')].join(', ')})),own?btn('Play yours',()=>play(own,[own])):null)}))];
}
function homeFollows(){
  if(!srv.people&&!srv.pbusy)loadPeople();
  const rows=(srv.people||[]).filter(p=>!p.error&&p.playlists?.length).flatMap(p=>p.playlists.slice(0,2).map(l=>({p,l}))).slice(0,6);
  if(!rows.length)return null;
  return [heading('From people you follow','People',()=>go('social')),gpanel(null,rows.map(({p,l})=>el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>openPersonList(p,l,p.server||'another server')},
    el('div',{className:'grow'},el('div',{className:'name',textContent:l.name}),el('div',{className:'sub',textContent:p.name+' on '+(p.server||'another server')+', '+l.tracks+(l.tracks===1?' song':' songs')})))))];
}
