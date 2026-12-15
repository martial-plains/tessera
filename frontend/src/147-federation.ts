/* ---------- Federation: other Tessera servers this one trusts ---------- */
let fedInfo=null,fedAt=0;
async function loadFed(){const d=await api('admin_federation',{});if(d){fedInfo=d;fedAt=Date.now();if(page==='settings')drawSettings()}}
const fedRows=(label,peers,actions)=>peers.length?[heading(label),...peers.map(p=>card(setting(p.name||p.url,
  [p.url,'Fingerprint '+p.fingerprint,p.last_seen?'Last contact '+when(p.last_seen):'',p.last_error].filter(Boolean).join(' · '),
  el('div',{className:'bar'},...actions(p)))))]:[];
function editGroup(g){
  const trusted=fedInfo.peers.filter(p=>p.status==='trusted');
  const name=field('Name, such as Nordic',{value:g?.name||'',maxLength:60,autocomplete:'off'});
  const me=el('input',{type:'checkbox',checked:g?g.include_me:true,id:'grp-me'});
  const boxes=trusted.map(p=>{const c=el('input',{type:'checkbox',checked:!!g?.members.includes(p.node_id)});return {p,c,row:el('label',{className:'row'},c,el('span',{className:'grow',textContent:p.name||p.url}))}});
  sheet(g?'Edit community':'New community',fieldLabel('Name',name),
    el('label',{className:'row'},me,el('span',{className:'grow',textContent:'Include this server'})),
    boxes.length?boxes.map(b=>b.row):el('p',{className:'dim',textContent:'Connect to servers first, then add them here.'}),
    el('div',{className:'bar',style:'margin-top:12px'},btn('Save',async()=>{
      const d=await api('admin_federation_group_save',{id:g?.id,name:name.value,include_me:me.checked,members:boxes.filter(b=>b.c.checked).map(b=>b.p.node_id)});
      if(d){fedInfo=d;fedAt=Date.now();shut();drawSettings()}},'main')));
}
function federationSettings(){
  if(!fedInfo||Date.now()-fedAt>4000){loadFed();if(!fedInfo)return loadingTiles('Loading…')}
  const apply=d=>{if(d){fedInfo=d;fedAt=Date.now();drawSettings()}};
  const name=field('Name',{value:fedInfo.name,maxLength:60,autocomplete:'off'});
  const about=field('Short description',{value:fedInfo.description,maxLength:300,autocomplete:'off'});
  const region=field('For example Nordic or Caribbean',{value:fedInfo.region||'',maxLength:40,autocomplete:'off'});
  const url=field('https://music.example.org',{value:fedInfo.url,autocomplete:'off',autocapitalize:'none',spellcheck:false});
  const add=field('https://other-server.example.org',{autocomplete:'off',autocapitalize:'none',spellcheck:false});
  const mine=fedInfo.peers.filter(p=>p.status!=='incoming'&&p.status!=='outgoing'&&p.status!=='blocked');
  const on=S.server.federation==='on';
  const run=(fn,msg)=>async()=>{const d=await fn();if(d){apply(d);if(msg)toast(msg)}};
  return [
    el('p',{className:'dim',textContent:'Federation lets independent Tessera servers know each other. For now, servers can find and trust one another. No music, listeners or listening history leave your server.'}),
    card(serverFlip('Federation','federation','Lets this server answer other servers and show its public identity')),
    on?null:el('p',{className:'dim',textContent:'Federation is off. Other servers cannot see this one.'}),
    heading('This server'),
    gpanel(null,el('div',{className:'formgrid'},fieldLabel('Name',name),fieldLabel('Short description',about),fieldLabel('Public address (how others reach you)',url),fieldLabel('Region or community, used for regional charts',region)),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Save',run(()=>api('admin_federation',{name:name.value,description:about.value,url:url.value,region:region.value}),'Saved'),'main')),
      setting('Server ID',fedInfo.node_id,pill('Copy',()=>copyText(fedInfo.node_id))),
      setting('Fingerprint','Read this out to another admin, so you both know you are connecting to the right server. '+fedInfo.fingerprint,pill('Copy',()=>copyText(fedInfo.fingerprint)))),
    heading('Network charts'),
    gpanel(null,setting('Songs need at least','Each listener who joined counts toward this. A higher number keeps smaller groups out of the chart.',
      popup('Minimum listeners',S.server.fed_min_listeners||'2',[['1','1 listener'],['2','2 listeners'],['3','3 listeners'],['5','5 listeners']],v=>serverSet('fed_min_listeners',v))),
      setting('Fetch charts now','Charts update on their own about every 30 minutes.',pill('Refresh',run(()=>api('admin_federation_charts_sync',{}),'Charts refreshed')))),
    heading('Sharing your collection'),
    gpanel(null,serverFlip('Share my collection','fed_share_catalog','Connected servers can search the albums, artists and public playlists in your shared Collection. Personal uploads and libraries are never shown'),
      serverFlip('Allow streaming','fed_share_audio','Connected servers\' listeners can play songs from your shared Collection. Only turn this on for music you have the right to share')),
    heading('Communities'),
    gpanel(null,el('p',{className:'dim',textContent:'A community is a group of connected servers with a chart of its own, such as a Nordic Top 50.'}),
      ...(fedInfo.groups||[]).map(g=>setting(g.name,(g.include_me?'This server and ':'')+g.members.length+(g.members.length===1?' other server':' other servers'),el('div',{className:'bar'},pill('Edit',()=>editGroup(g)),pill('Delete',async()=>{if(confirm('Delete “'+g.name+'”?'))apply(await api('admin_federation_group_delete',{id:g.id}))})))),
      el('div',{className:'bar',style:'margin-top:12px'},btn('New community',()=>editGroup(null)))),
    heading('Connect to a server'),
    gpanel(null,el('p',{className:'dim',textContent:'Enter the address of another Tessera server. Its admin has to accept before you are connected.'}),fieldLabel('Address',add),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Ask to connect',run(()=>api('admin_federation_peer_add',{url:add.value}),'Request sent'),'main'))),
    ...fedRows('Waiting for your answer',fedInfo.peers.filter(p=>p.status==='incoming'),p=>[
      pill('Accept',run(()=>api('admin_federation_peer_accept',{id:p.id}),'Connected')),
      pill('Block',run(()=>api('admin_federation_peer_block',{id:p.id,on:true}))),
      pill('Decline',run(()=>api('admin_federation_peer_remove',{id:p.id})))]),
    ...fedRows('Connected',mine,p=>[
      pill('Check',run(()=>api('admin_federation_peer_check',{id:p.id}),'Checked')),
      pill('Remove',async()=>{if(confirm('Disconnect from “'+(p.name||p.url)+'”?'))apply(await api('admin_federation_peer_remove',{id:p.id}))})]),
    ...fedRows('Waiting for them',fedInfo.peers.filter(p=>p.status==='outgoing'),p=>[
      pill('Try again',run(()=>api('admin_federation_peer_check',{id:p.id}))),
      pill('Cancel',run(()=>api('admin_federation_peer_remove',{id:p.id})))]),
    ...fedRows('Blocked',fedInfo.peers.filter(p=>p.status==='blocked'),p=>[
      pill('Unblock',run(()=>api('admin_federation_peer_block',{id:p.id,on:false}))),
      pill('Remove',run(()=>api('admin_federation_peer_remove',{id:p.id})))]),
    fedInfo.peers.length?null:emptyState('world','No servers yet','Add the address of another Tessera server to connect.')];
}
