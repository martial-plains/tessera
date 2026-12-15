/* ---------- Playlists ---------- */
let plFilter='All',plAdd=null,plAddTerm='',connectedNodes=null;
async function loadConnected(){
  if(S.server.federation!=='on'){connectedNodes=new Set();return}
  connectedNodes=new Set();
  const d=await api('fed_connected',{});connectedNodes=new Set(d?d.nodes:[]);
  if(page==='playlist')render();
}
const entryRemote=e=>{try{return e.remote?JSON.parse(e.remote):null}catch{return null}};
const nodeOf=src=>String(src).split('/')[2];
const nodeUp=r=>connectedNodes===null||connectedNodes.has(nodeOf(r.src));
const plChip=(text,on)=>el('span',{className:'plchip'+(on?' on':''),textContent:text});
const plLength=l=>l.entries.reduce((n,e)=>{const s=byId.get(e.recording_id),r=entryRemote(e);return n+(s?s.duration||0:r?r.seconds||0:0)},0);

function newPlaylist(){
      const name=field('New playlist name'),folder=field('Folder (optional)');
      const genre=field('Genre'),artist=field('Artist'),moodField=field('Mood');
      const minPlays=field('Min plays',{type:'number',min:0}),days=field('Not played in days',{type:'number',min:0});
      const check=text=>el('label',{className:'toggle'},el('input',{type:'checkbox'}),el('span',{textContent:text}));
      const never=check('Never played'),fav=check('Favourites only'),inLib=check('In my Library');
      const rules=el('div',{className:'fields',hidden:true},el('div',{className:'bar'},genre,artist,moodField),el('div',{className:'bar'},minPlays,days),el('div',{className:'bar'},never,fav,inLib));
      const smart=onoff('Smart playlist',false,on=>{rules.hidden=!on});
      const buildRules=()=>{
        if(rules.hidden)return '';
        const r={};
        if(genre.value.trim())r.genre=genre.value.trim();if(artist.value.trim())r.artist=artist.value.trim();if(moodField.value.trim())r.mood=moodField.value.trim();
        if(minPlays.value)r.min_plays=Number(minPlays.value);if(days.value)r.not_played_days=Number(days.value);
        if(never.querySelector('input').checked)r.never_played=true;if(fav.querySelector('input').checked)r.favourite=true;if(inLib.querySelector('input').checked)r.in_library=true;
        return Object.keys(r).length?JSON.stringify(r):'';
      };
      sheet('New playlist',el('div',{className:'fields'},name,folder,el('div',{className:'opt'},el('div',{className:'what'},el('div',{textContent:'Smart playlist'}),el('small',{textContent:'Fills itself with music that matches rules you choose.'})),smart),rules),
        btn('Create',async()=>{if(await act('new_playlist',{name:name.value,folder:folder.value,smart_rules:buildRules()}))shut()},'main'));
    }

PAGES.playlists=()=>{
  const pass={All:()=>true,Smart:l=>!!l.smart_rules,Shared:l=>!!l.is_public,'With others':l=>(l.collaborators||[]).length>0};
  const shown=S.playlists.filter(pass[plFilter]||pass.All);
  const groups=new Map();
  for(const l of shown){const k=(l.folder||'').trim()||'Playlists';if(!groups.has(k))groups.set(k,[]);groups.get(k).push(l)}
  const tile=l=>{
    const remote=l.entries.filter(e=>e.remote).length,secs=plLength(l);
    return el('div',{className:'pl'},el('button',{type:'button',className:'plcover',onclick:()=>go('playlist',l.id),ariaLabel:'Open '+l.name},playlistArt(l)),
      el('div',{className:'pltext'},el('b',{textContent:l.name}),el('small',{className:'dim',textContent:[plural(l.entries.length,'song'),secs?length(secs):''].filter(Boolean).join(', ')}),
        el('div',{className:'plbadges'},l.smart_rules?plChip('Smart',true):null,l.is_public?plChip('Shared'):null,(l.collaborators||[]).length?plChip('With '+l.collaborators.map(c=>c.name).slice(0,2).join(', ')):null,
          remote?plChip(remote+' from other servers'):null)));
  };
  const add=el('button',{type:'button',className:'pl plnew',onclick:newPlaylist,ariaLabel:'New playlist'},el('span',{className:'plcover'},icon('plus')),el('span',{className:'pltext'},el('b',{textContent:'New playlist'})));
  const shared=(S.shared_playlists||[]).length?[heading('Shared with you'),gpanel(null,...(S.shared_playlists||[]).map(l=>el('div',{className:'row'},art(l.name),el('div',{className:'grow'},el('div',{className:'name',textContent:l.name}),el('div',{className:'sub',textContent:(l.owner||'')+(l.description?' · '+l.description:'')})),btn('Save copy',()=>act('playlist_import_shared',{id:l.id})))))]:null;
  return [pageHead('playlists','Playlists',S.playlists.length?plural(S.playlists.length,'playlist'):'Collect songs into lists you can play in any order.',btn('New playlist',newPlaylist,'main')),
    S.playlists.length?chips(['All','Smart','Shared','With others'],plFilter,x=>{plFilter=x;render()}):null,
    S.playlists.length?(shown.length?[...groups.entries()].map(([k,list],i,all)=>[groups.size>1||k!=='Playlists'?heading(k):null,el('div',{className:'plgrid'},list.map(tile),i===all.length-1&&plFilter==='All'?add:null)]):
      el('p',{className:'dim',textContent:'No playlists match this filter.'})):
      emptyState('playlists','No playlists yet','Make one for a mood, a trip or a mix you keep coming back to.',btn('New playlist',newPlaylist,'main')),
    shared];
};

function addSongsPanel(l){
  const out=el('div'),have=new Set(l.entries.map(e=>e.recording_id)),haveSrc=new Set(l.entries.map(e=>entryRemote(e)?.src).filter(Boolean));
  const draw=()=>{
    out.replaceChildren();const q=plAddTerm.trim();
    if(q.length<2){out.append(el('p',{className:'dim',textContent:'Type at least two letters.'}));return}
    const local=S.songs.map(s=>({s,score:scoreTerm(q,s.title,s.artist,s.album)})).filter(x=>x.score>0&&!have.has(x.s.id)).sort((a,b)=>b.score-a.score).slice(0,8).map(x=>x.s);
    const rows=local.map(s=>el('div',{className:'row'},art(s.album||s.title,s.id),el('div',{className:'grow'},el('div',{className:'name',textContent:s.title}),el('div',{className:'sub',textContent:[s.artist,s.album].filter(Boolean).join(', ')})),
      ib('plus','Add '+s.title+' to '+l.name,()=>act('playlist_add',{playlist:l.id,id:s.id}))));
    if(S.server.federation==='on'){
      const found=remoteLookup('tracks',q,()=>{if(page==='playlist'&&plAdd===l.id&&plAddTerm.trim()===q)draw()});
      if(found===null)rows.push(el('p',{className:'dim',role:'status',textContent:'Looking on connected servers…'}));
      else for(const s of found)for(const r of (s.results||[]).filter(r=>r.src&&!haveSrc.has(r.src)).slice(0,6))
        rows.push(el('div',{className:'row'},art(r.album||r.title),el('div',{className:'grow'},el('div',{className:'name',textContent:r.title}),
          el('div',{className:'sub'},[r.artist,r.album].filter(Boolean).join(', ')+' ',el('span',{className:'pill',textContent:s.name||'Another server'}))),
          ib('plus','Add '+r.title+' from '+(s.name||'another server'),()=>act('playlist_add_remote',{playlist:l.id,title:r.title,artist:r.artist,album:r.album,seconds:r.seconds,format:r.format,src:r.src,server:s.name||''}))));
    }
    out.append(rows.length?gpanel(null,rows):el('p',{className:'dim',textContent:'Nothing found.'}));
  };
  const input=field('Search your music'+(S.server.federation==='on'?' and connected servers':''),{type:'search',value:plAddTerm,id:'pladd',autocomplete:'off',oninput(){plAddTerm=this.value;draw()}});
  draw();
  return el('section',{className:'gpanel glass'},el('div',{className:'bar'},input,btn('Done',()=>{plAdd=null;plAddTerm='';render()})),out);
}

function ruleChips(l){
  let r={};try{r=JSON.parse(l.smart_rules)}catch{}
  const NAMES={never_played:'Never played',favourite:'Favourites only',in_library:'In my Library'};
  const LABEL={genre:'Genre',artist:'Artist',mood:'Mood',min_plays:'At least plays',not_played_days:'Not played in days'};
  const save=async next=>{
    const ok=await act('save_playlist_details',{id:l.id,name:l.name,description:l.description||'',folder:l.folder||'',smart_rules:Object.keys(next).length?JSON.stringify(next):'',is_public:!!l.is_public});
    if(ok&&Object.keys(next).length)await act('playlist_sync_smart',{id:l.id});
  };
  const chip=k=>el('button',{type:'button',className:'plchip on rule',onclick:()=>{const n={...r};delete n[k];save(n)},ariaLabel:'Remove rule '+(NAMES[k]||LABEL[k]+' '+r[k])},
    NAMES[k]||(LABEL[k]+': '+r[k]),el('span',{textContent:'×',ariaHidden:'true'}));
  const addRule=()=>{
    let kind='genre';
    const value=field('Value',{autocomplete:'off'});
    sheet('Add a rule',el('div',{className:'stack'},
      popup('Rule',kind,[...Object.entries(NAMES),...Object.entries(LABEL)],v=>{kind=v;value.hidden=!!NAMES[v]}),value),
      btn('Add rule',async()=>{
        const n={...r};
        if(NAMES[kind])n[kind]=true;
        else{const v=value.value.trim();if(!v){toast('Enter a value');return}n[kind]=['min_plays','not_played_days'].includes(kind)?Number(v):v}
        shut();await save(n);
      },'main'));
  };
  return el('div',{className:'rulebar'},Object.keys(r).map(chip),el('button',{type:'button',className:'plchip add',onclick:addRule},icon('plus'),'Add rule'),
    el('span',{className:'dim',textContent:plural(l.entries.length,'song')+' match'}));
}

function sharePlaylist(l){
  const body=el('div',{className:'stack'});
  const draw=()=>{
    const cur=S.playlists.find(x=>x.id===l.id)||l;
    body.replaceChildren(
      gpanel(null,setting('Anyone on this server can see it','They can open it and save a copy',flip('Anyone on this server can see it',!!cur.is_public,async v=>{await act('playlist_share',{id:l.id,is_public:v});draw()}))),
      S.server.federation==='on'?el('p',{className:'dim',textContent:'People on connected servers can open it too, if you show your profile on the Social page.'}):null,
      el('b',{textContent:'Collaborators'}),
      ...(cur.collaborators||[]).map(c=>el('div',{className:'row'},el('span',{className:'grow',textContent:c.name||String(c.user_id)}),btn('Remove',async()=>{await act('playlist_collaborator_remove',{id:l.id,user_id:c.user_id});draw()}))),
      (S.profiles||[]).filter(p=>!(cur.collaborators||[]).some(c=>c.user_id===p.id)).length?el('div',{className:'bar'},...S.profiles.filter(p=>!(cur.collaborators||[]).some(c=>c.user_id===p.id)).slice(0,6).map(p=>btn('Add '+p.name,async()=>{await act('playlist_collaborator_add',{id:l.id,user_id:p.id});draw()}))):el('p',{className:'dim',textContent:'Nobody else to add yet.'}));
  };
  draw();sheet('Share '+l.name,body);
}

PAGES.playlist=()=>{
  const l=S.playlists.find(l=>l.id===arg);if(!l)return PAGES.playlists();
  if(connectedNodes===null)loadConnected();
  const items=l.entries.map(e=>{
    const s=byId.get(e.recording_id);if(s)return {e,s};
    const r=entryRemote(e);return r?{e,s:remoteSong(r,r.server||'Another server',nodeOf(r.src)),remote:r}:null;
  }).filter(Boolean);
  const playable=items.filter(x=>!x.remote||nodeUp(x.remote)).map(x=>x.s),local=items.filter(x=>!x.remote).map(x=>x.s);
  const remoteCount=items.filter(x=>x.remote).length;
  const details=()=>{
    const n=field('Playlist name',{value:l.name}),description=field('Description',{value:l.description||''}),folder=field('Folder',{value:l.folder||''});
    sheet('Playlist details',el('div',{className:'stack'},n,description,folder),
      btn('Save',async()=>{if(await act('save_playlist_details',{id:l.id,name:n.value,description:description.value,folder:folder.value,smart_rules:l.smart_rules||'',is_public:!!l.is_public}))shut()},'main'));
  };
  const versions=(l.versions||[]).slice(0,8).map(v=>btn(new Date(v.saved*1000).toLocaleString(LOC()),async()=>{if(confirm('Restore this playlist version?'))await act('playlist_restore',{id:l.id,version:v.id})}));
  const entries=[pinEntry('playlist',l.id),['Details',details],
    ['Download',async()=>{await downloadMany(local);for(const x of items.filter(x=>x.remote&&nodeUp(x.remote)))await downloadRemote(x.s)}],
    ['Duplicate',()=>act('playlist_duplicate',{id:l.id})],
    l.smart_rules?['Refresh smart rules',()=>act('playlist_sync_smart',{id:l.id})]:null,['Save version',()=>act('playlist_snapshot',{id:l.id})],
    versions.length?['Version history',()=>sheet('Version history',el('div',{className:'fields'},...versions))]:null,
    ['Delete playlist',()=>{if(confirm('Delete '+l.name+'?')){page='playlists';act('delete_playlist',{id:l.id})}}]];
  const names=[...new Set((l.collaborators||[]).map(c=>c.name))];
  const row=({e,s,remote})=>{
    const up=!remote||nodeUp(remote);
    let r;
    if(!remote)r=songRow(s,playable,{extra:item('Remove from this playlist',()=>{shut();act('playlist_remove',{entry:e.id})})});
    else r=el('div',{className:'row'+(up?'':' gone')},art(s.album||s.title),
      el('button',{type:'button',className:'grow',onclick:()=>{if(!up){toast(remote.server+' is not connected right now');return}if(party){toast('Listening parties play songs from this server.');return}P.shuffle=false;play(s,playable)}},
        el('div',{className:'name',textContent:s.title}),el('div',{className:'sub'},[s.artist,s.album].filter(Boolean).join(', ')+' ',el('span',{className:'pill',textContent:remote.server||'Another server'}),up?'':' Not connected')),
      s.duration?el('small',{textContent:time(s.duration)}):null,
      ib('heart','Save '+s.title+' to From other servers',()=>toggleSave(s),isSaved(s),isSaved(s)),
      ib('more','More options for '+s.title,()=>sheet(s.title,el('div',{className:'menu'},
        item('Play next',()=>{shut();if(up)enqueue(s,true)}),item('Add to queue',()=>{shut();if(up)enqueue(s,false)}),
        item('Remove from this playlist',()=>{shut();act('playlist_remove',{entry:e.id})})))));
    r.classList.add('inlist');
    r.prepend(grip(s.title,(from,to)=>act('playlist_move',{playlist:l.id,entry:e.id,by:l.entries.indexOf(items[to].e)-l.entries.indexOf(e)})));
    return sortable('playlist',r);
  };
  const adding=plAdd===l.id&&!l.smart_rules;
  return [hero({kind:l.smart_rules?'Smart playlist':'Playlist'+(names.length?', with '+names.slice(0,2).join(', '):''),title:l.name,sub:l.description||null,
      meta:[plural(items.length,'song'),time(items.reduce((n,x)=>n+(x.s.duration||0),0)),remoteCount?plural(remoteCount,'song')+' on other servers':''].filter(Boolean).join(', '),
      picture:playlistArt(l),
      actions:[...playActions(playable),l.smart_rules?null:btn('Add songs',()=>{plAdd=l.id;render();setTimeout(()=>$('#pladd')?.focus(),50)}),btn('Share',()=>sharePlaylist(l)),moreButton(l.name,entries)]}),
    l.smart_rules?ruleChips(l):null,
    adding?addSongsPanel(l):null,
    items.length?items.map(row):el('p',{className:'dim',textContent:l.smart_rules?'No songs match these rules yet.':'This playlist is empty. Use Add songs to search your music and connected servers.'})];
};
