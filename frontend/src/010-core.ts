"use strict";
const BASE=document.querySelector('meta[name=tessera-base]')?.content||'';
const U=p=>BASE&&typeof p==='string'&&p[0]==='/'&&p[1]!=='/'&&!p.startsWith(BASE+'/')?BASE+p:p;
if(BASE){
  const at=U;
  const f0=window.fetch.bind(window);window.fetch=(u,o)=>f0(typeof u==='string'?at(u):u,o);
  const E0=window.EventSource;window.EventSource=class extends E0{constructor(u,o){super(at(u),o)}};
  const o0=window.open.bind(window);window.open=(u,...r)=>o0(typeof u==='string'?at(u):u,...r);
  for(const [proto,prop] of [[HTMLMediaElement.prototype,'src'],[HTMLImageElement.prototype,'src'],[HTMLSourceElement.prototype,'src'],[HTMLAnchorElement.prototype,'href']]){
    const d=Object.getOwnPropertyDescriptor(proto,prop);
    if(d&&d.set)Object.defineProperty(proto,prop,{...d,set(v){d.set.call(this,at(v))}});
  }
  const sa=Element.prototype.setAttribute;Element.prototype.setAttribute=function(k,v){return sa.call(this,k,(k==='src'||k==='href')?at(v):v)};
}
const $=s=>document.querySelector(s);
const ICON={
 info:'<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',chapters:'<path d="M4 6h2M10 6h10M4 12h2M10 12h10M4 18h2M10 18h10"/>',above:'<path d="m6 15 6-6 6 6"/>',below:'<path d="m6 9 6 6 6-6"/>',
 infinity:'<path d="M18 8c-3.600 0-5.400 8-9 8a4 4 0 1 1 0-8c3.600 0 5.400 8 9 8a4 4 0 1 0 0-8z"/>',
 send:'<path d="M21 3 10 14M21 3l-7 18-4-7-7-4z"/>',
 search:'<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>',library:'<path d="M4 4v16M9 4v16M14 5l5 15"/>',collection:'<rect x="4" y="9" width="16" height="11" rx="2"/><path d="M6 6h12M8 3h8"/>',
 playlists:'<path d="M4 6h12M4 11h12M4 16h7"/><circle cx="17" cy="17" r="2.5"/><path d="M19.5 17V9"/>',videos:'<rect x="3" y="6" width="13" height="12" rx="2"/><path d="m16 11 5-3v8l-5-3"/>',intelligence:'<path d="M4 19V5m0 14h16M8 15l3-4 3 2 5-7"/><circle cx="8" cy="15" r="1"/><circle cx="11" cy="11" r="1"/><circle cx="14" cy="13" r="1"/><circle cx="19" cy="6" r="1"/>',
 discover:'<circle cx="12" cy="12" r="9"/><path d="m15.5 8.500-2 5-5 2 2-5z"/>',charts:'<path d="M5 20v-8M12 20V4M19 20v-11"/>',radio:'<rect x="3" y="9" width="18" height="11" rx="2"/><path d="M7 9l11-5"/><circle cx="8.500" cy="14.500" r="2"/><path d="M14 13h4M14 16h4"/>',
 podcasts:'<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>',settings:'<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>',
 folder:'<path d="M3 6h6l2 2h10v11H3z"/>',server:'<rect x="4" y="4" width="16" height="7" rx="2"/><rect x="4" y="13" width="16" height="7" rx="2"/><path d="M8 7.5h.01M8 16.5h.01"/>',cloud:'<path d="M7 19a4.500 4.500 0 0 1-.5-9 6 6 0 0 1 11.500 1A4 4 0 0 1 17.500 19z"/>',
 box:'<path d="M3 4h18v4H3zM5 8v12h14V8M9 12h6"/>',wave:'<path d="M4 10v4M8 6v12M12 9v6M16 4v16M20 10v4"/>',home:'<path d="M4 11l8-7 8 7v9H4z"/>',tag:'<path d="M4 4h8l8 8-8 8-8-8zM8 8h.01"/>',trash:'<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
 user:'<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 4-6 8-6s8 2 8 6"/>',people:'<circle cx="9" cy="8" r="3"/><path d="M3 20c0-4 3-6 6-6s6 2 6 6M16 11a3 3 0 1 0 0-6M17 14c3 0 4 3 4 6"/>',look:'<circle cx="12" cy="12" r="9"/><path d="M12 3v18"/>',
 album:'<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2"/>', music:'<path d="M9 18V6l11-2v12"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',tasks:'<rect x="4" y="4" width="16" height="16" rx="3"/><path d="m8 9 1.5 1.5L12 8M14 9h2M8 15h8"/>',analytics:'<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',editorial:'<path d="M4 5h16v14H4zM8 9h8M8 13h5"/>',shield:'<path d="M12 3 20 6v6c0 5-3 8-8 9-5-1-8-4-8-9V6z"/><path d="m8 12 3 3 5-6"/>',integrations:'<circle cx="12" cy="12" r="3"/><path d="M12 2v7M12 15v7M2 12h7M15 12h7"/>',plus:'<path d="M12 5v14M5 12h14"/>',minus:'<circle cx="12" cy="12" r="8.500"/><path d="M8 12h8"/>',
 thumb:'<path d="M7 3v12l4 6c2 0 2-2 1.500-5H18a2 2 0 0 0 2-2l-2-9a2 2 0 0 0-2-2H7z"/>',mood:'<circle cx="12" cy="12" r="9"/><path d="M8 14c2 3 6 3 8 0M9 9h.01M15 9h.01"/>',refresh:'<path d="M20 11a8 8 0 1 0-2 6M20 5v6h-6"/>',check:'<path d="m5 12 5 5 9-10"/>',out:'<path d="M14 4H5v16h9M10 12h11M17 8l4 4-4 4"/>',key:'<circle cx="8" cy="15" r="4"/><path d="m11 12 9-9M16 7l3 3"/>',
 up:'<path d="m6 15 6-6 6 6"/>',stop:'<rect x="6.500" y="6.500" width="11" height="11" rx="2.500"/>',moon:'<path d="M20 14.500A8.500 8.500 0 0 1 9.500 4a8.500 8.500 0 1 0 10.500 10.500z"/>',
  full:'<path d="M8 3H5a2 2 0 0 0-2 2v3m18 0V5a2 2 0 0 0-2-2h-3m0 18h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"/>',
  exitfull:'<path d="M8 3v3a2 2 0 0 1-2 2H3m18 0h-3a2 2 0 0 1-2-2V3m0 18v-3a2 2 0 0 1 2-2h3M3 16h3a2 2 0 0 1 2 2v3"/>',
 clock:'<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.500 2"/>',
 more:'<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>',play:'<path d="M7 4.500v15l13-7.500z"/>',pause:'<path d="M7 5h3.500v14H7zM13.500 5H17v14h-3.500z"/>',
 prev:'<path d="M19 5v14L9 12zM6 5v14"/>',next:'<path d="M5 5v14l10-7zM18 5v14"/>',shuffle:'<path d="M3 7h3c5 0 7 10 12 10h3M3 17h3c2 0 3-1 4-3M14 10c1-2 2-3 4-3h3M18 4l3 3-3 3M18 14l3 3-3 3"/>',
 repeat:'<path d="M17 3l3 3-3 3M4 11V9a3 3 0 0 1 3-3h13M7 21l-3-3 3-3M20 13v2a3 3 0 0 1-3 3H4"/>',heart:'<path d="M12 20S3.500 15 3.500 9A4.500 4.500 0 0 1 12 7a4.500 4.500 0 0 1 8.500 2c0 6-8.500 11-8.500 11z"/>',
 lyrics:'<path d="M5 5h14v11H10l-5 4zM9 9h6M9 12h4"/>',queue:'<path d="M4 6h16M4 12h16M4 18h16"/>',fade:'<path d="M3 6l18 12H3zM21 6L3 18h18z"/>',down:'<path d="m6 9 6 6 6-6"/>',speaker:'<rect x="6" y="3" width="12" height="18" rx="2"/><circle cx="12" cy="14" r="3.5"/><path d="M12 7h.01"/>',volume:'<path d="M4 9v6h4l5 4V5L8 9zM17 9a4 4 0 0 1 0 6"/>'
};
Object.assign(ICON,{
  close:'<path d="M6 6l12 12M18 6L6 18"/>',
  sources:ICON.integrations,diagnostics:ICON.tasks,metaqueue:ICON.tasks,genres:ICON.tag,invites:ICON.people,webhooks:ICON.integrations,scrobble:ICON.send,insights:ICON.analytics,overview:ICON.analytics,usersadmin:ICON.people,social:ICON.people,party:ICON.people,audit:ICON.shield,security:ICON.shield,curation:ICON.editorial,
  recommendations:ICON.mood,playlist_intelligence:ICON.playlists,streaming:ICON.wave,
  journal:'<path d="M6 3h11a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6zM6 3v18M10 8h5M10 12h5"/>',
  copy:'<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h9"/>',
  library:'<rect x="3" y="4" width="4" height="16" rx="1"/><rect x="9" y="4" width="4" height="16" rx="1"/><path d="m15 6.500 4-1 2.500 13.500-4 1z"/>'
});

function icon(name,fill){const s=document.createElementNS('http://www.w3.org/2000/svg','svg');s.setAttribute('viewBox','0 0 24 24');s.setAttribute('aria-hidden','true');if(fill)s.setAttribute('class','fill');s.innerHTML=ICON[name];return s}
function el(tag,props={},...kids){const e=Object.assign(document.createElement(tag),props);e.append(...kids.flat(Infinity).filter(k=>k!=null&&k!==false));return e}
const WORDS=[['Play on','speaker'],['Play next','next'],['Add to queue','queue'],['Recently added','plus'],['Recently played','play'],['Rename','tag'],['Add chart','plus'],['Start radio','radio'],['Resume','play'],['Play latest','play'],['All episodes','podcasts'],['Unplayed','podcasts'],['Refresh all','refresh'],['Pin to Home','plus'],['Unpin from Home','minus'],['Customise','tag'],['Edit','tag'],['Download backup','down'],['Restore','up'],['Play','play'],['Shuffle','shuffle'],['Songs','music'],['Albums','album'],['Artists','user'],['Favourites','heart'],['Favourite','heart'],['Remove from favourites','heart'],['Add to Library','plus'],['Remove from Library','minus'],
  ['Go to artist','user'],['Go to album','album'],['Dislike','thumb'],['Undo dislike','thumb'],['Add a mood','mood'],['Remove mood','minus'],['New playlist','plus'],['Remove from this playlist','minus'],['Same as another','check'],['Merge','check'],
  ['Delete','trash'],['Remove','trash'],['Unsubscribe','minus'],['Subscribe','plus'],['Save','check'],['Search','search'],['Show channels','radio'],['Refresh all','refresh'],['Rescan','refresh'],['Update songs','refresh'],['Fill in','tag'],
  ['Check','check'],['Test connection','check'],['Add','plus'],['Create','plus'],['Find','search'],['Edit','user'],['Change','key'],['Key','key'],['Sign out','out'],['Download','down'],['Details','tag'],['Duplicate','copy'],['Refresh','refresh'],['Save version','check'],['Share','up'],['Version history','clock'],['New playlist','plus']];
function worded(e,text){
  const found=WORDS.find(([w])=>text===w||text.startsWith(w+' ')||text.startsWith(w+':')||text.startsWith(w+'…'));
  if(found){e.classList.add('ic');e.prepend(icon(found[1]))}
  return e;
}
const btn=(text,fn,cls='')=>worded(el('button',{type:'button',textContent:text,onclick:fn,className:('btn '+cls).trim()}),text);
function ib(name,label,fn,on,fill){const b=el('button',{type:'button',className:'icon'+(on?' on':''),onclick:fn,title:label},icon(name,fill));b.setAttribute('aria-label',label);if(on!==undefined)b.setAttribute('aria-pressed',!!on);return b}
const field=(placeholder,props={})=>{const i=el('input',{className:'field',placeholder,...props});i.setAttribute('aria-label',placeholder);return i};
const time=t=>isFinite(t)?Math.floor(t/60)+':'+String(Math.floor(t%60)).padStart(2,'0'):'';
const number=n=>Number(n||0).toLocaleString(LOC());

const remoteSongs=new Map();
let S={songs:[],playlists:[],shared_playlists:[],stations:[],providers:[],folders:[],items:[],remotes:[],users:[],user:{},notifications:[],follows:[],journal:[],profiles:[]}, byId=new Map();
let pods={feeds:[],episodes:[]}, matches={pairs:[]}, page='library', arg=null, scope='Library', term='', merging=null, found={}, chart=null, country='tt', genre=null, mood=null, pool='All', picks=null;
let taskHistory=null,taskTimer,healthInfo=null,libraryReport=null,libraryReportLoading=false,metadataResults=null,metadataSelected=new Set();
let adminTranscoding=null,adminStreaming=null,adminSecurity=null,adminCuration=null,adminRecommendations=null,adminPlaylistIntelligence=null;
let adminOverview=null,adminUsers=null,adminAnalytics=null,adminAudit=null,adminAnnouncement=null;
let P={};
const pref=()=>{try{localStorage.setItem('crate:'+S.user.id,JSON.stringify(P))}catch{}};
const has=name=>S.providers.some(p=>p.name===name);
const canAdmin=permission=>!!S.user.admin||(S.user.permissions||[]).includes(permission);

let toastTimer;
let toastOut=0;
function hideToast(){const t=$('#toast');if(t.hidden)return;t.classList.add('out');clearTimeout(toastOut);toastOut=setTimeout(()=>{t.hidden=true;t.classList.remove('out')},motionOn()?220:0)}
function toast(text,sticky){clearTimeout(toastTimer);clearTimeout(toastOut);const t=$('#toast');t.classList.remove('out');t.textContent=text;t.hidden=!text;if(text&&!sticky)toastTimer=setTimeout(hideToast,4500)}
async function api(path,body){
  const r=await fetch('/api/'+path,body===undefined?{}:{method:'POST',headers:{'X-Crate':'1'},body:JSON.stringify(body)}).catch(()=>null);
  if(!r){toast('Could not reach Tessera. Is it still running?');return null}
  if(r.status===401){signIn();return null}
  const d=await r.json().catch(()=>({}));
  if(!r.ok){toast(d.error||'That did not work');return null}
  return d;
}
const formatBytes=n=>n>=1024**3?(n/1024**3).toFixed(1)+' GB':n>=1024**2?(n/1024**2).toFixed(1)+' MB':n>=1024?(n/1024).toFixed(1)+' KB':number(n)+' bytes';
async function uploadMusic(files){
  for(const file of files){
    const r=await fetch('/api/user_upload',{method:'POST',headers:{'X-Crate':'1','X-Crate-Filename':encodeURIComponent(file.name)},body:file}).catch(()=>null);
    if(!r){toast('Could not reach Tessera. Is it still running?');return}
    const d=await r.json().catch(()=>({}));
    if(!r.ok){toast(d.error||'Upload failed');return}
  }
  await load();toast(files.length===1?'Upload complete':files.length+' uploads complete');
}
async function load(){
  const d=await api('state');if(!d)return;
  S=d;byId=new Map(S.songs.map(s=>[s.id,s]));for(const [k,v] of remoteSongs)byId.set(k,v);
  if(S.user.two_factor_setup_required){page='settings';spath=['profile'];arg=null;address()}
  theme();render();if(song())showNow();
}
if('serviceWorker' in navigator&&!BASE){navigator.serviceWorker.register('/sw.js').catch(()=>{})}
function qualityQuery(){
  let q=P.stream||'original';
  if(q==='auto'){const c=navigator.connection;q=(c&&(c.saveData||/^(slow-2g|2g|3g)$/.test(c.effectiveType)||c.type==='cellular'))?'medium':'original'}
  const opus=!!document.createElement('audio').canPlayType('audio/ogg; codecs=opus');
  const id={high:'aac256',medium:'aac128',low:opus?'opus96':'aac128'}[q];
  return id?'?q='+id:'';
}
const OFFLINE_MEDIA='/offline/audio/';
async function offlineMediaSrc(fileId){
  if(!('caches' in window))return '/audio/'+fileId;
  try{
    const cached=await caches.open('crate-media-v1');
    const match=await cached.match(new Request(OFFLINE_MEDIA+fileId));
    if(match){
      const blob=await match.blob();
      return URL.createObjectURL(blob);
    }
  }catch{}
  return '/audio/'+fileId;
}
async function downloadMedia(fileId,recordingId){
  if(!('caches' in window)){toast('Offline downloads are not supported by this browser');return}
  toast('Downloading…',true);
  const response=await fetch('/audio/'+fileId).catch(()=>null);
  if(!response?.ok){toast('Could not download that track');return}
  const blob=await response.blob();
  const cache=await caches.open('crate-media-v1');
  await cache.put(new Request(OFFLINE_MEDIA+fileId),new Response(blob,{headers:{'Content-Type':response.headers.get('Content-Type')||'application/octet-stream'}}));
  if(await act('download_add',{file_id:fileId,recording_id:recordingId,bytes:blob.size}))toast('Downloaded for offline use');
}
async function removeDownload(fileId){
  if('caches' in window){const cache=await caches.open('crate-media-v1');await cache.delete(new Request(OFFLINE_MEDIA+fileId))}
  if(await act('download_remove',{file_id:fileId}))toast('Offline download removed');
}
function downloadedFile(fileId){return (S.user.downloads||[]).some(d=>d.file_id===fileId)}
async function downloadMany(songs){
  const copies=songs.map(s=>pick(s)).filter(Boolean);
  if(!copies.length){toast('No playable copies found');return}
  toast(`Downloading ${copies.length} tracks…`,true);
  let downloaded=0;
  for(const song of songs){
    const version=pick(song);
    if(version&&!downloadedFile(version.id)){
      await downloadMedia(version.id,song.id);
      downloaded++;
    }
  }
  toast(downloaded?`${downloaded} tracks downloaded`:'All selected tracks are already downloaded');
}
async function act(name,args={}){
  if(name==='add_archive')toast('Adding from the Internet Archive…',true);
  const d=await api(name,args);if(!d)return false;
  if(name==='add_archive')toast('Added to the Collection');
  if(name==='matches')watchMatches();
  if(name==='add_feed'||name==='refresh_feeds')watchPods();
  await load();
  if(['scan','add_folder','add_remote','sync_remotes','fill_genres'].includes(name))watchScan();
  return true;
}
async function loadTasks(){
  const d=await api('tasks');if(!d)return;
  taskHistory=d.tasks||[];
  if(page==='tasks')render();
  clearTimeout(taskTimer);
  if(taskHistory.some(t=>t.status==='running'))taskTimer=setTimeout(loadTasks,2000);
}
async function runTask(task,kind){
  if(!await api('task_run',{task,...(kind?{kind}:{})}))return;
  toast('Task started');
  watchTask(task);
  await loadTasks();
}
function watchTask(task){
  if(task==='scan'||task==='fill_genres')watchScan();
  else if(task==='podcast_refresh')watchPods();
  else if(task==='archive_import')watchArchiveImport();
  else if(task==='matches')watchMatches();
}
async function cancelTask(id){
  if(!await api('task_cancel',{id}))return;
  toast('Cancellation requested');await loadTasks();
}
async function retryTask(id){
  if(!await api('task_run',{retry_id:id}))return;
  toast('Task restarted');watchTask(taskHistory?.find(t=>t.id===id)?.task);await loadTasks();
}
async function clearTaskHistory(){
  if(!confirm('Clear all finished task history? Running tasks will be kept.'))return;
  if(await api('task_clear',{})){taskHistory=[];render()}
}
async function loadAdminHealth(){
  const d=await api('admin_health');if(!d)return;
  healthInfo=d;if(page==='tasks')render();
}
async function loadLibraryReport(){
  if(libraryReportLoading)return;
  libraryReportLoading=true;
  const d=await api('library_report');
  libraryReportLoading=false;
  if(!d)return;
  libraryReport=d;
  if(page==='intelligence')render();
}
async function searchMetadata(term){
  metadataResults=null;if(page==='intelligence')render();
  const d=await api('library_metadata/'+encodeURIComponent(term.trim()));
  metadataResults=d?.records||[];
  if(page==='intelligence')render();
}
async function saveMetadata(record,values){
  const d=await api('metadata_update',{id:record.id,...values});
  if(!d)return;
  toast('Metadata saved');shut();metadataResults=null;loadLibraryReport();
}
function editMetadata(record){
  const fields=[
    ['title','Title'],['artist','Artist'],['album','Album'],['genre','Genre'],
    ['isrc','ISRC'],['release_date','Release date'],['composer','Composer'],
    ['disc_number','Disc number'],['track_number','Track number']];
  const inputs=fields.map(([key,label])=>{
    const input=el('input',{className:'field',value:String(record[key]??''),type:key.endsWith('_number')?'number':'text',placeholder:label});
    input.setAttribute('aria-label',label);
    return [key,input];
  });
  sheet('Edit metadata',
    el('div',{className:'details'},inputs.map(([key,input])=>el('label',{className:'detail'},el('span',{className:'dim',textContent:fields.find(x=>x[0]===key)[1]}),input))),
    btn('Save metadata',()=>saveMetadata(record,Object.fromEntries(inputs.map(([key,input])=>[key,input.value]))),'main'));
}
async function batchMetadata(field,value){
  if(!metadataSelected.size)return;
  const ids=[...metadataSelected];
  const d=await api('metadata_batch',{ids,field,value});
  if(!d)return;
  toast(plural(d.changed,'record')+' updated');metadataSelected.clear();metadataResults=null;loadLibraryReport();
}
async function loadAdmin(name){
  const path={overview:'admin_overview',users:'admin_users',analytics:'admin_analytics',audit:'admin_audit',streaming:'admin_streaming',transcoding:'admin_transcoding',security:'admin_security',curation:'admin_curation',recommendations:'admin_recommendations',playlist_intelligence:'admin_playlists'}[name];
  if(!path)return;
  const d=await api(path);if(!d)return;
  if(name==='overview')adminOverview=d;
  if(name==='users'){
    const roles=await api('admin_roles');
    adminUsers={...d,roles:roles?.roles||[],role_permissions:roles?.permissions||[]};
  }
  if(name==='analytics')adminAnalytics=d;
  if(name==='audit')adminAudit=d;
  if(name==='streaming')adminStreaming=d;
  if(name==='transcoding')adminTranscoding=d;
  if(name==='security')adminSecurity=d;
  if(name==='curation')adminCuration=d;
  if(name==='recommendations')adminRecommendations=d;
  if(name==='playlist_intelligence')adminPlaylistIntelligence=d;
  if((name==='users'&&page==='usersadmin')||
    ['overview','analytics','audit','streaming','transcoding','security','curation','recommendations','playlist_intelligence'].includes(page))render();
}
async function loadAnnouncement(){
  const d=await api('admin_announcement');if(!d)return;
  adminAnnouncement=d;if(page==='editorial')render();
}
function checkBackup(file){
  const run=async()=>{
    const r=await fetch('/api/backup_check',{method:'POST',headers:{'X-Crate':'1'},body:file}).catch(()=>null);
    const d=await r?.json().catch(()=>null);
    toast(r?.ok?`Backup is valid (${Number(d.recordings).toLocaleString(LOC())} recordings).`:d?.error||'Could not check that backup.');
  };
  run();
}
let scanning=false;
async function watchScan(){
  if(scanning)return;scanning=true;let seen=false,ticks=0;
  for(;;){
    const p=await api('progress');if(!p)break;
    if(!p.running){await load();if(seen||p.errors.length)toast(['Scan finished.',...p.errors].join('\n'));break}
    seen=true;toast(p.text,true);
    if(++ticks%5===0&&page==='collection')await load();
    await new Promise(r=>setTimeout(r,1000));
  }
  scanning=false;
}
let podTimer;
async function watchPods(){
  clearTimeout(podTimer);const d=await api('podcasts');if(!d)return;pods=d;
  if(d.running){podTimer=setTimeout(watchPods,1200)}else if(d.errors.length&&page==='podcasts')toast(d.errors.join('\n'));
  if(['podcasts','feed','home','lib'].includes(page))render();
}
let archiveTimer;
async function watchArchiveImport(){
  clearTimeout(archiveTimer);const d=await api('archive_import');if(!d)return;
  if(d.running){
    toast((d.text||'Importing from Internet Archive…')+(d.total?` (${d.done}/${d.total})`:''),true);
    archiveTimer=setTimeout(watchArchiveImport,1500);
  } else {
    const msg=d.text||'Internet Archive import finished.';
    toast(d.errors&&d.errors.length?msg+'\n'+d.errors.slice(0,3).join('\n'):msg);
    await load();
  }
}
async function watchMatches(){
  const d=await api('matches');if(!d)return;matches=d;if(d.text&&d.running)toast(d.text,true);
  if(d.running)setTimeout(watchMatches,1000);else{if(d.text&&page==='settings')toast(d.text);if(page==='settings')render()}
}
