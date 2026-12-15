/* ---------- Home and the Library section ---------- */
const LIBRARY=[['added','Recently added','clock'],['artists','Artists','user'],['albums','Albums','album'],['songs','Songs','music'],['shows','Shows','podcasts'],['latest','Latest episodes','queue'],
  ['favourites','Favourites','heart'],['genres','Genres','tag'],['videos','Music videos','videos'],['unplayed','Unplayed','podcasts'],['videopods','Video podcasts','videos'],['stations','Stations','radio'],['uploads','Your uploads','music'],['downloads','Downloads','down'],['elsewhere','From other servers','servers']];
const libName=id=>LIBRARY.find(x=>x[0]===id);
const libList=()=>(S.layout.lib||[...LIBRARY.slice(0,6).map(x=>x[0]),'uploads',...(S.server?.federation==='on'?['elsewhere']:[])]).filter(x=>libName(x)&&(x!=='elsewhere'||S.server?.federation==='on'));
function trackOrder(a,b){
  const ad=Number(a.disc_number)||1,bd=Number(b.disc_number)||1,at=Number(a.track_number)||0,bt=Number(b.track_number)||0;
  if(ad!==bd)return ad-bd;
  if(at&&bt)return at-bt||a.title.localeCompare(b.title);
  if(at||bt)return at?-1:1;
  return a.title.localeCompare(b.title);
}
const HOME={pins:'Pinned',upnext:'Up next',recent:'Recently played',fresh:'New for you',mixes:'Daily Mixes',stations:'Your stations',foryou:'Recommended for you',charts:'Top charts',added:'Recently added',nettop:'Top on the network',follows:'From people you follow'};
const homeList=()=>{
  const global=S.server?.home_sections;
  if(global){
    try{const sections=JSON.parse(global);if(Array.isArray(sections))return sections.filter(x=>HOME[x])}catch{}
  }
  const base=S.layout.home||['pins','upnext','recent','fresh','mixes','stations',...(S.server?.federation==='on'?['nettop','follows']:[])];
  return base.filter(x=>HOME[x]&&(S.server?.federation==='on'||(x!=='nettop'&&x!=='follows')));
};
function saveLayout(change){S.layout={...S.layout,...change};api('layout',{value:S.layout});render()}
const moved=(list,from,to)=>{const next=[...list];next.splice(to,0,...next.splice(from,1));return next};
const pins=()=>S.layout.pins||[{t:'favourites'},{t:'station',k:'me',n:'Your station'}];
const samePin=(a,b)=>a.t===b.t&&a.k===b.k;
const isPinned=p=>pins().some(x=>samePin(x,p));
function togglePin(p){const on=isPinned(p);saveLayout({pins:on?pins().filter(x=>!samePin(x,p)):[...pins(),p]});toast(on?'Removed from Home':'Pinned to Home')}
const pinButton=(t,k)=>btn(isPinned({t,k})?'Unpin from Home':'Pin to Home',()=>togglePin({t,k}));
function pinned(p){
  if(p.t==='favourites')return {name:'Favourites',kind:'Songs',art:art('Favourites'),open:()=>go('lib','favourites')};
  if(p.t==='station')return {name:p.n||'Station',kind:'Radio',art:art(p.n||'Radio'),open:()=>startRadio(p.k)};
  if(p.t==='album'||p.t==='artist'){const s=S.songs.find(s=>s[p.t]===p.k);return s&&{name:p.k,kind:cap(p.t),art:art(p.k,s.id),open:()=>go(p.t,p.k)}}
  if(p.t==='show'){const f=pods.feeds.find(f=>f.url===p.k);return f&&{name:f.title,kind:'Podcast',art:cover(f.title,f.image),open:()=>go('feed',f.url)}}
  const l=S.playlists.find(l=>l.id===p.k);return l&&{name:l.name,kind:'Playlist',art:playlistArt(l),open:()=>go('playlist',l.id)};
}
const tileCard=(picture,name,sub,fn)=>el('button',{type:'button',className:'card',onclick:fn},picture,el('div',{className:'name',textContent:name}),el('div',{className:'sub',textContent:sub}));
const albumItem=a=>({at:a.added,node:()=>tileCard(art(a.name,a.songs[0].id),a.name,'Album, '+a.songs[0].artist,()=>go('album',a.name))});
const episodeItem=e=>({at:Date.parse(e.date)/1000||0,node:()=>{const f=feedOf(e);return tileCard(cover(f?.title||'',f?.image),e.title,(e.video?'Video episode, ':'Episode, ')+(f?.title||''),()=>playEpisode(e,f?.title||''))}});
const newest=(a,b)=>b.at-a.at;
function upNext(){
  const list=pods.episodes.filter(e=>!e.played&&e.position>30).map(e=>({at:e.at||0,node:()=>episodeCard(e)}));
  const month=Date.now()/1000-30*86400;
  for(const a of newestAlbums(S.songs.filter(s=>!s.disliked))){
    const heard=a.songs.filter(s=>s.last_played),rest=a.songs.filter(s=>!s.last_played),at=Math.max(0,...heard.map(s=>s.last_played));
    if(at<month||!rest.length)continue;
    list.push({at,node:()=>el('button',{type:'button',className:'resume',onclick:()=>play(rest[0],rest),ariaLabel:'Carry on with '+a.name},art(a.name,a.songs[0].id),
      el('span',{},el('small',{textContent:'Album'}),el('b',{textContent:a.name}),el('span',{className:'sofar'},el('i',{style:'width:'+heard.length/a.songs.length*100+'%'})),el('small',{textContent:heard.length+' of '+a.songs.length+' played'})))});
  }
  return list.sort(newest).slice(0,12);
}
function recentlyPlayed(){
  const list=[];
  for(const a of newestAlbums(S.songs)){const at=Math.max(0,...a.songs.map(s=>s.last_played||0));if(at)list.push({...albumItem(a),at})}
  for(const f of pods.feeds){const at=Math.max(0,...pods.episodes.filter(e=>e.feed===f.url).map(e=>e.at||0));
    if(at)list.push({at,node:()=>tileCard(cover(f.title,f.image),f.title,'Podcast',()=>go('feed',f.url))})}
  return list.sort(newest).slice(0,20);
}
function homeSection(id){
  const title=HOME[id],none=text=>[heading(title),el('p',{className:'dim',textContent:text})];
  if(id==='pins'){
    const list=pins().map(pinned).filter(Boolean);
    return list.length?el('div',{className:'pins'},list.map(p=>el('button',{type:'button',className:'pin',onclick:p.open},p.art,el('span',{},el('b',{textContent:p.name}),el('small',{className:'dim',textContent:p.kind}))))):null;
  }
  if(id==='upnext'){const list=upNext();return list.length?[heading(title),shelfRow('upnext',list.map(x=>x.node()),'features')]:null}
  if(id==='recent'){const list=recentlyPlayed();return list.length?[heading(title),shelfRow('hrecent',list.map(x=>x.node()))]:none('What you play shows up here.')}
  if(id==='fresh'){
    const list=[...newestAlbums(S.songs.filter(s=>!s.disliked)).slice(0,12).map(albumItem),...pods.episodes.filter(e=>!e.played).map(episodeItem).sort(newest).slice(0,12)].sort(newest).slice(0,16);
    return list.length?[heading(title),shelfRow('fresh',list.map(x=>x.node()))]:none('New music and episodes show up here.');
  }
  if(id==='added')return [heading(title,'Show all',()=>go('lib','added')),shelfRow('hadded',addedItems().slice(0,16).map(x=>x.node()))];
  if(id==='mixes')return [heading(title),mixesShelf('hmixes')];
  if(id==='stations')return [heading(title,'Show all',()=>go('radio')),stationCards('hstations')];
  if(id==='foryou')return discoverSection('foryou',S.songs.filter(s=>!s.disliked));
  if(id==='nettop')return homeNetworkTop();
  if(id==='follows')return homeFollows();
  if(id==='charts')return discoverSection('chart:'+homeCountry(),S.songs);
  return null;
}
function libraryRows(){
  if(editing==='lib')return el('div',{className:'phoneonly'},heading('Library','Done',()=>{editing=null;render()}),inlineEditor(libraryChoices));
  return el('div',{className:'phoneonly'},heading('Library','Edit',()=>{editing='lib';render()}),libList().map(id=>{const [,name,pic]=libName(id);
    return el('button',{type:'button',className:'librow',onclick:()=>go('lib',id)},icon(pic),el('span',{textContent:name}),el('i',{textContent:'›',ariaHidden:'true'}))}));
}
let editing=null;
const phone=()=>matchMedia('(max-width:760px)').matches;
function editor(name,title,build){
  if(phone()){editing=name;render();return}
  const draw=()=>sheet(title,el('div',{className:'edit'},build(draw)));
  draw();
}
const doneEditing=()=>btn('Done',()=>{editing=null;render()},'main done');
const inlineEditor=build=>el('div',{className:'edit inline'},build(()=>{}));
function tickRows(all,on,save,draw){
  const list=on(),rest=Object.keys(all).filter(x=>!list.includes(x));
  return [...list,...rest].map(id=>{
    const have=list.includes(id);
    const row=el('div',{className:'editrow'},flip(all[id],have,v=>{save(v?[...list,id]:list.filter(x=>x!==id));draw()}),el('span',{textContent:all[id]}),
      have?grip(all[id],(from,to)=>{save(moved(list,from,to));draw()}):null);
    return have?sortable('on',row):row;
  });
}
const libraryChoices=draw=>tickRows(Object.fromEntries(LIBRARY.map(x=>[x[0],x[1]])),libList,lib=>saveLayout({lib}),draw);
function homeChoices(draw){
  const list=pins(),save=next=>{saveLayout({pins:next});draw()};
  return [tickRows(HOME,homeList,home=>saveLayout({home}),draw),
    el('p',{className:'dim',textContent:'Pinned. Pin albums, artists, shows and playlists from their pages.'}),
    list.filter(pinned).map(p=>{const x=pinned(p);
      const move=(from,to)=>save([...moved(list.filter(pinned),from,to),...list.filter(y=>!pinned(y))]);
      return sortable('pins',el('div',{className:'editrow'},grip('pin '+x.name,move),el('span',{textContent:x.name+', '+x.kind.toLowerCase()}),ib('trash','Unpin '+x.name,()=>save(list.filter(y=>y!==p)))))}),
    [{t:'favourites',n:'Favourites'},...(rec?.stations||[]).map(s=>({t:'station',k:s.id,n:s.name}))].filter(p=>!isPinned(p)).slice(0,6)
      .map(p=>item('Pin '+p.n,()=>save([...list,p.t==='favourites'?{t:p.t}:p]),'Add'))];
}
const customiseHome=()=>editor('home','Customise Home',homeChoices);
function addedItems(){
  const mine=S.songs.filter(s=>s.in_library);
  return [...newestAlbums(mine).map(albumItem),...mine.filter(s=>!s.album).map(s=>({at:s.added||0,node:()=>tileCard(art(s.title,s.id),s.title,'Song, '+s.artist,()=>play(s,[s]))})),
    ...pods.episodes.map(episodeItem).filter(x=>x.at>Date.now()/1000-30*86400)].sort(newest);
}
function overviewPage(){
  const head=(...a)=>pageHead('overview','Platform overview','Who is listening now, and what is being played.',...a);
  if(!adminOverview)loadAdmin('overview');
  if(!adminOverview)return [head(),loadingTiles('Loading live platform summary…')];
  const o=adminOverview;
  const ranked=(title,list,key='plays')=>rankList(title,(list||[]).slice(0,8).map(x=>{const n=Number(x[key]||x.songs||0);
    return {name:x.title||x.album||x.artist||x.genre||'Unknown',sub:x.title&&x.artist?x.artist:'',value:n,text:plural(n,key==='plays'?'play':'song')}}),'Nothing played yet.');
  return [head(btn('Refresh',()=>loadAdmin('overview'))),
    statTiles([['Active players',number(o.active_sessions),'Updated in the last five minutes'],['Sign-in sessions',number(o.open_sessions),'Within the session lifetime']]),
    el('div',{className:'twocol'},ranked('Top artists',o.top_artists),ranked('Top albums',o.top_albums),ranked('Popular tracks',o.top_tracks),ranked('Popular genres',o.genres,'songs'))];
}
function usersAdminPage(){
  if(!adminUsers)loadAdmin('users');
  if(!adminUsers)return [pageHead('usersadmin','User administration','Accounts, roles and the devices people are signed in on.'),loadingTiles('Loading accounts and sessions…')];
  const revoke=async u=>{
    if(!confirm('Revoke every active sign-in session for '+u.name+'?'))return;
    if(await act('admin_session_revoke',{user:String(u.id),actor:S.user.name||S.user.username||'Administrator'})){loadAdmin('users');toast('Sessions revoked')}
  };
  const assignableRoles=(adminUsers.roles||[]).filter(role=>canAdmin('users')&&
    (S.user.admin||(role.permissions||[]).every(permission=>canAdmin(permission))));
  const rows=(adminUsers.users||[]).map(u=>{
    const signOut=btn(u.sessions?'Sign out':'No sessions',()=>revoke(u));signOut.disabled=!u.sessions;
    const reset=u.totp_enabled&&canAdmin('security')?btn('Reset 2FA',async()=>{if(confirm('Remove two-factor authentication and revoke sessions for '+u.name+'?'))if(await act('admin_two_factor_reset',{id:u.id})){loadAdmin('users');toast('Two-factor authentication reset')}}):null;
    const role=!u.admin?el('label',{className:'rolepick'},el('span',{className:'dim',textContent:'Role'}),
      el('select',{className:'pop',ariaLabel:'Role for '+u.name,value:String(u.role_id||''),onchange:async function(){
        const role=this.value?Number(this.value):null;
        if(await api('admin_user_role',{user:u.id,role})){await loadAdmin('users');render()}
      }},el('option',{value:'',textContent:'Member'}),assignableRoles.map(role=>el('option',{value:String(role.id),textContent:role.name,selected:String(role.id)===String(u.role_id||'')})))):null;
    return el('article',{className:'acct glass'},
      el('div',{className:'ahead'},art(u.name),el('div',{className:'atext'},el('b',{textContent:u.name}),
        el('small',{className:'dim',textContent:[plural(u.library_songs,'Library song'),plural(u.playlists,'playlist'),plural(u.plays||0,'play')].join(' · ')})),
        el('div',{className:'chips2'},u.admin?el('span',{className:'taskstatus running',textContent:'Admin'}):null,el('span',{className:'taskstatus'+(u.totp_enabled?' completed':''),textContent:u.totp_enabled?'2FA on':'2FA off'}))),
      el('div',{className:'bar'},role,btn('Limits',()=>editUserLimits(u)),reset,canAdmin('security')?signOut:null));
  });
  const devices=(adminUsers.devices||[]).map(d=>el('div',{className:'taskrun'},
    el('div',{className:'taskrun-top'},el('b',{textContent:d.name}),el('span',{className:'taskstatus running',textContent:'Active'})),
    el('div',{className:'dim taskmessage',textContent:d.device_id}),
    el('small',{className:'dim',textContent:when(d.updated)})));
  return [pageHead('usersadmin','User administration','Accounts, roles and the devices people are signed in on.',btn('Add person',addPerson),btn('Create role',()=>editRole(null,adminUsers.role_permissions)),btn('Refresh',()=>loadAdmin('users'))),
    heading('Roles'),(adminUsers.roles||[]).length?card(adminUsers.roles.map(role=>setting(role.name,(role.permissions||[]).map(p=>adminUsers.role_permissions.find(x=>x.key===p)?.label||p).join(' · ')||'No permissions',
      el('div',{className:'ends'},btn('Edit',()=>editRole(role,adminUsers.role_permissions)),btn('Delete',async()=>{
        if(confirm('Delete the '+role.name+' role? Assigned accounts will become members.')){
          if(await api('admin_role_delete',{id:role.id})){await loadAdmin('users');render()}
        }
      }))))):el('p',{className:'dim',textContent:'No custom roles yet. Create roles with only the permissions each person needs.'}),
    heading('Accounts'),rows.length?el('div',{className:'acctlist'},rows):el('p',{className:'dim',textContent:'No accounts found.'}),
    heading('Active devices'),devices.length?gpanel(null,devices):el('p',{className:'dim',textContent:'No active playback devices reported.'})];
}
function editRole(role,permissionCatalog){
  const name=field('Role name',{value:role?.name||''});
  const checks=permissionCatalog.map(permission=>{
    const input=el('input',{type:'checkbox',checked:(role?.permissions||[]).includes(permission.key)});
    const permitted=canAdmin(permission.key);
    input.disabled=!permitted;
    return el('label',{className:'item'},input,el('span',{className:'grow',textContent:permission.label}),
      !permitted?el('small',{className:'dim',textContent:'You cannot grant this permission'}):null);
  });
  sheet(role?'Edit role':'Create role',el('div',{className:'fields'},name,...checks),
    btn('Save role',async()=>{
      const permissions=checks.map((row,index)=>row.querySelector('input').checked?permissionCatalog[index].key:null).filter(Boolean);
      if(await api('admin_role_save',{...(role?{id:role.id}:{}),name:name.value,permissions})){
        shut();await loadAdmin('users');render();toast('Role saved');
      }
    },'main'));
}
function editUserLimits(u){
  const quota=field('Personal library song limit',{type:'number',min:0,max:1000000,value:u.library_quota||0}),
    streams=field('Simultaneous media stream limit',{type:'number',min:0,max:100,value:u.stream_limit||0}),
    storage=field('Personal upload storage quota (MB; 0 = unlimited)',{type:'number',min:0,value:Math.ceil((u.storage_quota||0)/1024**2)});
  sheet('Limits for '+u.name,el('div',{className:'bar'},quota,streams,storage),
    el('p',{className:'dim',textContent:'Use 0 for unlimited. The library limit counts songs in this person’s personal Library, not shared music files. Storage limits apply to music this person uploads; stream limits apply to authenticated audio delivery through Tessera.'}),
    btn('Save limits',async()=>{
      const library_quota=Number(quota.value),stream_limit=Number(streams.value),storage_mb=Number(storage.value),storage_quota=storage_mb*1024**2;
      if(!Number.isSafeInteger(library_quota)||!Number.isSafeInteger(stream_limit)||!Number.isSafeInteger(storage_mb)||!Number.isSafeInteger(storage_quota)||library_quota<0||stream_limit<0||storage_mb<0){toast('Enter non-negative whole-number limits');return}
      if(await act('admin_user_limits',{id:u.id,library_quota,stream_limit,storage_quota})){shut();loadAdmin('users');toast('Account limits saved')}
    },'main'));
}
function analyticsPage(){
  const head=(...a)=>pageHead('analytics','Listening analytics','Totals for the whole server. Nothing here tracks IP addresses or locations.',...a);
  if(!adminAnalytics)loadAdmin('analytics');
  if(!adminAnalytics)return [head(),loadingTiles('Loading aggregate listening data…')];
  const a=adminAnalytics;
  return [head(btn('Refresh',()=>loadAdmin('analytics'))),
    statTiles([['Users',number(a.totals?.users)],['Recorded plays',number(a.totals?.plays),'Across all Library activity'],['Playlists',number(a.totals?.playlists),'Created by users']]),
    el('div',{className:'twocol'},
      rankList('Most active accounts',(a.by_user||[]).map(u=>({name:u.name||'Unknown',sub:plural(u.heard||0,'track')+' heard',value:u.plays||0,text:plural(u.plays||0,'play')})),'No listening yet.'),
      rankList('Most replayed tracks',(a.most_replayed||[]).map(t=>({name:t.title||'Untitled',sub:t.artist||'',value:t.plays||0,text:plural(t.plays||0,'play')})),'No replays yet.'))];
}
function editorialPage(){
  if(!adminAnnouncement)loadAnnouncement();
  const text=field('Platform announcement',{value:adminAnnouncement?.text||'',maxLength:500});
  const kind=el('select',{className:'pop',ariaLabel:'Announcement style'},
    ...[['info','Information'],['success','Positive'],['warning','Warning']].map(([v,n])=>el('option',{value:v,textContent:n,selected:(adminAnnouncement?.kind||'info')===v})));
  const preview=el('div',{className:'notice',role:'status'});
  const show=()=>{preview.className='notice '+kind.value;preview.textContent=text.value.trim()||'Your announcement will look like this.';preview.style.opacity=text.value.trim()?1:.6};
  text.oninput=show;kind.onchange=show;show();
  const save=async()=>{if(await act('admin_announcement',{text:text.value,kind:kind.value,expires:0,actor:S.user.name||S.user.username||'Administrator'})){adminAnnouncement=null;loadAnnouncement();toast('Announcement saved')}};
  return [pageHead('editorial','Editorial studio','Control platform-wide curation and service announcements.'),
    heading('Platform announcement'),
    gpanel(null,el('p',{className:'dim',textContent:'Shown to everyone on this server while it is active.'}),el('div',{className:'bar fieldrow'},text,kind),preview,
      el('div',{className:'bar'},btn('Publish',save,'main'),btn('Clear',async()=>{if(await act('admin_announcement',{text:'',kind:'info',expires:0,actor:S.user.name||S.user.username||'Administrator'})){adminAnnouncement={active:false};text.value='';show();toast('Announcement cleared')}}))),
    heading('Homepage curation'),card(setting('Homepage sections','Choose and reorder Discover/Home sections',btn('Open layout editor',()=>go('settings'))))];
}
function auditPage(){
  const head=(...a)=>pageHead('audit','Security and audit','Administrative changes are recorded with who made them, what they touched and when.',...a);
  if(!adminAudit)loadAdmin('audit');
  if(!adminAudit)return [head(),loadingTiles('Loading administrative events…')];
  const events=(adminAudit.events||[]).map(e=>el('li',{},el('span',{className:'dot'}),
    el('div',{},el('b',{textContent:e.action}),el('small',{className:'dim',textContent:[e.actor,e.target,e.detail].filter(Boolean).join(' · ')})),el('time',{className:'dim',textContent:when(e.at)})));
  return [head(btn('Refresh',()=>loadAdmin('audit'))),
    events.length?gpanel(null,el('ol',{className:'timeline'},events)):emptyState('audit','No administrative events yet','Changes made by administrators, such as new roles and signed-out sessions, appear here.')];
}
function integrationsPage(){
  const list=(S.providers||[]).filter(p=>p.kind==='metadata'||p.kind==='music');
  return [pageHead('integrations','Integrations','Built-in sources and lookups. Tessera does not load third-party plugins, and provider keys stay on this server.',btn('Open Settings',()=>go('settings'))),
    list.length?el('div',{className:'provs'},list.map(p=>el('div',{className:'prov glass'},el('span',{className:'ptile',ariaHidden:'true'},icon(p.kind==='metadata'?'tag':'music')),
      el('div',{},el('b',{textContent:p.name}),el('small',{className:'dim',textContent:p.kind==='metadata'?'Metadata':'Music source'})),el('span',{className:'taskstatus completed',textContent:'Enabled'})))):
      emptyState('integrations','No integrations added','Add a music source or a metadata lookup in Settings.',btn('Open Settings',()=>go('settings'),'main'))];
}
function streamingPage(){
  const head=(...a)=>pageHead('streaming','Streaming control','Playback is inferred from recent player heartbeats. Delivery numbers are estimates since the server started.',...a);
  if(!adminStreaming)loadAdmin('streaming');
  if(!adminStreaming)return [head(),loadingTiles('Loading live streams…')];
  const s=adminStreaming,delivery=s.delivery||{},resources=s.resources||{};
  const bytes=n=>n>=1024**3?(n/1024**3).toFixed(1)+' GB':n>=1024**2?(n/1024**2).toFixed(1)+' MB':number(n)+' bytes';
  const streams=(s.active||[]).map(row=>el('div',{className:'taskrun'},
    el('div',{className:'taskrun-top'},el('b',{textContent:row.name}),el('span',{className:'taskstatus running',textContent:row.quality||'stream'})),
    el('div',{className:'dim taskmessage',textContent:[row.device_id,row.kind].filter(Boolean).join(' · ')})));
  const failures=(s.failures||[]).map(f=>el('div',{className:'taskrun'},el('b',{textContent:f.action}),el('div',{className:'dim taskmessage',textContent:f.detail||f.target||''})));
  const quality=Object.entries(s.quality||{}).map(([q,n])=>({name:q,sub:'Active streams',value:Number(n),text:number(n)}));
  const queues=(s.queues||[]).map(q=>({name:cap(q.status),sub:'Task runs',value:Number(q.tasks),text:number(q.tasks)}));
  return [head(btn('Refresh',()=>loadAdmin('streaming'))),
    heading('Live delivery'),
    statTiles([['Active deliveries',number(delivery.active),'HTTP media streams'],['Bytes served',bytes(delivery.bytes),'Since server start'],['Streams started',number(delivery.started),'Since server start'],
      ['Delivery failures',number(delivery.failed+(s.delivered_failures||[]).filter(f=>String(f.path||'').startsWith('browser:')).length),'Server and browser reports']]),
    heading('Server resources'),
    statTiles([['Process memory',bytes(resources.rss_bytes),'Resident memory'],['CPU',resources.cpu_percent!=null?Number(resources.cpu_percent).toFixed(1)+'%':number(resources.cpu_ticks)+' ticks','Platform-specific process metric'],['Platform',resources.platform||'unknown','Runtime platform']]),
    heading('Active streams'),streams.length?gpanel(null,streams):emptyState('wave','No active streams','Streams appear here while someone is listening.'),
    el('div',{className:'twocol'},rankList('Quality distribution',quality,'No quality data yet.'),rankList('Background queues',queues,'No queued tasks.')),
    heading('Recent playback failures'),failures.length?gpanel(null,failures):el('p',{className:'dim',textContent:'No recorded playback failures.'})];
}
let eqSel=2;
const eqHz=f=>f>=1000?(f/1000).toFixed(f>=10000?0:1).replace(/\.0$/,'')+' kHz':Math.round(f)+' Hz';
function eqGraph(afterChange){
  const canvas=el('canvas',{className:'eqgraph',role:'img',ariaLabel:'Equaliser graph. Drag a dot to change a band. Scroll over the graph to change its width.'});
  const LO=Math.log10(20),HI=Math.log10(20000),DB=18;
  const PL=34,PR=16;let W=300;
  const xOf=f=>(Math.log10(f)-LO)/(HI-LO),fOf=x=>Math.pow(10,LO+Math.min(1,Math.max(0,x))*(HI-LO));
  const px_=f=>PL+xOf(f)*(W-PL-PR),f_=px=>fOf((px-PL)/(W-PL-PR));
  const spec=new Uint8Array(512);let drag=null;
  const draw=()=>{
    if(!canvas.isConnected)return;
    const w=canvas.clientWidth,h=canvas.clientHeight,dpr=Math.min(2,devicePixelRatio||1);W=w;
    if(!w||!h){requestAnimationFrame(draw);return}
    if(canvas.width!==Math.round(w*dpr)||canvas.height!==Math.round(h*dpr)){canvas.width=Math.round(w*dpr);canvas.height=Math.round(h*dpr)}
    const g=canvas.getContext('2d');g.setTransform(dpr,0,0,dpr,0,0);g.clearRect(0,0,w,h);
    const cs=getComputedStyle(canvas),ink=cs.color,accent=cs.getPropertyValue('--accent').trim()||'#0a84ff';
    const y=db=>h/2-db/DB*(h/2-14),bands=eqBands(),on=P.eqOn!==false;
    g.font='11px system-ui,sans-serif';g.textBaseline='middle';
    g.strokeStyle='rgba(127,127,127,.22)';g.fillStyle='rgba(127,127,127,.9)';g.lineWidth=1;
    for(const db of[-12,-6,0,6,12]){g.beginPath();g.moveTo(PL,Math.round(y(db))+.5);g.lineTo(w-PR,Math.round(y(db))+.5);g.globalAlpha=db===0?1:.7;g.stroke();g.globalAlpha=1;g.textAlign='left';g.fillText((db>0?'+':'')+db,4,y(db))}
    for(const f of[50,100,200,500,1000,2000,5000,10000]){const x=Math.round(px_(f))+.5;g.beginPath();g.moveTo(x,0);g.lineTo(x,h);g.stroke();g.textAlign='center';g.fillText(f>=1000?f/1000+'k':f,x,h-6)}
    if(analyser&&!M.paused){
      analyser.getByteFrequencyData(spec);const nyq=(audioCtx?.sampleRate||48000)/2;
      g.beginPath();g.moveTo(PL,h);
      for(let px=PL;px<=w-PR;px+=2){const f=f_(px),bin=Math.min(spec.length-1,Math.round(f/nyq*analyser.frequencyBinCount));g.lineTo(px,h-(spec[bin]/255)*h*.8)}
      g.lineTo(w-PR,h);g.lineTo(PL,h);g.closePath();g.fillStyle='rgba(127,127,127,.22)';g.fill();
    }
    const curve=[];for(let px=PL;px<=w-PR;px+=2){const f=f_(px);let db=0;if(on)for(const b of bands)if(b.on)db+=eqBandDb(b,f);curve.push([px,y(Math.max(-DB,Math.min(DB,db)))])}
    g.beginPath();curve.forEach(([px,py],i)=>i?g.lineTo(px,py):g.moveTo(px,py));
    g.strokeStyle=on?accent:'rgba(127,127,127,.6)';g.lineWidth=2.2;g.stroke();
    g.lineTo(w-PR,y(0));g.lineTo(PL,y(0));g.closePath();g.globalAlpha=.16;g.fillStyle=on?accent:'#888';g.fill();g.globalAlpha=1;
    bands.forEach((b,i)=>{
      const x=px_(b.f),py=y(eqShaped(b)?b.g:0),c=EQ_COLORS[i];
      if(i===eqSel){g.beginPath();g.arc(x,py,15,0,7);g.strokeStyle=c;g.globalAlpha=.4;g.lineWidth=3;g.stroke();g.globalAlpha=1}
      g.beginPath();g.arc(x,py,10,0,7);g.fillStyle=b.on&&on?c:'rgba(127,127,127,.18)';g.fill();g.lineWidth=1.5;g.strokeStyle=c;g.stroke();
      g.fillStyle=b.on&&on?'#111':ink;g.textAlign='center';g.fillText(String(i+1),x,py+.5);
    });
    requestAnimationFrame(draw);
  };
  const where=e=>{const r=canvas.getBoundingClientRect();return[e.clientX-r.left,e.clientY-r.top,r.width,r.height]};
  const hit=(px,py,w,h)=>{let best=-1,bd=1e9;eqBands().forEach((b,i)=>{const d=Math.hypot(px_(b.f)-px,h/2-(eqShaped(b)?b.g:0)/DB*(h/2-14)-py);if(d<bd){bd=d;best=i}});return bd<(matchMedia('(pointer:coarse)').matches?26:18)?best:-1};
  canvas.onpointerdown=e=>{
    const [px,py,w,h]=where(e),i=hit(px,py,w,h);if(i<0)return;
    eqSel=i;drag=i;canvas.setPointerCapture(e.pointerId);e.preventDefault();afterChange(true);
  };
  canvas.onpointermove=e=>{
    if(drag==null)return;const [px,py,w,h]=where(e),bands=eqBands(),b=bands[drag];
    b.on=true;b.f=Math.round(f_(px));
    if(eqShaped(b))b.g=Math.round(Math.max(-DB,Math.min(DB,(h/2-py)/(h/2-14)*DB))*2)/2;
    P.eqb=bands;P.eqPreset='custom';applySound();afterChange(false);
  };
  const end=()=>{if(drag!=null){drag=null;pref();afterChange(true)}};
  canvas.onpointerup=end;canvas.onpointercancel=end;
  canvas.ondblclick=e=>{const [px,py,w,h]=where(e),i=hit(px,py,w,h);if(i<0)return;const bands=eqBands();bands[i].on=!bands[i].on;eqSel=i;P.eqb=bands;P.eqPreset='custom';applySound();pref();afterChange(true)};
  canvas.addEventListener('wheel',e=>{
    const bands=eqBands(),b=bands[eqSel];if(!b)return;e.preventDefault();
    b.q=Math.round(Math.max(.1,Math.min(12,b.q*Math.exp(-e.deltaY*.0025)))*100)/100;b.on=true;
    P.eqb=bands;P.eqPreset='custom';applySound();afterChange(false);clearTimeout(canvas._t);canvas._t=setTimeout(()=>{pref();afterChange(true)},300);
  },{passive:false});
  requestAnimationFrame(draw);
  return canvas;
}
function soundSettings(){
  const set=(k,v)=>{P[k]=v;pref();applySound();drawSettings()};
  const names=Object.entries(EQ_PRESETS).map(([id,[n]])=>[id,n]).concat(Object.keys(P.eqPresets||{}).map(n=>['u:'+n,n]));
  const choose=id=>{
    const b=id.startsWith('u:')?(P.eqPresets||{})[id.slice(2)]:EQ_PRESETS[id]?.[1];
    if(!b)return; P.eqb=b.map(x=>({...x}));P.eqPreset=id;pref();applySound();drawSettings();
  };
  const controls=el('div',{className:'eqctl'});
  const fill=live=>{
    const bands=eqBands(),b=bands[eqSel],save=patch=>{Object.assign(b,patch);P.eqb=bands;P.eqPreset='custom';pref();applySound();drawSettings()};
    if(live&&controls.dataset.sel===String(eqSel)&&controls.children.length){
      const q=sel=>controls.querySelector(sel);
      if(q('[data-k=f]'))q('[data-k=f]').value=b.f;if(q('[data-k=g]'))q('[data-k=g]').value=b.g;if(q('[data-k=q]'))q('[data-k=q]').value=b.q;return;
    }
    controls.dataset.sel=String(eqSel);
    const num=(k,label,min,max,step,on)=>{
      const input=el('input',{type:'number',min,max,step,value:b[k],disabled:!on,ariaLabel:label+' of band '+(eqSel+1),onchange:ev=>{const v=Number(ev.target.value);if(Number.isFinite(v))save({[k]:Math.max(min,Math.min(max,v))})}});
      input.dataset.k=k;
      return el('label',{className:'eqf'},el('small',{className:'dim',textContent:label}),input);
    };
    controls.replaceChildren(
      el('span',{className:'eqdot',style:'background:'+EQ_COLORS[eqSel],textContent:String(eqSel+1)}),
      el('label',{className:'eqf'},el('small',{className:'dim',textContent:'Type'}),popup('Band '+(eqSel+1)+' type',b.type,Object.entries(EQ_TYPES).map(([id,[n]])=>[id,n]),v=>save({type:v,...(v==='lowcut'||v==='highcut'||v==='notch'?{g:0}:{})}))),
      num('f','Frequency (Hz)',20,20000,1,true),num('g','Gain (dB)',-18,18,.5,eqShaped(b)),num('q','Width (Q)',.1,12,.05,true),
      flip('Band '+(eqSel+1)+' on',b.on,v=>save({on:v})));
  };
  const graph=eqGraph(full=>fill(!full));
  fill(false);
  const save=()=>{
    const name=(prompt('Name this preset')||'').trim().slice(0,24);if(!name)return;
    P.eqPresets={...(P.eqPresets||{}),[name]:eqBands()};P.eqPreset='u:'+name;pref();drawSettings();toast('Preset saved');
  };
  const del=()=>{const id=P.eqPreset||'';if(!id.startsWith('u:'))return;const m={...(P.eqPresets||{})};delete m[id.slice(2)];P.eqPresets=m;P.eqPreset='flat';pref();drawSettings()};
  return [card(
      setting('Equaliser','Shape the sound for this device',flip('Equaliser',P.eqOn!==false,v=>set('eqOn',v))),
      setting('Preset','',popup('Equaliser preset',P.eqPreset||'flat',P.eqPreset==='custom'?[['custom','Custom'],...names]:names,choose))),
    P.eqOn!==false?el('div',{className:'glass set eqpanel'},graph,controls,el('p',{className:'dim eqhint',textContent:'Drag a dot to set frequency and gain. Scroll over the graph to change its width. Double-click a dot to switch the band on or off.'})):null,
    P.eqOn!==false?el('div',{className:'bar'},pill('Save as preset',save),pill('Reset to flat',()=>choose('flat')),(P.eqPreset||'').startsWith('u:')?pill('Delete preset',del):null):null,
    card(
      setting('Level volume between songs','Uses ReplayGain tags, or measures the song if it has none',popup('Volume levelling',P.level||'track',[['off','Off'],['track','Song by song'],['album','Keep albums together']],v=>{P.level=v;pref();for(const m of media)if(m._loudFor)loudnessFor(m,m._loudFor);drawSettings()})),
      setting('Prevent clipping','Lowers the volume when boosts would distort',flip('Prevent clipping',P.noclip!==false,v=>set('noclip',v))),
      setting('Mono output','Play both channels as one',flip('Mono output',!!P.mono,v=>set('mono',v))))];
}
