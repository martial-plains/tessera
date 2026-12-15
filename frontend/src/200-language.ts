/* ---------- Languages ---------- */
const LANG={code:'en',dict:new Map(),pat:[],list:null,obs:null};
function LOC(){return LANG.code==='en'?undefined:LANG.code}
const SKIP_TR='script,style,textarea,input,pre,#lines,.say,.who,.txt,[translate=no]';
const TR_ATTRS=['aria-label','title','placeholder','alt'];
const trNodes=new WeakMap(),trAttrs=new WeakMap();
function trLookup(text){
  const v=LANG.dict.get(text);if(v)return v;
  if(text.includes(' · ')){  // "2018 · 2 discs · 6 songs": translate each part
    let any=false;const parts=text.split(' · ').map(x=>{const t=trLookup(x);if(t)any=true;return t||x});
    if(any)return parts.join(' · ');
  }
  for(const [re,out] of LANG.pat){const m=re.exec(text);if(m)return out.replace(/\{(\d)\}/g,(_,i)=>m[+i+1]??'')}
  return null;
}
const trWords=s=>trLookup(String(s).replace(/\s+/g,' ').trim());
function trText(node){
  const p=node.parentElement;if(!p||p.closest(SKIP_TR))return;
  const raw=node.nodeValue,info=trNodes.get(node);
  const en=info&&raw===info.out?info.en:raw;
  const m=/^(\s*)([\s\S]*?)(\s*)$/.exec(en);if(!m[2])return;
  const out=LANG.code==='en'?null:trLookup(m[2].replace(/\s+/g,' '));
  const next=out?m[1]+out+m[3]:en;
  if(info||out)trNodes.set(node,{en,out:next});
  if(node.nodeValue!==next)node.nodeValue=next;
}
function trAttr(elm,name){
  const raw=elm.getAttribute(name);if(raw==null||elm.closest?.(SKIP_TR)&&elm.tagName!=='INPUT'&&elm.tagName!=='TEXTAREA')return;
  const map=trAttrs.get(elm)||{},info=map[name],en=info&&raw===info.out?info.en:raw;
  const out=LANG.code==='en'?null:trWords(en),next=out||en;
  if(info||out){map[name]={en,out:next};trAttrs.set(elm,map)}
  if(raw!==next)elm.setAttribute(name,next);
}
function trTree(root){
  if(!root)return;
  if(root.nodeType===3){trText(root);return}
  if(root.nodeType!==1)return;
  const w=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);let n;while((n=w.nextNode()))trText(n);
  const sel=TR_ATTRS.map(a=>'['+a+']').join(',');
  if(root.matches?.(sel))TR_ATTRS.forEach(a=>root.hasAttribute(a)&&trAttr(root,a));
  root.querySelectorAll(sel).forEach(e=>TR_ATTRS.forEach(a=>e.hasAttribute(a)&&trAttr(e,a)));
}
let trQueue=new Set(),trScheduled=false;
function noteMut(m){
  if(m.type==='childList')m.addedNodes.forEach(n=>trLater({kind:'tree',node:n}));
  else if(m.type==='characterData')trLater({kind:'tree',node:m.target});
  else if(m.type==='attributes')trLater({kind:'attr',node:m.target,name:m.attributeName});
}
function trFlush(){
  trScheduled=false;
  if(LANG.obs)for(const m of LANG.obs.takeRecords())noteMut(m);
  const batch=[...trQueue];trQueue=new Set();
  for(const x of batch){if(x.kind==='attr')trAttr(x.node,x.name);else trTree(x.node)}
  LANG.obs?.takeRecords(); // drop the changes made just now
}
function trLater(x){trQueue.add(x);if(!trScheduled){trScheduled=true;queueMicrotask(trFlush)}}
function watchTr(){
  if(LANG.code==='en'){LANG.obs?.disconnect();return}
  if(!LANG.obs)LANG.obs=new MutationObserver(muts=>muts.forEach(noteMut));
  LANG.obs.observe(document.body,{subtree:true,childList:true,characterData:true,attributes:true,attributeFilter:TR_ATTRS});
}
function buildTable(strings){
  LANG.dict=new Map();LANG.pat=[];
  for(const [k,v] of Object.entries(strings||{})){
    if(typeof v!=='string'||!v.trim())continue;
    if(/\{\d\}/.test(k)){
      const parts=k.split(/\{\d\}/),re=new RegExp('^'+parts.map(x=>x.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('(.+?)')+'$');
      LANG.pat.push([re,v,k.length]);
    }else LANG.dict.set(k,v);
  }
  LANG.pat.sort((a,b)=>b[2]-a[2]);LANG.pat=LANG.pat.map(([r,v])=>[r,v]);
}
async function setLanguage(code,save){
  let strings={};
  if(code!=='en'){const d=await api('lang/'+code);strings=d?.strings||{}}
  LANG.code=code;buildTable(strings);document.documentElement.lang=code;
  if(save)try{localStorage.setItem('tessera:lang',code)}catch{}
  watchTr();trTree(document.body);LANG.obs?.takeRecords();
}
async function initLanguage(){
  let code='';try{code=localStorage.getItem('tessera:lang')||''}catch{}
  if(!code){
    const want=(navigator.languages||[navigator.language]).map(l=>String(l).slice(0,2).toLowerCase()).find(l=>['da','de','is','ja','ko','ru','sv'].includes(l));
    if(!want)return;
    const d=await api('lang/'+want);if(!d||!Object.keys(d.strings||{}).length)return;code=want;
  }
  if(code!=='en')await setLanguage(code,false);
}
for(const name of ['alert','confirm','prompt']){const real=window[name].bind(window);window[name]=(msg,...rest)=>real(msg&&LANG.code!=='en'?(trWords(msg)||msg):msg,...rest)}
function languageSettings(){
  if(!LANG.list){api('langs').then(d=>{LANG.list=d||{languages:[],total:0};if(page==='settings')drawSettings()});return loadingTiles('Loading languages…')}
  const {languages,total,folder}=LANG.list;
  const rows=languages.map(l=>{
    const pct=l.code==='en'?100:total?Math.round(100*l.done/total):0,on=LANG.code===l.code;
    const radio=el('input',{type:'radio',name:'language',checked:on,onchange:async()=>{await setLanguage(l.code,true);drawSettings()}});radio.setAttribute('aria-label',l.native+', '+l.name);
    return el('label',{className:'langrow'+(on?' on':'')},radio,(()=>{const n=el('span',{className:'langname'},el('b',{textContent:l.native}),el('small',{className:'dim',textContent:l.name}));n.setAttribute('translate','no');return n})(),
      el('small',{className:'dim langpct',textContent:l.code==='en'?'Complete':pct?pct+'% translated':'Not translated yet'}))});
  return [gpanel(null,el('p',{className:'dim',textContent:'Pick the language for menus and buttons. Anything without a translation shows in English. Dates and numbers follow the language too.'}),el('div',{className:'langs'},rows)),
    gpanel('Add or improve a translation',el('p',{className:'dim',textContent:'Each language is a plain JSON file that pairs English text with its translation. Download the template, fill in the values, and save it as a file named after the language code, for example de.json, in the lang folder'+(folder?' at '+folder:' next to the database')+'. Then reopen the app. Text like {0} stands for a number or name and must stay in the translation.'}),
      el('div',{className:'bar'},btn('Download template',()=>{const a=el('a',{href:'/api/lang_template',download:'tessera-template.json'});document.body.append(a);a.click();a.remove()}),
        btn('Reload translations',async()=>{LANG.list=null;await setLanguage(LANG.code,false);drawSettings()})))];
}

function securityPage(){
  const head=(...a)=>pageHead('security','Security','Sign-in activity and the rules that protect accounts.',...a);
  if(!adminSecurity)loadAdmin('security');
  if(!adminSecurity)return [head(),loadingTiles('Loading security events…')];
  const s=adminSecurity;
  const clear=async()=>{if(confirm('Clear failed sign-in history?'))if(await act('admin_clear_failed_logins')){toast('Failed login history cleared');loadAdmin('security')}};
  const events=(s.events||[]).slice(0,100).map(e=>el('li',{},el('span',{className:'dot '+(e.success?'good':'bad')}),
    el('div',{},el('b',{textContent:e.username}),el('small',{className:'dim',textContent:e.success?'Signed in':'Failed attempt'})),el('time',{className:'dim',textContent:when(e.at)})));
  const sessions=(s.recent_sessions||[]).slice(0,50).map(x=>el('li',{},el('span',{className:'dot'}),el('div',{},el('b',{textContent:x.name}),el('small',{className:'dim',textContent:'Session created'})),el('time',{className:'dim',textContent:when(x.made)})));
  return [head(btn('Refresh',()=>loadAdmin('security')),btn('Clear failed logins',clear)),
    statTiles([['Failed attempts',number(s.failed_24h),'In the last 24 hours']]),
    card(serverFlip('Lock accounts after failed attempts','login_lockout','Temporarily blocks repeated username/password failures'),
      serverFlip('Require two-factor authentication','require_2fa','Unenrolled accounts can only access setup until they verify an authenticator app'),
      serverFlip('Allow outside apps','api_enabled','Lets other apps and web pages sign in with access tokens. Turn off to block them all at once')),
    ipCard(),
    heading('Recent sign-ins'),events.length?gpanel(null,el('ol',{className:'timeline'},events)):emptyState('security','No sign-ins recorded','Successful and failed sign-ins appear here.'),
    heading('Recently active sessions'),sessions.length?gpanel(null,el('ol',{className:'timeline'},sessions)):el('p',{className:'dim',textContent:'No sessions yet.'})];
}
function curationAdminPage(){
  const head=(...a)=>pageHead('curation','Curation','Highlight music on the Home page and set the order of its sections for everyone.',...a);
  if(!adminCuration)loadAdmin('curation');
  if(!adminCuration)return [head(),loadingTiles('Loading curation choices…')];
  const c=adminCuration;
  const set=(key,value,label)=>act('admin_set_curation',{key,value}).then(ok=>{if(ok)toast(label+' saved')});
  const album=el('select',{className:'pop',ariaLabel:'Featured album'},el('option',{value:'',textContent:'No featured album'}),...(c.albums||[]).map(a=>el('option',{value:a.album,textContent:a.album,selected:c.featured_album===a.album})));
  const artist=el('select',{className:'pop',ariaLabel:'Featured artist'},el('option',{value:'',textContent:'No featured artist'}),...(c.artists||[]).map(a=>el('option',{value:a.artist,textContent:a.artist,selected:c.featured_artist===a.artist})));
  const playlist=el('select',{className:'pop',ariaLabel:'Featured playlist'},el('option',{value:'',textContent:'No featured playlist'}),...(c.playlists||[]).map(p=>el('option',{value:String(p.id),textContent:p.name,selected:c.featured_playlist===String(p.id)})));
  const featuredCard=card(
    setting('Featured album','Homepage highlight',el('div',{className:'bar'},album,btn('Save',()=>set('featured_album',album.value,'Featured album')))),
    setting('Featured artist','Homepage highlight',el('div',{className:'bar'},artist,btn('Save',()=>set('featured_artist',artist.value,'Featured artist')))),
    setting('Featured playlist','Pinned editorial playlist',el('div',{className:'bar'},playlist,btn('Save',()=>set('featured_playlist',playlist.value,'Featured playlist')))));
  let sections=c.home_sections?.length?[...c.home_sections]:['pins','upnext','recent','fresh','stations'];
  const layoutRows=el('div',{className:'edit inline'});
  const drawLayout=()=>{
    const active=sections.map(id=>sortable('global-home-layout',el('div',{className:'editrow'},
      grip(HOME[id],(from,to)=>{sections=moved(sections,from,to);drawLayout()}),
      el('span',{className:'grow',textContent:HOME[id]}),
      ib('trash','Remove '+HOME[id],()=>{sections=sections.filter(x=>x!==id);drawLayout()}))));
    const inactive=Object.keys(HOME).filter(id=>!sections.includes(id)).map(id=>el('div',{className:'editrow'},
      el('span',{className:'grow dim',textContent:HOME[id]}),btn('Add '+HOME[id],()=>{sections.push(id);drawLayout()})));
    layoutRows.replaceChildren(...active,...inactive);
  };
  drawLayout();
  const layoutCard=gpanel(null,
    el('p',{className:'dim',textContent:c.home_sections?.length?'This shared order replaces each person’s own Home order.':'No shared order is saved, so everyone keeps their own Home layout.'}),
    layoutRows,
    el('div',{className:'bar'},
      btn('Save shared layout',async()=>{if(await act('admin_set_home_layout',{sections})){c.home_sections=[...sections];toast('Shared homepage layout saved')}},'main'),
      btn('Use personal layouts',async()=>{if(await act('admin_set_home_layout',{sections:[]})){c.home_sections=[];toast('Personal Home layouts restored')}})));
  return [head(),heading('Featured content'),featuredCard,heading('Homepage layout'),layoutCard];
}
function recommendationsPage(){
  const head=(...a)=>pageHead('recommendations','Recommendation controls','Tune how suggestions are made, and keep chosen music out of them.',...a);
  if(!adminRecommendations)loadAdmin('recommendations');
  if(!adminRecommendations)return [head(),loadingTiles('Loading recommendation settings…')];
  const r=adminRecommendations;
  const slider=(key,label,note,current)=>{
    const out=el('output',{textContent:String(current??0)}),input=el('input',{type:'range',min:0,max:100,value:current??0,ariaLabel:label,
      oninput(){out.textContent=this.value},onchange(){act('admin_set_recommendation',{key,value:String(this.value)})}});
    return el('div',{className:'slider'},el('div',{},el('b',{textContent:label}),el('small',{className:'dim',textContent:note})),out,input);
  };
  const kind=el('select',{className:'pop',ariaLabel:'Exclusion type'},...[['artist','Artist'],['genre','Genre'],['recording','Recording']].map(([v,n])=>el('option',{value:v,textContent:n})));
  const value=field('Artist, genre or recording');
  const add=async()=>{if(await act('admin_recommendation_exclude',{kind:kind.value,value:value.value}))loadAdmin('recommendations')};
  return [head(),
    heading('Weighting'),gpanel(null,slider('recommendation_weight_history','Listening history','How much what people played counts',r.history),
      slider('recommendation_weight_familiarity','Familiarity','Favour music people already know',r.familiarity),
      slider('recommendation_discovery','Discovery','Favour music people have not heard yet',r.discovery)),
    heading('Exclusions'),gpanel(null,el('form',{className:'bar fieldrow',onsubmit:e=>{e.preventDefault();add()}},kind,value,btn('Exclude',add)),
      (r.exclusions||[]).length?(r.exclusions||[]).map(e=>setting(e.value,e.kind,pill('Remove',()=>act('admin_recommendation_unexclude',{kind:e.kind,value:e.value}).then(()=>loadAdmin('recommendations')),'Remove'))):
        el('p',{className:'dim',textContent:'Nothing is excluded.'})),
    rankList('Rarely recommended tracks',(r.rare||[]).slice(0,30).map(t=>({name:t.title||'Untitled',sub:t.artist||'',value:t.plays||0,text:plural(t.plays||0,'play')})),'No tracks to show yet.')];
}
function playlistIntelligencePage(){
  const head=(...a)=>pageHead('playlist_intelligence','Playlist intelligence','How each playlist flows: length, artist changes and genre mix.',...a);
  if(!adminPlaylistIntelligence)loadAdmin('playlist_intelligence');
  if(!adminPlaylistIntelligence)return [head(),loadingTiles('Loading playlist analysis…')];
  const seconds=n=>time(Number(n||0)),list=adminPlaylistIntelligence.playlists||[];
  return [head(btn('Refresh',()=>loadAdmin('playlist_intelligence'))),
    list.length?el('div',{className:'provs'},list.map(p=>el('div',{className:'gpanel glass plstat'},el('b',{textContent:p.name}),
      el('div',{className:'chips2'},[plural(p.tracks,'track'),seconds(p.seconds),plural(p.abrupt_artist_changes,'artist change'),p.genre_entries+(p.genre_entries===1?' genre entry':' genre entries')].map(t=>el('span',{className:'taskstatus',textContent:t})))))):
      emptyState('playlists','No playlists yet','Playlists people create are analysed here.')];
}
function tasksPage(){
  if(taskHistory===null)loadTasks();
  if(healthInfo===null)loadAdminHealth();
  const active=new Set((taskHistory||[]).filter(t=>t.status==='running').map(t=>t.task));
  const start=(task,label,description,kind)=>{const b=btn('Run now',()=>runTask(task,kind));b.disabled=active.has(task);return setting(label,description,b)};
  const archiveKind=el('select',{className:'pop',ariaLabel:'Internet Archive collection'},
    ...[['all','All collections'],['music','Music'],['videos','Music videos'],['podcasts','Podcasts']].map(([value,label])=>el('option',{value,textContent:label})));
  const archiveButton=btn('Run import',()=>runTask('archive_import',archiveKind.value));
  archiveButton.disabled=active.has('archive_import')||!has('Internet Archive');
  const history=(taskHistory||[]).length?(taskHistory||[]).map(t=>{
    const actions=el('div',{className:'bar taskactions'});
    if(t.status==='running')actions.append(btn('Cancel',()=>cancelTask(t.id)));
    else actions.append(btn('Retry',()=>retryTask(t.id)));
    return el('div',{className:'taskrun'},
      el('div',{className:'taskrun-top'},el('b',{textContent:t.label}),el('span',{className:'taskstatus '+t.status,textContent:cap(t.status)})),
      el('div',{className:'dim taskmessage',textContent:t.message}),
      el('small',{className:'dim',textContent:new Date(t.started*1000).toLocaleString(LOC())}),actions);
  }):el('p',{className:'dim',textContent:taskHistory===null?'Loading task history…':'No task runs yet.'});
  const often=[['0','Only when asked'],['1','Every hour'],['6','Every 6 hours'],['24','Once a day']];
  const backups=[['0','Off'],['24','Daily'],['168','Weekly']];
  const keep=[['1','1 backup'],['3','3 backups'],['5','5 backups'],['7','7 backups'],['14','14 backups'],['30','30 backups']];
  const backupFile=el('input',{type:'file',accept:'.db,.sqlite',hidden:true,onchange(){const file=this.files[0];this.value='';if(file)checkBackup(file)}});
  const health=healthInfo?card(
    setting('Database integrity','PRAGMA quick_check',el('span',{className:'taskstatus '+(healthInfo.database==='ok'?'completed':'failed'),textContent:healthInfo.database})),
    ...Object.entries(healthInfo.counts||{}).map(([k,v])=>setting(cap(k.replace('_',' ')),'',el('span',{className:'dim value',textContent:k==='database_bytes'?(v/1048576).toFixed(1)+' MB':Number(v).toLocaleString(LOC())}))),
    setting('Background activity','',el('span',{className:'dim value',textContent:[healthInfo.scan_running?'Music scan':'',healthInfo.podcast_refresh_running?'Podcast refresh':''].filter(Boolean).join(', ')||'Idle'})),
    setting('Providers','Configured on this server',el('span',{className:'dim value',textContent:(healthInfo.providers||[]).map(p=>p.name).join(', ')||'None'}))):el('p',{className:'dim',textContent:'Loading server health…'});
  return [pageHead('tasks','Server tasks','Run and monitor background work on this server. Recent task history is saved across restarts.',btn('Refresh',loadTasks)),
    heading('Run a task'),
    card(start('scan','Scan music','Find new and changed files in your music sources.','scan'),
      start('podcast_refresh','Refresh podcast feeds','Update episodes for subscribed shows.','podcast_refresh'),
      start('matches','Find duplicate recordings','Compare audio and show possible matches.','matches'),
      has('MusicBrainz')?start('fill_genres','Fill missing genres','Look up genre tags for artists.','fill_genres'):setting('Fill missing genres','Add the MusicBrainz provider in Settings > Metadata to enable this task.'),
      start('maintenance','Check and optimize database','Check database integrity and let SQLite optimize its indexes.','maintenance'),
      start('backup','Create database backup','Save a private backup beside the database.','backup'),
      setting('Import Internet Archive',has('Internet Archive')?'Choose a collection to add':'Add the Internet Archive provider to enable imports.',el('div',{className:'bar'},archiveKind,archiveButton))),
    heading('Schedules'),
    card(serverMenu('Music scan','rescan_hours',often,'Folders and connected servers'),
      serverMenu('Podcast refresh','feeds_hours',often,'All subscribed feeds'),
      serverMenu('Automatic backup','backup_hours',backups,'Saved in a private backups folder beside the database'),
      serverMenu('Backups to keep','backup_keep',keep,'Older automatic backups are deleted after each successful backup')),
    heading('Server health'),btn('Refresh health',loadAdminHealth),health,
    heading('Backup checks'),
    card(setting('Validate a backup','Check an existing backup without restoring it.',el('div',{className:'bar'},backupFile,btn('Choose backup',()=>backupFile.click())))),
    heading('Recent runs'),
    card(history),(taskHistory||[]).some(t=>t.status!=='running')?btn('Clear finished history',clearTaskHistory):null];
}
function libraryIntelligencePage(){
  if(!libraryReport&&!libraryReportLoading)loadLibraryReport();
  if(!libraryReport)return [el('div',{className:'dhead'},el('h1',{textContent:'Music library intelligence'}),btn('Refresh',loadLibraryReport)),
    el('p',{className:'dim',role:'status',textContent:libraryReportLoading?'Inspecting the music library…':'Could not load the library report.'})];
  const report=libraryReport,number=n=>Number(n||0).toLocaleString(LOC()),bytes=n=>n>=1024**3?(n/1024**3).toFixed(1)+' GB':n>=1024**2?(n/1024**2).toFixed(1)+' MB':number(n)+' bytes';
  const gaps=Object.entries(report.missing_counts||{}).map(([key,value])=>setting(cap(key.replace('_',' ')),'Records missing this field',el('span',{className:'dim value',textContent:number(value)})));
  const songs=(report.incomplete||[]).map(s=>el('div',{className:'taskrun'},
    el('div',{className:'taskrun-top'},el('b',{textContent:[s.artist,s.title].filter(Boolean).join(' — ')||'(Untitled recording)'}),
      s.id&&byId.has(s.id)?btn('Play',()=>play(byId.get(s.id))):null),
    el('div',{className:'dim taskmessage',textContent:[s.album,s.missing?.join(', ')].filter(Boolean).join(' · ')})));
  const missingFiles=(report.missing_files||[]).map(f=>el('div',{className:'taskrun'},
    el('b',{textContent:f.path}),el('div',{className:'dim taskmessage',textContent:f.folder||''})));
  const sources=(report.unavailable_sources||[]).map(s=>el('div',{className:'taskrun'},
    el('b',{textContent:s.name||s.path}),el('div',{className:'dim taskmessage',textContent:s.path})));
  const qualities=(report.quality||[]).map(q=>el('div',{className:'taskrun'},
    el('div',{className:'taskrun-top'},el('b',{textContent:q.format||'Unknown format'}),el('span',{className:'dim',textContent:plural(q.files,'file')})),
    el('div',{className:'dim taskmessage',textContent:[q.lossless+' lossless',q.max_bits?q.max_bits+'-bit max':'',q.max_rate?Math.round(q.max_rate/1000)+' kHz max':'',q.max_bitrate?Math.round(q.max_bitrate/1000)+' kbps max':''].filter(Boolean).join(' · ')})));
  const duplicates=(report.duplicate_candidates||[]).map(d=>el('div',{className:'taskrun'},
    el('div',{className:'taskrun-top'},el('b',{textContent:d.song_key}),el('span',{className:'dim',textContent:plural(d.recordings,'recording')})),
    el('div',{className:'dim taskmessage',textContent:'Recording IDs: '+d.ids})));
  const search=field('Search title, artist, album or genre',{type:'search',id:'metadata-search'});
  const batchField=el('select',{className:'pop',ariaLabel:'Batch field'},...['artist','album','genre','release_date','composer'].map(v=>el('option',{value:v,textContent:cap(v.replace('_',' '))})));
  const batchValue=field('New value');
  const batchButton=btn('Apply to selected',()=>batchMetadata(batchField.value,batchValue.value));
  batchButton.disabled=!metadataSelected.size;
  const metadataRows=(metadataResults||[]).map(r=>{
    const selected=metadataSelected.has(r.id);
    const pick=el('button',{type:'button',className:'pick'+(selected?' on':''),ariaLabel:(selected?'Deselect ':'Select ')+(r.title||'recording'),ariaPressed:selected,onclick:()=>{selected?metadataSelected.delete(r.id):metadataSelected.add(r.id);render()}});
    return el('div',{className:'taskrun'},el('div',{className:'taskrun-top'},el('div',{className:'bar'},pick,el('b',{textContent:r.title||'(Untitled)'})),btn('Edit',()=>editMetadata(r))),
      el('div',{className:'dim taskmessage',textContent:[r.artist,r.album,r.genre,[r.disc_number?r.disc_number+'-'+r.track_number:r.track_number].filter(v=>v&&v!=='0').join('')].filter(Boolean).join(' · ')}) );
  });
  return [pageHead('intelligence','Music library intelligence','Read-only audit of library organization, audio copies and connected local sources.',btn('Refresh report',loadLibraryReport),btn('Scan library',()=>runTask('scan'))),
    healthCard(),
    heading('Metadata editor'),
    card(el('form',{className:'bar',onsubmit:e=>{e.preventDefault();searchMetadata(search.value)}},search,worded(el('button',{className:'btn',textContent:'Search'}),'Search')),
      el('div',{className:'bar'},batchField,batchValue,batchButton),
      metadataResults===null?el('p',{className:'dim',textContent:'Search for a track to edit metadata or select records for a batch update.'}):metadataRows.length?card(metadataRows):el('p',{className:'dim',textContent:'No matching recordings.'}),
      el('p',{className:'dim',textContent:metadataSelected.size?plural(metadataSelected.size,'record')+' selected':'No records selected.'}),
      el('div',{className:'bar'},btn('Refresh selected album artwork',async()=>{
        if(!metadataSelected.size)return;
        const selected=[...metadataSelected];
        let refreshed=0;
        for(const id of selected){const r=(metadataResults||[]).find(x=>x.id===id);if(r&&await api('art_refresh',{artist:r.artist||'',album:r.album||''}))refreshed++}
        toast(plural(refreshed,'artwork')+' cache refresh queued');
      }))),
    heading('Library overview'),statTiles([...Object.entries(report.counts||{}).map(([key,value])=>[cap(key),number(value),key==='files'?'Audio and video copies':'']),
      ['Local audio storage',bytes(report.local_audio_bytes),'Existing local files only'],['Database storage',bytes(report.database_bytes),'Database and write-ahead log']]),
    heading('Metadata completeness'),card(gaps),
    report.incomplete_total?el('div',{},heading('Records to review'),report.incomplete_total>songs.length?el('p',{className:'dim',textContent:'Showing the first '+number(songs.length)+' of '+number(report.incomplete_total)}):null,card(songs)):
      el('p',{className:'dim',textContent:'No missing core metadata detected.'}),
    heading('Audio quality by format'),card(qualities.length?qualities:el('p',{className:'dim',textContent:'No audio files are indexed yet.'})),
    heading('Missing or inaccessible files'),
    el('p',{className:'dim',textContent:number(report.missing_files_total)+' local file paths are unavailable. Network and archive URLs are not probed.'}),
    missingFiles.length?card(missingFiles):el('p',{className:'dim',textContent:'No unavailable local files detected.'}),
    heading('Unavailable music folders'),sources.length?card(sources):el('p',{className:'dim',textContent:'All configured local folders are available.'}),
    heading('Possible duplicate recordings'),
    duplicates.length?card(duplicates):el('p',{className:'dim',textContent:'No repeated recording keys detected.'}),
    report.incomplete_total>songs.length||report.missing_files_total>missingFiles.length?el('p',{className:'dim',textContent:'Lists are capped at 100 results per section.'}):null];
}
function libraryPage(id){
  const [,name]=libName(id)||libName('added');
  const mine=S.songs.filter(s=>s.in_library),empty='Your Library is empty. Open the Collection and tap the heart, or use ⋯ then Add to Library.';
  const none=text=>el('p',{className:'dim',textContent:text}),songs=x=>x.length?[playButtons(x),songList(x)]:none(empty);
  const uploads=S.user.uploads||[],fileInput=el('input',{type:'file',multiple:true,accept:'audio/*,video/*',hidden:true,onchange:()=>{const files=[...fileInput.files];fileInput.value='';if(files.length)uploadMusic(files)}}),
    uploadControl=el('div',{className:'card'},fileInput,el('div',{className:'bar'},btn('Upload music',()=>fileInput.click())),
      el('p',{className:'dim',textContent:`${formatBytes(S.user.storage_used||0)} used${Number(S.user.storage_quota)>0?' of '+formatBytes(S.user.storage_quota):' · unlimited storage'}. Individual uploads are limited to 100 MB.`})),
    uploadRows=uploads.length?card(uploads.map(f=>el('div',{className:'row'},
      el('div',{},el('strong',{textContent:f.title||'Untitled'}),el('div',{className:'dim',textContent:(f.artist||'Unknown artist')+' · '+formatBytes(f.bytes||0)})),
      ib('trash','Delete upload',async()=>{if(await act('user_upload_delete',{id:f.id})){await load();toast('Upload deleted')}})))):none('You have not uploaded any music yet.');
  const downloads=S.user.downloads||[],downloadRows=downloads.length?card(downloads.map(d=>el('div',{className:'row'},
    el('div',{},el('strong',{textContent:d.title||'Untitled'}),el('div',{className:'dim',textContent:(d.artist||'Unknown artist')+' · '+formatBytes(d.bytes||0)})),
    ib('trash','Remove download',()=>removeDownload(d.file_id))))):none('No downloaded music yet. Open a song menu and choose Download for offline.');
  const episodes=list=>list.length?endless('lib'+id,list,e=>episodeRow(e,feedOf(e)?.title||'')):none(pods.feeds.length?'Nothing here.':'Subscribe to a show on the Podcasts page.');
  let body;
  if(id==='uploads')body=[uploadControl,uploadRows];
  else if(id==='downloads')body=[
    el('p',{className:'dim',textContent:`${downloads.length} downloaded ${downloads.length===1?'track':'tracks'} · ${formatBytes(downloads.reduce((n,d)=>n+(d.bytes||0),0))}`}),
    downloadRows];
  else if(id==='elsewhere')body=savedPage();
  else if(id==='artists'||id==='albums')body=mine.length?cards(mine,id.slice(0,-1),id.slice(0,-1)):none(empty);
  else if(id==='songs')body=songs(mine);
  else if(id==='favourites')body=[pinButton('favourites'),songs(mine.filter(s=>s.favourite))];
  else if(id==='videos')body=songs(S.songs.filter(s=>s.versions.some(isVideo)));
  else if(id==='genres'){const names=[...new Set(mine.flatMap(genres))].sort(),x=genre?mine.filter(s=>genres(s).includes(genre)):[];
    body=names.length?[tiles(names,genre,n=>mine.filter(s=>genres(s).includes(n)).length,n=>{genre=genre===n?null:n;render()}),x.length?[el('h2',{id:'picked',textContent:genre}),songs(x)]:null]:none(empty)}
  else if(id==='shows')body=pods.feeds.length?endless('myshows',pods.feeds,f=>tileCard(cover(f.title||f.url,f.image),f.title||f.url,f.author||'',()=>go('feed',f.url)),{className:'grid'}):none('Subscribe to a show on the Podcasts page.');
  else if(id==='latest')body=episodes(pods.episodes);
  else if(id==='unplayed')body=episodes(pods.episodes.filter(e=>!e.played));
  else if(id==='videopods')body=episodes(pods.episodes.filter(e=>e.video));
  else if(id==='stations')body=S.stations.length?stationGrid(S.stations,true,'libstations'):none('Save stations on the Radio page.');
  else{
    const all=addedItems(),now=Date.now()/1000;
    body=all.length?[['Today',all.filter(x=>x.at>now-86400)],['This week',all.filter(x=>x.at<=now-86400&&x.at>now-7*86400)],['Earlier',all.filter(x=>x.at<=now-7*86400)]]
      .map(([label,list],i)=>list.length?[el('h2',{textContent:label}),endless('added'+i,list,x=>x.node(),{className:'grid'})]:null):none(empty);
  }
  return [el('h1',{textContent:name}),body];
}
let editingLib=false;
let editingMusic=false,musicSel=new Set();
function sideLibrary(){
  const list=libList(),head=el('h3',{className:'libhead'},'Library',el('button',{type:'button',textContent:editingLib?'Done':'Edit',ariaLabel:editingLib?'Done editing Library':'Edit Library',onclick:()=>{editingLib=!editingLib;render()}}));
  if(!editingLib)return [head,...list.map(id=>{const [,name,pic]=libName(id),on=page==='lib'&&arg===id;
    return el('button',{type:'button',className:'nav'+(on?' on':''),ariaCurrent:on?'page':null,onclick:()=>go('lib',id)},icon(pic),name)})];
  const save=lib=>saveLayout({lib});
  return [head,...[...list,...LIBRARY.map(x=>x[0]).filter(x=>!list.includes(x))].map(id=>{
    const name=libName(id)[1],i=list.indexOf(id),have=i>=0;
    const tick=el('button',{type:'button',className:'tick',textContent:have?'✓':'',ariaLabel:'Show '+name,onclick:()=>save(have?list.filter(x=>x!==id):[...list,id])});
    tick.setAttribute('aria-pressed',have);
    const row=el('div',{className:'libedit'},tick,el('span',{textContent:name}),have?grip(name,(from,to)=>save(moved(list,from,to))):null);
    return have?sortable('lib',row):row;
  })];
}
