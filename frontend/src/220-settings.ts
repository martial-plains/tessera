/* ---------- Settings ---------- */
/* ---------- Provider forms ---------- */
const MUSIC={
  folder:{name:'Folder on this computer',provider:'Filesystem (local disk)',icon:'folder',many:true,about:'Music in a folder on the computer running Tessera.'},
  share:{name:'Network or external storage',provider:'Filesystem (remote share)',icon:'folder',many:true,about:'Connect an SMB network share by entering its details, or use a folder that is already mounted on this computer.'},
  plex:{name:'Plex',provider:'Plex Media Server library',icon:'server',many:true,about:'Connect to a Plex Media Server. Enter your server address (for example http://192.168.1.10:32400) and a Plex token. Token: plex.tv/claim or Plex Settings > Account > Authorized Devices > XML link (X-Plex-Token).'},
  webdav:{name:'WebDAV',provider:'WebDAV',icon:'cloud',many:true,about:'Plays music from a WebDAV folder. Use https where you can.'},
  subsonic:{name:'Navidrome or Subsonic',provider:'Subsonic',icon:'server',many:true,about:'Plays music from a Navidrome, Gonic or other Subsonic server. Use a user name and password made for Tessera.'},
  jellyfin:{name:'Jellyfin',provider:'Jellyfin',icon:'server',many:true,about:'Connect to a Jellyfin server. Use your Jellyfin server address (for example http://192.168.1.10:8096). Sign in with username + password, or leave username empty and paste an API key (Dashboard > API Keys).'},
  bandcamp:{name:'Bandcamp',provider:'Bandcamp',icon:'box',many:true,about:'On bandcamp.com open Fan Settings, then Subsonic, and generate a user name and password. They are not your Bandcamp login.'},
  archive:{name:'Internet Archive',provider:'Internet Archive',icon:'library',many:true,about:'Add one item from archive.org, or import a whole Internet Archive collection in one go.'},
  radio:{name:'RadioBrowser',provider:'RadioBrowser',icon:'radio',about:'A free directory of radio stations. Find them on the Radio page.'},
  tunein:{name:'TuneIn Radio',provider:'TuneIn Radio',icon:'radio',about:'Your search words are sent to TuneIn.'},
  sveriges:{name:'Sveriges Radio',provider:'Sveriges Radio',icon:'radio',about:'Swedish public radio channels, on the Radio page.'},
  ambient:{name:'Ambient sounds',provider:'Ambient sounds',icon:'wave',about:'Noise, rain and waves, made by Tessera.'},
  rss:{name:'Podcast RSS feed',provider:'Podcast RSS feed',icon:'podcasts',about:'Subscribe by link on the Podcasts page.'},
  itunes:{name:'iTunes podcast search',provider:'iTunes podcast search',icon:'podcasts',about:'Your search words are sent to Apple.'}
};
const PLAYERS=['AirPlay','Chromecast','DLNA','Sendspin','Sync group player','Universal player'];
const METADATA=['Wikidata','Cover Art Archive','Deezer','fanart.tv','Genius','Genius lyrics','iTunes artwork','Last.fm','LRCLIB','MusicBrainz','Playlist metadata','TheAudioDB','Wikipedia'];
const KEYS={'Genius':'Access token','fanart.tv':'API key','Last.fm':'API key','TheAudioDB':'API key (leave empty for their free one)'};
const NOTE={'AirPlay':'For now, add the speaker to Music Assistant','Chromecast':'For now, add the speaker to Music Assistant','DLNA':'For now, add the speaker to Music Assistant','Sendspin':'For now, use Music Assistant',
  'Cover Art Archive':'Finds missing covers. Sends album and artist names','iTunes artwork':'Finds missing covers. Sends album and artist names to Apple','Wikipedia':'Artist descriptions and photos. Sends artist names','Wikidata':'One line about an artist: kind, country, since when. No key needed. Sends artist names','Genius':'Short descriptions of songs. Needs a free access token. Sends song names to Genius','Deezer':'Covers and artist photos. No key needed. Sends names to Deezer',
  'MusicBrainz':'Fills in missing genres. Sends artist names','TheAudioDB':'Covers, photos and descriptions','Last.fm':'Covers and descriptions. Needs a free API key','fanart.tv':'Artist photos. Needs a free API key',
  'Playlist metadata':'Playlist covers made from their albums','Genius lyrics':'Not possible: Genius does not hand out lyrics text','LRCLIB':'Sends song names to lrclib.net to find lyrics'};

function dialog(title,back,...kids){
  const x=el('button',{type:'button',className:'x',textContent:'×',onclick:shut,ariaLabel:'Close'});
  $('#sheet').replaceChildren(...[el('div',{className:'top'},back?el('button',{type:'button',className:'all',textContent:'All providers /',onclick:back}):null,el('h2',{textContent:title}),x),...kids.flat(Infinity).filter(Boolean)]);
  $('#shade').hidden=false;$('#sheet input, #sheet button.item')?.focus();
}
const choice=(picture,name,note,fn)=>el('button',{type:'button',className:'item',onclick:fn,disabled:!fn},icon(picture),el('span',{className:'grow'},el('span',{textContent:name}),note?el('small',{className:'dim',textContent:note}):null));
const input=(label,hint,value='',secret)=>{const i=el('input',{className:'field',type:secret?'password':'text',placeholder:hint,value,autocomplete:secret?'new-password':'off'});i.setAttribute('aria-label',label);return i};
const labelled=i=>el('label',{className:'lab'},i.getAttribute('aria-label'),i);
function form(title,back,picture,about,inputs,{test,save,saveText,more,remove}){
  const submit=el('button',{className:'btn main',textContent:saveText});
  dialog(title,back,el('div',{className:'about-kind dim'},icon(picture),el('span',{textContent:about})),
    el('form',{className:'fields',onsubmit:async e=>{e.preventDefault();submit.disabled=true;if(await save())shut();submit.disabled=false}},
      inputs.map(labelled),inputs.length?null:el('div',{textContent:'Nothing to fill in.'}),
      el('div',{className:'bar'},test?btn(test[0],test[1]):null,more,el('span',{className:'grow'}),saveText?submit:null)),
    remove?el('button',{type:'button',className:'remove',onclick:remove},icon('trash'),'Remove this provider'):null);
}

const sourceName=source=>S.names.find(n=>n.source===source);
const songsFrom=source=>plural(S.songs.filter(s=>s.versions.some(v=>v.folder===source)).length,'song');
const ENABLED=type=>S.providers.some(p=>p.kind==='music'&&p.name===MUSIC[type].provider);
function sources(){
  const list=S.folders.map(f=>{const n=sourceName(f);return {type:n?.type==='share'||!n&&f.startsWith('/Volumes/')?'share':'folder',source:f,path:f,name:n?.name||f.split('/').filter(Boolean).pop()||f}});
  for(const r of S.remotes.filter(r=>r.kind!=='Add-on')){const type=Object.keys(MUSIC).find(k=>MUSIC[k].provider===r.kind),n=sourceName('remote:'+r.id);
    list.push({type,source:'remote:'+r.id,remote:r,name:n?.name||(type==='bandcamp'?'My Bandcamp':r.url.replace(/^https?:\/\//,'').replace(/\/$/,''))})}
  for(const i of S.items)list.push({type:'archive',source:i.folder,item:i,name:sourceName(i.folder)?.name||i.folder.replace('archive.org:','')});
  for(const [type,t] of Object.entries(MUSIC))if(!t.many&&ENABLED(type))list.push({type,name:t.name,single:true});
  return list;
}
function addMusic(){
  const all=sources();
  dialog('Add a music provider',null,Object.entries(MUSIC).map(([type,t])=>{
    const n=all.filter(s=>s.type===type).length,used=!t.many&&n>0;
    return choice(t.icon,t.name,used?'Added':t.many?(n?n+' added, add another':'Can be added more than once'):'',used?null:()=>musicForm(type));
  }),choice('music','Spotify','Plays on this server through Spotify Soloist',has('Spotify Soloist')?null:()=>spotifyForm(addMusic)));
}
function musicForm(type,now){
  const t=MUSIC[type],back=now?null:addMusic,title=now?now.name:t.name;
  const enable=async()=>ENABLED(type)||!!await api('provider',{kind:'music',provider:t.provider,value:true,key:''});
  const name=input('Name',{folder:'Main music',share:'NAS',plex:'Home server',jellyfin:'Living room Jellyfin',subsonic:'Navidrome',webdav:'Cloud music',bandcamp:'My Bandcamp',archive:'Live recordings'}[type]||'',now?.name||'');
  const remove=(action,args)=>()=>{if(confirm('Remove '+title+' from the Collection? Your files are not deleted.')){shut();act(action,args)}};
  const saveText=now?'Save changes':'Add';
  if(!t.many)return form(title,back,t.icon,t.about,[],{saveText:now?null:'Add',save:()=>act('provider',{kind:'music',provider:t.provider,value:true,key:''}),
    remove:now?()=>{shut();act('provider',{kind:'music',provider:t.provider,value:false})}:null});
  if(type==='folder'){
    const path=input('Folder path','/Users/you/Music',now?.path||'');
    return form(title,back,t.icon,t.about,[name,path],{saveText,
      test:['Check folder',async()=>{if(await api('test_folder',{path:path.value}))toast('Folder found')}],
      save:async()=>await enable()&&act(now?'update_folder':'add_folder',{old:now?.path,path:path.value,name:name.value,type}),
      more:now?btn('Rescan',()=>{shut();act('scan')}):null,remove:now?remove('remove_folder',{path:now.path}):null});
  }
  if(type==='share'){
    const mode=el('select',{className:'field',ariaLabel:'Connection type'},
      el('option',{value:'smb',textContent:'SMB / Windows share'}),
      el('option',{value:'nfs',textContent:'NFS'}),
      el('option',{value:'mounted',textContent:'Folder already mounted on this computer'}));
    const server=input('Server address','192.168.1.10 or nas.local','');
    const share=input('Share / export path','music  or  /volume1/music','');
    const user=input('Username (optional for some shares)','username','');
    const secret=input('Password','', '', true);
    const mountName=input('Name for this connection','NAS music',now?.name||'');
    const path=input('Mounted folder path','/Volumes/Music or /mnt/music',now?.path||'');
    const body=el('div',{className:'fields'});
    const sync=()=>{const m=mode.value;body.replaceChildren(labelled(mode),
      ...(m==='mounted'?[labelled(name),labelled(path)]:[labelled(mountName),labelled(server),labelled(share),labelled(user),labelled(secret)]));};
    mode.onchange=sync; sync();
    const submit=el('button',{className:'btn main',textContent:saveText});
    dialog(title,back,el('div',{className:'about-kind dim'},icon(t.icon),el('span',{textContent:'Connect a network share (SMB/NFS) by entering its details, or pick a folder already mounted on this computer.'})),
      el('form',{className:'fields',onsubmit:async e=>{e.preventDefault();submit.disabled=true;
        const m=mode.value; let ok=false;
        if(m==='mounted'){ ok=await enable()&&await act(now?'update_folder':'add_folder',{old:now?.path,path:path.value,name:name.value,type}); }
        else { const d=await api('connect_share',{kind:m,server:server.value,share:share.value,user:user.value,secret:secret.value,name:mountName.value,save:true,old:now?.path||''}); ok=!!d; if(ok&&d) await load().then(render); }
        if(ok)shut(); submit.disabled=false;
      }},body,
      el('div',{className:'bar'},btn('Connect / Check',async()=>{const m=mode.value; if(m==='mounted'){if(await api('test_folder',{path:path.value}))toast('Folder found');return}
        toast('Connecting…',true); const d=await api('connect_share',{kind:m,server:server.value,share:share.value,user:user.value,secret:secret.value,name:mountName.value,save:false}); if(d)toast(d.path?'Connected: '+d.path:'Connected'); }),
      now?btn('Rescan',()=>{shut();act('scan')}):null,el('span',{className:'grow'}),submit)),
      now?el('button',{type:'button',className:'remove',onclick:()=>{if(confirm('Remove '+title+' from the Collection? Your files are not deleted.')){shut();act('remove_folder',{path:now.path})}}},icon('trash'),'Remove this provider'):null);
    return;
  }
  if(type==='archive'){
    if(now){
      const link=input('Item link','https://archive.org/details/NAME','https://archive.org/details/'+now.item.folder.replace('archive.org:',''));link.readOnly=true;
      return form(title,back,t.icon,t.about,[name,link],{saveText,
        save:async()=>act('name_source',{source:now.source,name:name.value}),
        remove:remove('remove_item',{folder:now.source})});
    }
    const mode=input('What to add','music, music_videos, podcasts, all, or an item link','all');
    const hint=el('p',{className:'dim',textContent:'Type one of: music, music_videos, podcasts, all — to import that whole Internet Archive collection. Or paste a single item link.'});
    return form(title,back,t.icon,t.about,[name,mode,hint],{saveText:'Add',
      test:['Check / start',async()=>{
        const v=mode.value.trim();
        if(v.startsWith('http')||v.startsWith('archive.org/')){
          toast('Checking…',true);const d=await api('test_archive',{url:v});if(d)toast('Found '+plural(d.songs,'song'));
        } else {
          toast('This will import a whole Internet Archive collection in the background.',true);
        }
      }],
      save:async()=>{
        if(!await enable())return false;
        const v=mode.value.trim();
        if(v.startsWith('http')||v.startsWith('archive.org/')) return await act('add_archive',{url:v,name:name.value});
        const kind=v.toLowerCase().replace(/[\s-]+/g,'_');
        if(!['music','music_videos','videos','podcasts','all'].includes(kind)){toast('Use music, music_videos, podcasts, all, or an item link');return false;}
        shut(); await act('add_archive_all',{kind,name:name.value}); watchArchiveImport(); return false;
      }});
  }
  const r=now?.remote,saved=now?'Saved. Leave empty to keep it':null;
  if(type==='jellyfin'){
    const url=input('Jellyfin server address','http://192.168.1.10:8096',(r?.url||'').replace(/\/+$/,''));
    const mode=el('select',{className:'field',ariaLabel:'Sign-in method'},
      el('option',{value:'password',textContent:'Username + password'}),
      el('option',{value:'key',textContent:'API key'}));
    if(r && !r.user && r?.secret) mode.value='key';
    const user=input('Jellyfin username','username',r?.user||'');
    const secret=input('Password','', '', true);
    const wrap=el('div',{className:'fields'});
    const sync=()=>{const key=mode.value==='key';
      secret.placeholder=saved ? 'Saved. Leave empty to keep it' : (key?'Paste API key from Dashboard > API Keys':'Jellyfin password');
      secret.setAttribute('aria-label',key?'API key':'Password');
      wrap.replaceChildren(labelled(mode),...(key?[]:[labelled(user)]),labelled(secret));
      const labels=wrap.querySelectorAll('label'); if(labels.length) labels[labels.length-1].childNodes[0].textContent=key?'API key':'Password';
    };
    mode.onchange=sync; sync();
    const values=()=>({id:r?.id,kind:t.provider,url:url.value,user:mode.value==='key'?'':user.value,secret:secret.value,name:name.value});
    form(title,back,t.icon,'Connect to Jellyfin. Use your server URL. Sign in with a Jellyfin username/password, or use an API key (Dashboard > API Keys).',[name,url,wrap],{saveText,
      test:['Test connection',async()=>{toast('Checking…',true);if(await api('test_remote',values()))toast('It works')}],
      save:async()=>await enable()&&act(now?'update_remote':'add_remote',values()),
      more:now?btn('Update songs',()=>{shut();act('sync_remotes')}):null,remove:now?remove('remove_remote',{id:r.id}):null});
    return;
  }
  if(type==='plex'){
    const url=input('Plex server address','http://192.168.1.10:32400',(r?.url||'').replace(/\/$/,''));
    const secret=input('Plex token (X-Plex-Token)',saved||'Paste your Plex token','',true);
    const help=el('p',{className:'dim',textContent:'Sign in with Plex to fill the token automatically, or paste a token manually. Pick the server address Tessera can reach.'});
    const status=el('p',{className:'dim'});
    const serversBox=el('div',{className:'fields'});
    let poll=0;
    const stop=()=>{if(poll){clearInterval(poll);poll=0}};
    const values=()=>({id:r?.id,kind:t.provider,url:url.value,user:'',secret:secret.value,name:name.value});
    const signIn=async()=>{
      stop(); status.textContent='Contacting Plex…'; serversBox.replaceChildren();
      const d=await api('plex_auth_start',{});
      if(!d){status.textContent='Could not start Plex sign-in.';return}
      status.replaceChildren('Open Plex and approve access: ',el('a',{href:d.url,target:'_blank',rel:'noopener',textContent:'Sign in with Plex'}),el('span',{textContent:' (waiting…)'}));
      window.open(d.url,'_blank','noopener');
      poll=setInterval(async()=>{
        const c=await api('plex_auth_check',{id:d.id,code:d.code,client:d.client});
        if(!c) return;
        if(!c.done) return;
        stop();
        secret.value=c.token||secret.value;
        const servers=(c.servers||[]);
        if(!servers.length){status.textContent='Signed in. No Plex servers were found for this account; enter the server address manually.';return}
        status.textContent='Signed in. Choose a server:';
        serversBox.replaceChildren(...servers.map((srv,i)=>{
          const b=el('button',{type:'button',className:'item',onclick:()=>{
            url.value=srv.best||srv.connections?.[0]?.uri||url.value;
            if(!name.value.trim()) name.value=srv.name||name.value;
            status.textContent='Selected '+(srv.name||'server')+'. You can test the connection now.';
          }},icon('server'),el('span',{className:'grow'},el('span',{textContent:srv.name||'Plex server'}),el('small',{className:'dim',textContent:(srv.connections||[]).map(x=>x.uri).join(' • ')||'No direct address'})));
          return b;
        }));
      },2000);
      setTimeout(()=>{if(poll){stop(); if(status.textContent.includes('waiting')) status.textContent='Plex sign-in timed out. Try again or paste a token manually.'}},120000);
    };
    form(title,back,t.icon,'Connect to Plex. Use “Sign in with Plex” to authorize Tessera, then pick your server.',[name,url,secret,el('div',{className:'bar'},btn('Sign in with Plex',signIn)),status,serversBox,help],{saveText,
      test:['Test connection',async()=>{toast('Checking…',true);if(await api('test_remote',values()))toast('It works')}],
      save:async()=>{stop();return await enable()&&act(now?'update_remote':'add_remote',values())},
      more:now?btn('Update songs',()=>{stop();shut();act('sync_remotes')}):null,remove:now?()=>{stop(); if(confirm('Remove '+title+' from the Collection? Your files are not deleted.')){shut();act('remove_remote',{id:r.id})}}:null});
    return;
  }
  const keyOnly=false,server=type==='subsonic';
  const url=type==='bandcamp'?null:input(server?'Server address':'Folder address',{subsonic:'http://192.168.1.10:4533'}[type]||'https://nas.local/music',(r?.url||'').replace(/\/rest$/,''));
  const user=input(type==='bandcamp'?'Subsonic user name':server?'User name':'User name',type==='bandcamp'?'Subsonic user name':'User name',r?.user||'');
  const secret=input(type==='bandcamp'?'Subsonic password':'Password',saved||(type==='bandcamp'?'Subsonic password':'Password'),'',true);
  const values=()=>({id:r?.id,kind:t.provider,url:url?.value||'',user:user?.value||'',secret:secret.value,name:name.value});
  form(title,back,t.icon,t.about,[name,url,user,secret].filter(Boolean),{saveText,
    test:['Test connection',async()=>{toast('Checking…',true);if(await api('test_remote',values()))toast('It works')}],
    save:async()=>await enable()&&act(now?'update_remote':'add_remote',values()),
    more:now?btn('Update songs',()=>{shut();act('sync_remotes')}):null,remove:now?remove('remove_remote',{id:r.id}):null});
}

const hasHome=()=>S.providers.some(p=>p.kind==='player'&&p.name==='Home Assistant');
const hasDlna=()=>S.providers.some(p=>p.kind==='player'&&p.name==='DLNA');
const hasCast=()=>S.providers.some(p=>p.kind==='player'&&p.name==='Chromecast');
function castForm(){
  const a=input('Addresses (optional)','192.168.1.40, 192.168.1.41','');
  form('Chromecast',addPlayer,'speaker','Speakers on this network are found by themselves. If one does not show up, type its address here, separated by commas.',[a],{saveText:'Add',save:async()=>{if(await act('provider',{kind:'player',provider:'Chromecast',value:true,key:a.value.trim()})){shut();toast('Chromecast added. Speakers show up under Play on.')}}});
}
function addPlayer(){
  dialog('Add a player',null,choice('home','Home Assistant',hasHome()?'Added':'Your Home Assistant and Music Assistant speakers',hasHome()?null:()=>homeForm()),
    choice('speaker','DLNA',hasDlna()?'Added':'TVs, receivers and network speakers found on this network',hasDlna()?null:async()=>{if(await act('provider',{kind:'player',provider:'DLNA',value:true,key:''})){shut();toast('DLNA added. Speakers show up under Play on.')}}),
    choice('speaker','Chromecast',hasCast()?'Added':'Google Cast speakers and TVs found on this network',hasCast()?null:()=>castForm()),
    PLAYERS.filter(n=>n!=='DLNA'&&n!=='Chromecast').map(n=>choice('speaker',n,NOTE[n]||'Coming soon',null)));
}
async function homeForm(editing){
  const saved=editing?await api('home_settings',{}):null;
  const url=input('Home Assistant address','http://homeassistant.local:8123',saved?.url||''),token=input('Long-lived access token',editing?'Saved. Leave empty to keep it':'Paste the token','',true),reach=input('Tessera address for speakers','Leave empty to find it',saved?.reach||'');
  const values=()=>({url:url.value,token:token.value,reach:reach.value});
  form('Home Assistant',editing?null:addPlayer,'home','Make a token in Home Assistant: your name, then Security, then Long-lived access tokens. Everyone who uses Tessera can then play on these speakers.',[url,token,reach],{
    saveText:editing?'Save changes':'Add',save:()=>act('update_home',values()),
    test:['Test connection',async()=>{toast('Checking…',true);const d=await api('test_home',values());if(d)toast('It works: '+plural(d.speakers,'speaker')+' found')}],
    remove:editing?()=>{if(confirm('Remove Home Assistant?')){shut();act('provider',{kind:'player',provider:'Home Assistant',value:false})}}:null});
}

const hasMeta=n=>S.providers.some(p=>p.kind==='metadata'&&p.name===n);
function addMeta(){
  dialog('Add a metadata provider',null,METADATA.map(n=>choice('tag',n,hasMeta(n)?'Added':NOTE[n]||'',n==='Genius lyrics'||hasMeta(n)?null:()=>metaForm(n))));
}
function metaForm(name,editing){
  const key=KEYS[name]?input(KEYS[name],editing?'Enter a new key to replace it':'Paste your key','',true):null;
  form(name,editing?null:addMeta,'tag',NOTE[name]||'',key?[key]:[],{saveText:editing?(key?'Save changes':null):'Add',
    save:()=>{if(key&&!key.value.trim()&&name!=='TheAudioDB'){toast('Enter the key');return false}return act('provider',{kind:'metadata',provider:name,value:true,key:key?.value||''})}});
}

let spath=[];   // where you are inside Settings
const narrow=matchMedia('(max-width:760px)');
narrow.addEventListener('change',()=>render());
const drill=k=>{spath=[...(spath.length||narrow.matches?spath:['look']),k];drawSettings(true)};

const card=(...rows)=>{const x=rows.flat(Infinity).filter(Boolean);return x.length?el('div',{className:'glass set'},x):null};
const setting=(name,note,...end)=>el('div',{className:'opt'},el('div',{className:'what'},el('div',{textContent:name}),note?el('small',{textContent:note}):null),end);
const into=(name,key,value,note)=>el('button',{type:'button',className:'opt',onclick:()=>drill(key)},el('span',{className:'what'},el('span',{textContent:name}),note?el('small',{className:'dim',textContent:note}):null),value?el('span',{className:'dim',textContent:value}):null,el('span',{className:'dim chev',textContent:'›',ariaHidden:'true'}));
const row=(picture,name,note,value,fn)=>el('button',{type:'button',className:'opt',onclick:fn},icon(picture),el('span',{className:'what'},el('span',{textContent:name}),note?el('small',{className:'dim',textContent:note}):null),el('span',{className:'dim',textContent:value}),el('span',{className:'dim chev',textContent:'›',ariaHidden:'true'}));
const pill=(text,fn,label)=>{const b=worded(el('button',{type:'button',className:'pill',textContent:text,onclick:fn}),text);if(label)b.setAttribute('aria-label',label);return b};
function flip(name,on,fn){const b=el('button',{type:'button',className:'switch',onclick:()=>fn(!on)},el('i'));b.setAttribute('role','switch');b.setAttribute('aria-checked',!!on);b.setAttribute('aria-label',name);return b}
function popup(name,value,list,fn){
  const sel=el('select',{className:'pop',ariaLabel:name,onchange(){fn(list[this.selectedIndex][0])}},list.map(([v,t])=>el('option',{textContent:t,selected:v===value})));
  return sel;
}
const adds=(...b)=>el('div',{className:'adds'},b);
const plural=(n,word)=>n+' '+word+(n===1?'':'s');

function appearance(){
  const redraw=()=>{pref();theme();drawSettings();if(cur){drawControls();drawWave()}};
  const accent=v=>{P.accent=v;redraw()};
  const dot=(name,colour,value,cls='')=>{const on=P.accent===value,b=el('button',{type:'button',className:'swatch '+cls+(on?' on':''),title:name,onclick:()=>accent(value)});b.style.background=colour;b.setAttribute('aria-label',name);b.setAttribute('aria-pressed',on);return b};
  const own=el('input',{type:'color',title:'Pick any colour',ariaLabel:'Pick any colour',value:'#'+rgb(P.accent||systemAccent()).map(n=>n.toString(16).padStart(2,'0')).join(''),onchange(){accent(this.value)}});
  const themes=[['auto','Auto'],['light','Light'],['dark','Dark']].map(([v,t])=>{const on=(P.theme||'auto')===v,b=el('button',{type:'button',className:'thumb',onclick:()=>{P.theme=v;redraw()}},el('i',{className:v}),t);b.setAttribute('aria-pressed',on);return b});
  return [card(setting('Appearance','',el('div',{className:'ends'},themes)),
      setting('Accent colour',P.accent?'Your choice':'Following the system',el('div',{className:'ends dots'},dot('System',systemAccent(),undefined,'system'),
        [['Blue','#0a6fe0'],['Purple','#8a56c9'],['Pink','#e0488b'],['Red','#e0383e'],['Orange',ORANGE],['Yellow','#f2b600'],['Green','#3a9d4e'],['Graphite','#7d7d82']].map(([n,c])=>dot(n,c,c)),el('label',{className:'swatch rainbow'},own))),
      setting('Colour from artwork','Tints the window while something plays',flip('Colour from artwork',P.colour!==false,v=>{P.colour=v;pref();washKey=null;v&&cur?showNow():wash(null);drawSettings()}))),
    card(option('Background','backdrop',[['plain','Plain'],['tinted','Tinted with accent']]),
      option('Glass','glass',[['clear','Clear'],['frosted','Frosted'],['solid','Solid']]),
      option('Corners','corners',[['square','Square'],['rounded','Rounded'],['round','Extra round']]),
      option('Text size','text',[['small','Small'],['normal','Normal'],['large','Large']]),
      setting('Animations','',flip('Animations',(P.motion??'on')==='on',v=>{P.motion=v?'on':'off';pref();theme();drawSettings()}))),
    card(option('Contrast','contrast',[['off','Standard'],['high','High']],'Stronger text and edges, and no see-through panels'),
      option('Playback controls','controls',[['normal','Standard'],['large','Large']],'Bigger buttons in Now Playing and the mini player')),
    resetting(['theme','accent','colour','backdrop','glass','corners','text','motion','contrast','controls'])];
}
function waveform(){
  const o=look(),set=(k,v)=>{const next={...P.wave,[k]:v}; if(k==='mode'){next.on=v!=='simple';} P.wave=next;pref();drawSettings();if(cur){showNow();drawWave()}};
  const choose=(name,k,list)=>setting(name,'',popup(name,o[k],list,v=>set(k,v)));
  let preview=null;
  if(o.on){const c=el('canvas',{id:'preview',ariaLabel:'Preview of your visualiser'});requestAnimationFrame(()=>paintWave(c,.4,SAMPLE,600));preview=el('div',{className:'glass set'},c)}
  return [preview,card(choose('Style','mode',[['bars','Bars'],['mirror','Mirror'],['line','Line'],['dots','Dots'],['simple','Simple line']]),
    o.on?[choose('Detail','bars',[['fine','Fine'],['medium','Medium'],['bold','Bold']]),choose('Height','height',[['short','Short'],['normal','Normal'],['tall','Tall']]),
      choose('Played colour','colour',[['accent','Accent'],['art','From artwork'],['plain','Plain']]),setting('Reflection','',flip('Reflection',o.reflect,v=>set('reflect',v))),
      choose('Movement','scroll',[[true,'Scrolls'],[false,'Whole song']])]:null)];
}
function option(label,key,list,note=''){return setting(label,note,popup(label,P[key]??LOOKS[key],list,v=>{P[key]=v;pref();theme();drawSettings();if(cur)drawWave()}))}
const HIDEABLE=['collection','discover','radio','podcasts'];
const shown=p=>!(P.hidden||[]).includes(p);
function resetting(keys){return adds(pill('Reset to defaults',()=>{for(const k of keys)delete P[k];pref();theme();render();if(cur){drawControls();drawWave()}}))}
function layout(){
  const flipPage=(p,on)=>{P.hidden=on?(P.hidden||[]).filter(x=>x!==p):[...(P.hidden||[]),p];pref();render()};
  return [card(setting('Start page','Where Tessera opens',popup('Start page',startPage(),['home','collection','playlists','discover','radio','podcasts'].map(p=>[p,cap(p)]),v=>{P.start=v;pref()}))),
    card(option('Song rows','rows',[['comfortable','Comfortable'],['compact','Compact']]),
      setting('Artwork in lists','',flip('Artwork in lists',(P.listart??'on')==='on',v=>{P.listart=v?'on':'off';pref();theme();drawSettings()})),
      option('Album covers','grid',[['small','Small'],['medium','Medium'],['large','Large']]),
      setting('Moods and genres','On the Discover page',popup('Moods and genres',P.cards||'cards',[['cards','Cards'],['pills','Pills']],v=>{P.cards=v;pref()}))),
    el('p',{className:'dim note',textContent:'Show in the menu'}),
    card(HIDEABLE.map(p=>setting(cap(p),'',flip('Show '+cap(p),shown(p),v=>flipPage(p,v))))),
    resetting(['start','rows','listart','grid','cards','hidden'])];
}
function nowPlaying(){
  return [card(option('Cover shape','cover',[['rounded','Rounded'],['square','Square'],['vinyl','Spinning record']]),
      setting('Cover visualiser','Replaces cover art with a visualiser using its colours',popup('Cover visualiser',P.coverViz||'off',[['off','Off'],['spectrum','Spectrum'],['radial','Radial'],['wave','Wave'],['bloom','Bloom']],v=>{P.coverViz=v;pref();drawSettings();if(cur){ if(v!=='off'&&M!==speaker) attachAnalyser(M); showNow(); }})),
      option('Lyrics size','lyrics',[['small','Small'],['normal','Normal'],['large','Large']]),
      option('Lyrics style','lyricsStyle',[['liquid','Liquid Glass'],['classic','Classic'],['minimal','Minimal']]),
      option('Lyrics alignment','lyricsAlign',[['center','Centered'],['left','Left']]),
      option('Lyrics background blur','lyricsBlur',[['soft','Soft'],['balanced','Balanced'],['strong','Strong'],['off','Off']]),
      option('Lyrics animation','lyricsMotion',[['flow','Flow'],['gentle','Gentle'],['off','Off']])),
    card(into('Progress Bar','wave',look().on?'Waveform':'Simple line')),
    resetting(['cover','coverViz','lyrics','lyricsStyle','lyricsAlign','lyricsBlur','lyricsMotion','wave'])];
}
function playback(){
  const set=(k,v)=>{P[k]=v; if(k==='xfMode'){ P.fade = v!=='off'; } pref(); drawSettings(); if(cur){ drawControls(); scheduleCrossfadeSoon(); } };
  const mode=XF.mode();
  const info=()=>{
    const p=xfState.last;
    if(!p) { toast('No transition yet. Play across tracks to see one.'); return; }
    const d=p.decision||{};
    const from=p.from?`${p.from.title} → ${p.to?.title||''}`:'Transition';
    sheet('Last transition', el('p',{className:'dim',textContent:from}),
      el('div',{className:'row dim'},el('span',{textContent:'Style'}),el('span',{textContent:d.type||'none'})),
      el('div',{className:'row dim'},el('span',{textContent:'Length'}),el('span',{textContent:(d.len?d.len.toFixed(1)+'s':'—')})),
      el('div',{className:'row dim'},el('span',{textContent:'Reason'}),el('span',{textContent:d.reason||'—'})),
      el('div',{className:'row dim'},el('span',{textContent:'Tempo'}),el('span',{textContent:(d.tempoA&&d.tempoB)?`${d.tempoA} → ${d.tempoB} BPM`:'Unknown'})),
      el('div',{className:'row dim'},el('span',{textContent:'Energy delta'}),el('span',{textContent:d.energyDiff!=null?String(d.energyDiff):'Unknown'})),
      el('div',{className:'row dim'},el('span',{textContent:'Harmonic'}),el('span',{textContent:d.harmonic||'Unknown'})),
      el('div',{className:'row dim'},el('span',{textContent:'Level match'}),el('span',{textContent:(d.gainDb?`${d.gainDb>0?'+':''}${d.gainDb.toFixed(1)} dB`:'0 dB / off')}))
    );
  };
  const preview=()=>{
    if(!cur || cur.kind!=='song'){ toast('Play a song first.'); return; }
    const next=upcoming(); if(!next){ toast('No next track in queue.'); return; }
    const outSong=song(); const outVer=outSong?.versions.find(v=>v.id===cur?.version)||pick(outSong); const inVer=pick(next);
    const plan=xfPlanForPair(outSong,outVer,next,inVer,{manual:false});
    plan.nextSong=next; plan.nextVer=inVer; plan.outSong=outSong; plan.outVer=outVer;
    xfState.planned=plan;
    if(plan.decision.type==='none' || plan.decision.type==='gapless'){ toast(`No crossfade: ${plan.decision.reason}`); info(); return; }
    const lead=(plan.decision.lead||plan.decision.len||6);
    if(isFinite(M.duration) && M.duration>lead+8){ M.currentTime=Math.max(0, M.duration - lead - 2); M.play().catch(()=>{}); toast(`Previewing ${plan.decision.type} (${plan.decision.len.toFixed(1)}s)…`); scheduleCrossfadeSoon(); }
    else { toast('Track is too short to preview.'); }
  };
  return [card(setting('Quality','Which copy plays when a song has several',popup('Quality',P.quality||'best',[['best','Best quality'],['local','Best quality, your own files first'],['save','Save data']],v=>set('quality',v))),
    setting('Streaming quality','Lower settings convert songs on the server to use less data',popup('Streaming quality',P.stream||'original',[['original','Original'],['high','High (AAC 256)'],['medium','Medium (AAC 128)'],['low','Low (Opus 96)'],['auto','Automatic']],v=>set('stream',v)))),
    card(
      setting('Crossfade mode',canFade?'Adaptive transitions between songs':'Not available in this browser',popup('Crossfade mode',mode,[['off','Off'],['simple','Simple (fixed length)'],['smart','Smart / Adaptive']],v=>set('xfMode',v))),
      mode!=='off'?setting('Max fade length','Upper limit for adaptive fades',popup('Max fade length',P.xfMax||P.fadeLen||8,Array.from({length:12},(_,i)=>[i+1,plural(i+1,'second')]),v=>set('xfMax',v))):null,
      mode==='smart'?setting('Min fade length','Lower limit for adaptive fades',popup('Min fade length',P.xfMin||2,Array.from({length:12},(_,i)=>[i+1,plural(i+1,'second')]),v=>set('xfMin',v))):null,
      mode==='simple'?setting('Fade length','',popup('Fade length',P.fadeLen||5,Array.from({length:12},(_,i)=>[i+1,plural(i+1,'second')]),v=>set('fadeLen',v))):null,
      mode==='smart'?setting('Respect gapless albums','Never crossfade continuous album tracks',flip('Respect gapless albums',XF.respectGapless(),v=>set('xfGapless',v))):null,
      mode==='smart'?setting('Beat-match when possible','Subtle tempo nudge during blend',flip('Beat-match when possible',XF.beatMatch(),v=>set('xfBeat',v))):null,
      mode==='smart'?setting('Harmonic mixing','Prefer compatible keys',flip('Harmonic mixing',XF.harmonic(),v=>set('xfHarmonic',v))):null,
      mode==='smart'?setting('Level-match tracks','Balance loudness during transition',flip('Level-match tracks',XF.levelMatch(),v=>set('xfLevel',v))):null,
      mode!=='off'?setting('Crossfade on manual skip','Use a short fade when you skip',flip('Crossfade on manual skip',XF.manual(),v=>set('xfManual',v))):null,
      mode!=='off'?el('div',{className:'bar'},pill('Preview transition',preview),pill('Why last transition?',info)):null
    )];
}
const DETAILS=[['name','Name'],['username','Username'],['gender','Gender'],['birthday','Birthday'],['email','Email'],['about','About']];
function age(born){
  const [y,m,d]=born.split('-').map(Number),now=new Date();
  return now.getFullYear()-y-(now.getMonth()+1<m||now.getMonth()+1===m&&now.getDate()<d?1:0);
}
function countryLabel(value){
  const code=(value||'').trim().toLowerCase();
  const found=COUNTRIES.find(([c,n])=>c===code||n.toLowerCase()===code);
  return found?found[1]:(value||'');
}
function editDetails(u){
  const inputs=DETAILS.map(([key,label])=>{
    let i;
    if(key==='about') i=el('textarea',{className:'field',rows:3,maxLength:500});
    else if(key==='gender'){
      const opts=['','Female','Male','Non-binary','Prefer not to say','Other'];
      const cur=(u.gender||'').trim();
      const known=opts.includes(cur);
      i=el('select',{className:'field'},
        ...opts.map(v=>el('option',{value:v,textContent:v||'Select gender',selected:known?v===cur:v==='Other'})));
      const custom=el('input',{className:'field',type:'text',maxLength:80,placeholder:'Self-described gender',value:known?'':cur});
      custom.hidden=known?cur!=='Other':false;
      custom.setAttribute('aria-label','Self-described gender');
      i.addEventListener('change',()=>{custom.hidden=i.value!=='Other'; if(!custom.hidden) custom.focus();});
      i.setAttribute('aria-label',label);
      const wrap=el('div',{className:'detail'},el('span',{className:'dim',textContent:label}),i,custom);
      return [key,{get value(){return i.value==='Other'?custom.value.trim():i.value;}},wrap];
    } else {
      i=el('input',{className:'field',type:key==='birthday'?'date':key==='email'?'email':'text',maxLength:80});
    }
    if(key!=='gender') i.value=u[key]||'';
    i.setAttribute('aria-label',label);
    if(key==='username'){i.autocapitalize='none';i.spellcheck=false}
    return [key,i,el('label',{className:'detail'},el('span',{className:'dim',textContent:label}),i)];
  });
  sheet(u.id===S.user.id?'Edit your profile':'Edit '+u.name,el('div',{className:'details'},inputs.map(x=>x[2])),
    btn('Save profile',async()=>{if(await act('profile',{id:u.id,...Object.fromEntries(inputs.map(([k,i])=>[k,i.value]))})){ if(u.id===S.user.id){S.user.country=S.user.country||country; country=homeCountry();} shut();}},'main'));
}
function aboutCard(u){
  const shown=DETAILS.filter(([k])=>u[k] && !['username','name'].includes(k)).map(([k,label])=>setting(label,'',el('span',{className:'dim value',textContent:k==='birthday'?u[k]+' (age '+age(u[k])+')':u[k]})));
  return card(shown.length?shown:null,setting('Details','Only you and admins can see these',pill('Edit…',()=>editDetails(u),'Edit profile')));
}
function identityCard(u){
  const code=COUNTRIES.find(([c,n])=>c===(u.country||'').trim().toLowerCase()||n.toLowerCase()===(u.country||'').trim().toLowerCase())?.[0]||'';
  const countryPick=popup('Country',code,[['','Select a country'],...COUNTRIES], async v=>{
    if(await act('profile',{id:u.id,country:v})){ u.country=v; if(u.id===S.user.id) country=v||homeCountry(); toast('Country saved'); drawSettings(); }
  });
  return card(
    setting('Name','Shown in the app',el('span',{className:'dim value',textContent:u.name||u.username||''})),
    setting('Username','Used to sign in',el('span',{className:'dim value',textContent:'@'+(u.username||'')})),
    setting('Country','Used for charts, top podcasts, and nearby defaults',countryPick));
}
function profile(){
  const password=()=>{const old=field('Current password',{type:'password',autocomplete:'current-password'}),next=field('New password',{type:'password',autocomplete:'new-password'});
    sheet('Change password',el('div',{className:'bar'},old,next),btn('Save password',async()=>{if(await act('change_password',{old:old.value,new:next.value})){shut();toast('Password changed')}},'main'))};
  const twoFactor=S.user.two_factor_enabled
    ?setting('Two-factor authentication','Enabled for this account',
      S.server.require_2fa==='on'?el('span',{className:'taskstatus completed',textContent:'Required'}):
        pill('Disable…',async()=>{
          const current=field('Current password',{type:'password',autocomplete:'current-password'}),
            code=field('Authenticator code',{inputMode:'numeric',autocomplete:'one-time-code',maxLength:6});
          sheet('Disable two-factor authentication',el('div',{className:'bar'},current,code),
            btn('Disable',async()=>{if(await api('two_factor_disable',{password:current.value,code:code.value})){shut();await load();toast('Two-factor authentication disabled')}},'main'));
        },'Disable two-factor authentication'))
    :setting('Two-factor authentication',S.user.two_factor_setup_required?'Required before using Tessera':'Add an authenticator app as a second sign-in factor',
      pill('Set up…',async()=>{
        const password=field('Current password',{type:'password',autocomplete:'current-password'});
        sheet('Set up two-factor authentication',el('p',{className:'dim',textContent:'Use an authenticator app that supports standard time-based one-time passwords (TOTP).'}),
          el('div',{className:'bar'},password),
          btn('Create setup secret',async()=>{
            const setup=await api('two_factor_begin',{password:password.value});
            if(!setup)return;
            const secret=field('Secret key',{readOnly:true,value:setup.secret});
            const code=field('Six-digit authenticator code',{inputMode:'numeric',autocomplete:'one-time-code',maxLength:6});
            sheet('Confirm your authenticator',el('p',{className:'dim',textContent:'Add this secret manually in your authenticator app, or enter the setup URI there.'}),
              el('div',{className:'bar'},secret,btn('Copy secret',()=>navigator.clipboard?.writeText(setup.secret).then(()=>toast('Secret copied')))),
              el('p',{className:'dim',textContent:setup.uri}),
              el('div',{className:'bar'},code),
              btn('Verify and enable',async()=>{if(await api('two_factor_confirm',{code:code.value})){shut();await load();toast('Two-factor authentication enabled')}},'main'));
          },'main'));
      },'Set up two-factor authentication'));
  return [
    identityCard(S.user),
    aboutCard(S.user),
    card(setting('Password','Used to sign in to Tessera',pill('Change…',password,'Change password'))),
    card(twoFactor),
    S.user.two_factor_setup_required?el('p',{className:'dim',role:'status',textContent:'An administrator requires two-factor authentication. Finish setup to unlock your account.'}):null,
    card(setting('Signed in on this device','',pill('Sign out',async()=>{stop();await api('logout',{});history.replaceState(null,'',location.pathname);signIn()}))),
    window.CrateAndroid?card(setting('Server',location.host,pill('Change…',()=>{stop();window.CrateAndroid.changeServer()},'Change server'))):null];
}

function dupes(){
  return [el('p',{className:'dim note',textContent:matches.text||'Compares your files by how they sound.'}),
    card((matches.pairs||[]).map(([a,b])=>{const x=byId.get(a),y=byId.get(b);return x&&y?setting(x.artist+', '+x.title,'Sounds like '+y.artist+', '+y.title,
      el('div',{className:'ends'},pill('Play 1',()=>play(x)),pill('Play 2',()=>play(y)),pill('Merge',()=>act('merge',{keep:a,other:b})))):null}))];
}
function addPerson(){
  const username=field('Username',{autocomplete:'off',autocapitalize:'none',spellcheck:false}),name=field('Name (optional)',{autocomplete:'off'}),password=field('Password',{type:'password',autocomplete:'new-password'}),admin=el('input',{type:'checkbox'});
  sheet('Add person',el('div',{className:'bar'},username,name,password),S.user.admin?el('label',{className:'item'},admin,'Make this person an administrator'):null,
    btn('Add',async()=>{if(await act('add_user',{username:username.value,name:name.value,password:password.value,admin:!!S.user.admin&&admin.checked})){shut();if(canAdmin('users'))await loadAdmin('users')}},'main'));
}
function person(u){
  const me=u.id===S.user.id;
  const role=popup('Role',!!u.admin,[[true,'Admin'],[false,'Member']],async v=>{if(!await act('set_role',{id:u.id,admin:v}))drawSettings()});
  role.disabled=me;
  return [
    identityCard(u),
    aboutCard(u),
    card(setting('Role',me?'You cannot change your own role':'Admins manage the shared Collection',role)),
    me?null:card(setting('Password','If they forgot it',pill('Reset…',()=>resetPassword(u),'Reset password'))),
    me?null:card(setting('Remove '+u.name,'Deletes their Library and playlists',pill('Remove…',async()=>{
      if(!confirm('Remove '+u.name+'? Their Library and playlists will be deleted.'))return;
      spath.pop();await act('remove_user',{id:u.id})},'Remove '+u.name)))];
}

const SECTION={social:'social',federation:'world',apps:'integrations',scrobble:'send',import:'recap',language:'world',sound:'wave',profile:'user',look:'look',layout:'queue',now:'album',playback:'play',music:'music',players:'speaker',meta:'tag',collection:'collection',people:'people',server:'server',administration:'shield'};
const may=what=>S.user.admin||S.server?.['members_'+what]!=='off';
const serverSet=async(key,value)=>{if(!await act('server_setting',{key,value}))drawSettings()};
const serverFlip=(label,key,note)=>setting(label,note,flip(label,S.server[key]==='on',v=>serverSet(key,v?'on':'off')));
const serverMenu=(label,key,list,note)=>setting(label,note,popup(label,S.server[key],list,v=>serverSet(key,v)));
let about=null;
function serverPage(){
  if(!about)api('server_info',{}).then(d=>{if(d){about=d;drawSettings()}});
  const rename=()=>{const n=field('Server name',{value:S.server.name,maxLength:40,autocomplete:'off'});sheet('Server name',el('div',{className:'bar'},n),btn('Save name',async()=>{if(await act('server_setting',{key:'name',value:n.value}))shut()},'main'))};
  return [card(setting('Server name',S.server.name,pill('Edit…',rename,'Edit server name'))),
    card(setting('Background work','Run and review server tasks',btn('Open tasks',()=>go('tasks')))),
    about?card([['Songs',about.songs.toLocaleString(LOC())],['Files',about.files.toLocaleString(LOC())],['People',about.people],['Database',(about.bytes/1048576).toFixed(1)+' MB'],
      ['Other devices',about.lan?'Can connect on port '+about.port:'Cannot connect'],['Version',about.version]].map(([k,v])=>setting(k,'',el('span',{className:'dim',textContent:v})))):null,
    el('p',{className:'dim note',textContent:'Backup'}),
    card(setting('Download a backup','Profiles, libraries, playlists and settings. Not your music files. Keep it private.',pill('Download backup',()=>{const a=el('a',{href:'/api/backup',download:'crate-backup.db'});document.body.append(a);a.click();a.remove()},'Download backup')),
      setting('Restore a backup','Replaces everything, and signs everyone out',pill('Restore…',()=>chooser.click(),'Restore a backup')))];
}
const chooser=el('input',{type:'file',accept:'.db',hidden:true,async onchange(){
  const file=this.files[0];this.value='';
  if(!file||!confirm('Replace everything in Tessera with '+file.name+'?'))return;
  toast('Restoring…',true);
  const r=await fetch('/api/restore',{method:'POST',headers:{'X-Crate':'1'},body:file}).catch(()=>null);
  if(!r?.ok){toast((await r?.json().catch(()=>null))?.error||'That did not work');return}
  history.replaceState(null,'',location.pathname);await signIn();toast('Restored. Sign in again.');
}});
document.body.append(chooser);
function resetPassword(u){
  const password=field('New password',{type:'password',autocomplete:'new-password'});
  sheet('New password for '+u.name,el('div',{className:'bar'},password),el('p',{className:'dim',textContent:u.name+' will be signed out and needs this password to sign in again.'}),
    btn('Save password',async()=>{if(await act('reset_password',{id:u.id,password:password.value})){shut();toast('Password changed')}},'main'));
}
function adminSettingsLinks(){
  return [
    ['analytics','overview','Platform overview','Analytics and activity'],
    ['library','intelligence','Music intelligence','Library health and metadata tools'],
    ['users','usersadmin','User administration','People, roles, and sessions'],
    ['users','invites','Invites','Let people join with a link'],
    ['library','metaqueue','Metadata queue','Fixes people suggest, waiting for review'],
    ['library','genres','Genres','Merge duplicate and similar genres'],
    ['analytics','analytics','Listening analytics','Aggregate listening data'],
    ['editorial','editorial','Editorial studio','Announcements and featured content'],
    ['editorial','curation','Curation','Homepage and featured picks'],
    ['streaming','streaming','Streaming control','Active streams and delivery'],
    ['streaming','transcoding','Transcoding monitor','Conversions, cache and quality profiles'],
    ['security','security','Security','Sign-ins and 2FA policy'],
    ['editorial','recommendations','Recommendation controls','Tune recommendation behavior'],
    ['editorial','playlist_intelligence','Playlist intelligence','Playlist structure analysis'],
    ['security','audit','Security and audit','Administrative event history'],
    ['library','sources','Sources','Where music comes from, and Spotify on this server'],
    ['integrations','integrations','Integrations','Built-in provider integrations'],
    ['integrations','webhooks','Webhooks','Tell other apps what happens here'],
    ['automation','diagnostics','Diagnostics','Check that everything is working'],
    ['automation','tasks','Server tasks','Scans, backups, and jobs']
  ].filter(([permission])=>canAdmin(permission)).map(([,page,label,note])=>setting(label,note,btn('Open',()=>go(page))));
}
function sections(){
  const mine=[['profile','Your profile','Name, password, sign out'],['look','Appearance','Theme, accent, glass, text'],['layout','Layout','Start page, lists, menu'],['now','Now Playing','Cover, lyrics, progress bar'],['playback','Playback','Quality and crossfade'],['sound','Sound','Equaliser and volume levelling'],['scrobble','Scrobbling','Send your plays to Last.fm or ListenBrainz'],['apps','Connected apps','Tokens for other apps and interfaces'],['import','Import history','Bring in plays from Spotify, Apple Music or Last.fm'],['language','Language','Menus and buttons in your language']];
  const admin=[[['music','Music Providers','Where your music comes from'],['players','Players','Speakers you can play on'],['meta','Metadata','Covers, lyrics, artists']],[['collection','Collection','Duplicates and genres'],['people','People','Who can sign in, and what they can do'],['federation','Federation','Connect with other Tessera servers'],['server','Server','Name, updates, about']]];
  const hasAdmin = canAdmin('library')||canAdmin('users')||canAdmin('analytics')||canAdmin('editorial')||canAdmin('streaming')||canAdmin('security')||canAdmin('automation')||canAdmin('integrations');
  if(hasAdmin) admin.push([['administration','Administration','Platform controls and admin pages']]);
  return (canAdmin('library')||canAdmin('users')||canAdmin('analytics')||canAdmin('editorial')||canAdmin('streaming')||canAdmin('security')||canAdmin('automation')||canAdmin('integrations')||S.user.admin)?[mine,...admin]:[mine];
}
function settingsView(key){
  const [kind,...rest]=key.split(':'),name=rest.join(':');
  if(kind==='root')return ['Settings',sections().map(g=>card(g.map(([k,n,note])=>{const b=into(n,k,k==='profile'?S.user.name:'',note);b.prepend(icon(SECTION[k]||'settings'));return b})))];
  if(kind==='administration')return ['Administration',card(adminSettingsLinks())];
  if(kind==='profile')return ['Your profile',profile()];
  if(kind==='layout')return ['Layout',layout()];
  if(kind==='now')return ['Now Playing',nowPlaying()];
  if(kind==='playback')return ['Playback',playback()];
  if(kind==='sound')return ['Sound',soundSettings()];
  if(kind==='scrobble')return ['Scrobbling',scrobbleSettings()];
  if(kind==='apps')return ['Connected apps',connectedApps()];
  if(kind==='import')return ['Import history',importSettings()];
  if(kind==='language')return ['Language',languageSettings()];
  if(kind==='wave')return ['Progress Bar',waveform()];
  if(S.user.admin){
    if(kind==='music'){
      const list=sources();
      if(!editingMusic) musicSel.clear();
      musicSel=new Set([...musicSel].filter(i=>i<list.length));
      const toggle=i=>{if(musicSel.has(i))musicSel.delete(i); else musicSel.add(i); drawSettings()};
      const del=async()=>{
        const sel=[...musicSel].map(i=>list[i]); if(!sel.length) return;
        if(!confirm('Remove '+sel.length+' selected provider'+(sel.length===1?'':'s')+'? Your files are not deleted.')) return;
        toast('Removing…',true); let ok=0,fail=0;
        for(const x of sel){ let d=null;
          if(x.single) d=await api('provider',{kind:'music',provider:MUSIC[x.type].provider,value:false});
          else if(x.type==='folder'||x.type==='share') d=await api('remove_folder',{path:x.path});
          else if(x.type==='archive') d=await api('remove_item',{folder:x.source});
          else if(x.remote) d=await api('remove_remote',{id:x.remote.id});
          if(d) ok++; else fail++;
        }
        musicSel.clear(); editingMusic=false; await load();
        toast(fail?('Removed '+ok+', '+fail+' failed.'):('Removed '+ok+' provider'+(ok===1?'':'s')+'.'));
      };
      const rows=list.map((x,i)=>{
        const on=musicSel.has(i);
        const note=x.single?MUSIC[x.type].name:MUSIC[x.type].name;
        const value=x.single?'On':songsFrom(x.source);
        if(!editingMusic) return row(MUSIC[x.type].icon,x.name,note,value,()=>musicForm(x.type,x));
        const b=el('button',{type:'button',className:'opt pickrow'+(on?' sel':''),onclick:()=>toggle(i)},
          el('span',{className:'pick'+(on?' on':''),ariaHidden:'true'}),
          icon(MUSIC[x.type].icon),
          el('span',{className:'what'},el('span',{textContent:x.name}),el('small',{className:'dim',textContent:note})),
          el('span',{className:'dim',textContent:value}));
        b.setAttribute('aria-pressed',on);
        return b;
      });
      const top=el('div',{className:'bar'},
        editingMusic
          ?el('button',{type:'button',className:'pill danger',disabled:!musicSel.size,onclick:del,textContent:musicSel.size?('Delete ('+musicSel.size+')'):'Delete'})
          :pill('Add Provider',addMusic),
        editingMusic?null:pill('Open Sources',()=>go('sources')),
        el('span',{className:'grow'}),
        editingMusic&&list.length?el('button',{type:'button',className:'pill',onclick:()=>{musicSel=new Set(musicSel.size===list.length?[]:list.map((_,i)=>i)); drawSettings()},textContent:musicSel.size===list.length?'Deselect All':'Select All'}):null,
        list.length?el('button',{type:'button',className:'pill'+(editingMusic?' main':''),onclick:()=>{editingMusic=!editingMusic; musicSel.clear(); drawSettings()},textContent:editingMusic?'Done':'Select'}):null);
      const hint=editingMusic?el('p',{className:'dim note',textContent:'Select providers, then tap Delete.'}):null;
      return ['Music Providers',[top,hint,card(rows),!list.length?el('p',{className:'dim note',textContent:'No music providers added yet.'}):null]];
    }
    if(kind==='players')return ['Players',[card(setting('This device','Built in'),hasHome()?row('home','Home Assistant','Speakers in your home','Connected',()=>homeForm(true)):null,hasCast()?setting('Chromecast','Looks for Google Cast speakers on this network',flip('Chromecast',true,async()=>{if(await act('provider',{kind:'player',provider:'Chromecast',value:false}))toast('Removed Chromecast')})):null,hasDlna()?setting('DLNA','Looks for speakers on this network',flip('DLNA',true,async()=>{if(await act('provider',{kind:'player',provider:'DLNA',value:false}))toast('Removed DLNA')})):null),adds(pill('Add Player',addPlayer)),heading('Lights'),card(setting('Hue lights',has('Hue lights')?'Lights follow the cover that is playing':'Colour your lights with the cover',pill(has('Hue lights')?'Lights…':'Set up',hueSheet)))]];
    if(kind==='meta')return ['Metadata',[card(S.providers.filter(p=>p.kind==='metadata').map(p=>setting(p.name,NOTE[p.name]||'',KEYS[p.name]?pill('Key…',()=>metaForm(p.name,true),'Change key for '+p.name):null,flip(p.name,true,async()=>{
        if(await act('provider',{kind:'metadata',provider:p.name,value:false}))toast('Removed '+p.name+'. Add Provider brings it back.')})))),adds(pill('Analysis…',soundSheet),pill('Order…',metaOrder),pill('Add Provider',addMeta))]];
    if(kind==='collection')return ['Collection',[card(into('Duplicates','dupes',matches.pairs?.length?String(matches.pairs.length):''))]];
    if(kind==='server')return ['Server',serverPage()];
    if(kind==='federation')return ['Federation',federationSettings()];
    if(kind==='dupes')return ['Duplicates',dupes()];
    if(kind==='people')return ['People',[card(S.users.map(u=>into(u.name,'person:'+u.id,'@'+u.username+', '+(u.admin?'Admin':'Member')))),adds(pill('Add Person…',addPerson)),
      el('p',{className:'dim note',textContent:'What members can do'}),
      card(serverFlip('Use speakers','members_speakers','Play on Home Assistant speakers'),serverFlip('Subscribe to podcasts','members_podcasts'),serverFlip('Add radio stations','members_stations')),
      el('p',{className:'dim note',textContent:'Signing in'}),
      card(serverFlip('Show names on the sign-in screen','show_names','Off: people type their username'),
        serverMenu('Stay signed in for','session_days',[['1','1 day'],['7','7 days'],['30','30 days'],['90','90 days']]),
        setting('Sign out everyone else','On all their devices',pill('Sign out',()=>{if(confirm('Sign out everyone except you?'))act('sign_out_others').then(ok=>ok&&toast('Everyone else is signed out'))},'Sign out everyone else')))]];
    const u=kind==='person'&&S.users.find(u=>String(u.id)===name);
    if(u)return [u.name,person(u)];
  }
  return ['Appearance',appearance()];
}
const titleOf=key=>settingsView(key)[0];
function drawSettings(){
  if(page!=='settings'||$('#app').hidden)return;
  address();
  const small=narrow.matches,view=$('#view');
  if(!view.querySelector('#setbody')||view.dataset.narrow!==String(small)){
    view.dataset.narrow=small;
    const pane=el('div',{className:'pane'},el('nav',{className:'crumbs',ariaLabel:'Breadcrumbs'}),el(small?'h1':'h2'),el('div',{id:'setbody'}));
    view.replaceChildren(...(small?[pane]:[el('h1',{className:'ic'},icon('settings'),'Settings'),el('div',{className:'columns'},el('nav',{className:'glass setlist',ariaLabel:'Settings sections'}),pane)]));
  }
  const top=spath[0]||'look';
  view.querySelector('.setlist')?.replaceChildren(...sections().flat().map(([k,n,note])=>{
    const b=el('button',{type:'button',className:'sect'+(top===k?' on':''),onclick:()=>{spath=[k];drawSettings()}},icon(SECTION[k]),el('span',{},el('b',{textContent:n}),el('small',{className:'dim',textContent:k==='profile'?S.user.name:note})));
    if(top===k)b.setAttribute('aria-current','page');return b}));
  const key=spath.at(-1)||(small?'root':'look'),body=$('#setbody');
  const a=document.activeElement;
  if(a&&a.tagName==='INPUT'&&a.type!=='color'&&body.contains(a)&&body.dataset.key===key)return;
  const [title,content]=settingsView(key);
  const above=small?(spath.length?['root',...spath.slice(0,-1)]:[]):spath.slice(0,-1);
  const crumbs=view.querySelector('.crumbs');crumbs.hidden=!above.length;
  crumbs.replaceChildren(...above.flatMap((k,i)=>[el('button',{type:'button',textContent:titleOf(k),onclick:()=>{spath=spath.slice(0,small?i:i+1);drawSettings()}}),el('span',{textContent:'/',ariaHidden:'true'})]),...(above.length?[el('span',{textContent:title})]:[]));
  view.querySelector('.pane h1, .pane h2').textContent=title;
  if(body.dataset.key!==key){
    document.querySelector('main').scrollTo({top:0,behavior:motionOn()?'smooth':'auto'});
    body.dataset.key=key;body.replaceChildren(...[content].flat(Infinity).filter(Boolean));
    if(motionOn()) body.animate([{opacity:0,transform:'translateY(12px) scale(.99)',filter:'blur(3px)'},{opacity:1,transform:'none',filter:'blur(0)'}],{duration:320,easing:'cubic-bezier(.2,.8,.2,1)'});
  } else {
    body.dataset.key=key;body.replaceChildren(...[content].flat(Infinity).filter(Boolean));
  }
}

async function metaOrder(){
  const d=await api('meta_order',{});
  if(!d)return;
  let list=d.sources;
  const draw=()=>sheet('Order of metadata sources',
    el('p',{className:'dim',textContent:'Tessera asks the first one, then the next if it finds nothing. Covers, artist photos and bios each use this order.'}),
    el('div',{className:'morder'},
      el('div',{className:'mrow fixed'},icon('lock'),el('span',{className:'mname',textContent:'Your own files'}),el('small',{className:'dim',textContent:'Always first'})),
      list.map((x,i)=>el('div',{className:'mrow'},icon('grip'),
        el('span',{className:'mname'},x.label,x.addon?el('small',{className:'dim',textContent:' (add-on)'}):null),
        el('small',{className:'dim'},x.what.flatMap((w,i)=>[i?', ':'',el('span',{textContent:w})])),
        el('span',{className:'mbtn'},ib('up','Move up',()=>move(i,-1),false),ib('down','Move down',()=>move(i,1),false))))));
  const move=async(i,by)=>{
    const j=i+by;if(j<0||j>=list.length)return;
    const names=list.map(x=>x.name);[names[i],names[j]]=[names[j],names[i]];
    const r=await api('meta_order_set',{names});if(r){list=r.sources;draw();toast('Order saved. Covers and bios are looked up again')}
  };
  draw();
}

async function soundSheet(){
  const d=await api('sound_status',{});
  if(!d)return;
  const left=d.total-d.done-d.failed;
  sheet('Analysis',
    d.analyser?el('div',{className:'aset'},
      setting(d.analyser,'Tempo, key, energy and mood'),
      setting('Analyse new songs','Starts by itself when songs are added',flip('Analyse new songs',d.auto,async on=>{if(await act('sound_auto',{value:on}))soundSheet()})),
      el('div',{className:'sprog'},el('div',{className:'sbar'},el('i',{style:'width:'+(d.total?Math.round(100*d.done/d.total):0)+'%'})),
        el('small',{className:'dim',textContent:d.done+' of '+d.total+' songs analysed'+(d.failed?', '+d.failed+' could not be':'')})),
      el('div',{className:'bar'},
        d.running?btn('Stop',async()=>{await quiet('sound_stop',{});soundSheet()}):btn(left>0?'Analyse the rest':'Try failed songs again',async()=>{if(await act('sound_run',{again:left<=0&&d.failed>0})){toast('Analysis started');soundSheet()}})))
    :el('p',{className:'dim',textContent:'Turn on an add-on that analyses songs first. It is listed under Sources, Add-ons.'}));
  if(d.running)setTimeout(()=>{if(!$('#shade').hidden&&$('#sheet h2')?.textContent==='Analysis')soundSheet()},2500);
}
