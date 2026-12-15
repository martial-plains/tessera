/* ---------- Invites, webhooks, scrobbling, allowed addresses ---------- */
const copyText=(text,done='Copied')=>{
  const ok=()=>toast(done);
  if(navigator.clipboard?.writeText)navigator.clipboard.writeText(text).then(ok,()=>toast('Could not copy. Select the text and copy it.'));
  else{const t=el('textarea',{value:text});document.body.append(t);t.select();try{document.execCommand('copy');ok()}catch{toast('Could not copy. Select the text and copy it.')}t.remove()}
};
const select=(label,options,value)=>{const s=el('select',{className:'field'},...options.map(([v,t])=>el('option',{value:String(v),textContent:t})));s.value=String(value);s.setAttribute('aria-label',label);return s};
const fieldLabel=(text,control)=>el('label',{className:'flab'},el('small',{className:'dim',textContent:text}),control);
let adminInvites=null,adminHooks=null,adminIp=null,lastInvite=null;
async function loadInvites(){adminInvites=await api('admin_invites',{});if(page==='invites')render()}
function invitesPage(){
  const head=(...a)=>pageHead('invites','Invites','Share a link so someone can create their own account. Each link works for a set number of people.',...a);
  if(!adminInvites){loadInvites();return [head(),loadingTiles('Loading invites…')]}
  const note=field('Who is it for? (optional)',{maxLength:80});
  const role=select('Role',[[0,'No role (a regular listener)'],...(adminInvites.roles||[]).map(r=>[r.id,r.name])],0);
  const uses=select('People who can use it',[[1,'One person'],[2,'2 people'],[5,'5 people'],[10,'10 people'],[50,'50 people']],1);
  const days=select('Valid for',[[1,'1 day'],[7,'7 days'],[30,'30 days'],[0,'No expiry']],7);
  const link=c=>location.origin+'/#/join/'+c;
  const create=async()=>{
    const d=await api('admin_invite_create',{note:note.value,role:+role.value,uses:+uses.value,days:+days.value});
    if(d){lastInvite=d.code;note.value='';await loadInvites()}
  };
  const mine=lastInvite?el('div',{className:'opt'},el('div',{className:'what'},el('div',{textContent:'Invite ready'}),el('small',{className:'invlink',textContent:link(lastInvite)})),btn('Copy link',()=>copyText(link(lastInvite),'Link copied'),'main')):null;
  const rows=(adminInvites.invites||[]).map(i=>{
    const live=i.status==='active';
    const bits=[i.role?'Role: '+i.role:'',live?plural(i.uses_left,'use')+' left':i.status==='used up'?'All uses taken':'Expired',i.expires?(live?'expires '+when(i.expires):''):'no expiry',i.used?i.used+' joined':''].filter(Boolean).join(', ');
    return stacked(setting(i.note||'Invite '+i.code.slice(0,4)+'…',bits),live?pill('Copy link',()=>copyText(link(i.code),'Link copied')):null,pill('Remove',async()=>{if(await api('admin_invite_revoke',{code:i.code}))loadInvites()}));
  });
  return [head(),
    gpanel('New invite',el('div',{className:'formgrid'},fieldLabel('For',note),fieldLabel('Role',role),fieldLabel('Uses',uses),fieldLabel('Expires',days)),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Create invite',create,'main'))),
    mine,
    heading('Invites'),rows.length?card(rows):emptyState('people','No invites yet','Create one above and send the link to the person joining.')];
}
const stacked=(row,...controls)=>{row.classList.add('stack');row.append(el('div',{className:'acts'},...controls.filter(Boolean)));return row};
const HOOK_EVENTS={play:'A song is played',joined:'Someone joins with an invite',login_failed:'A sign-in fails',task_finished:'A server task finishes'};
async function loadHooks(){adminHooks=await api('admin_webhooks',{});if(page==='webhooks')render()}
function webhooksPage(){
  const head=(...a)=>pageHead('webhooks','Webhooks','Send a message to another app, such as Home Assistant or n8n, when something happens here.',...a);
  if(!adminHooks){loadHooks();return [head(),loadingTiles('Loading webhooks…')]}
  const url=field('https://example.com/hook',{type:'url',autocapitalize:'none',spellcheck:false});
  const secret=field('Signing secret (optional)',{autocomplete:'off'});
  const picked=new Set(['play']);
  const boxes=(adminHooks.events||[]).map(e=>{const b=el('button',{type:'button',className:'pill'+(picked.has(e)?' on':''),textContent:HOOK_EVENTS[e]||e,onclick(){if(picked.has(e))picked.delete(e);else picked.add(e);b.classList.toggle('on',picked.has(e));b.setAttribute('aria-pressed',picked.has(e))}});b.setAttribute('aria-pressed',picked.has(e));return b});
  const add=async()=>{if(await api('admin_webhook_add',{url:url.value,secret:secret.value,events:[...picked]})){url.value='';secret.value='';toast('Webhook added');loadHooks()}};
  const rows=(adminHooks.hooks||[]).map(h=>stacked(setting(h.url,[h.events.split(',').map(e=>HOOK_EVENTS[e]||e).join(', '),h.signed?'signed':'',h.last_at?'last: '+(h.last_status||'sent')+', '+when(h.last_at):'not sent yet'].filter(Boolean).join(' · ')),
    pill('Send test',async()=>{const d=await api('admin_webhook_test',{id:h.id});if(d){toast('Test sent: '+d.status);loadHooks()}}),
    flip('Webhook on',!!h.active,async v=>{if(await api('admin_webhook_toggle',{id:h.id,on:v}))loadHooks()}),
    pill('Remove',async()=>{if(confirm('Remove this webhook?')&&await api('admin_webhook_delete',{id:h.id}))loadHooks()})));
  const fmKey=field('Last.fm API key',{value:adminHooks.lastfm_key||'',autocomplete:'off',spellcheck:false}),fmSecret=field(adminHooks.lastfm_secret_set?'Shared secret (saved, type to replace)':'Last.fm shared secret',{type:'password',autocomplete:'off'});
  return [head(),
    gpanel('Add a webhook',el('div',{className:'formgrid one'},fieldLabel('Address',url),fieldLabel('Secret',secret)),
      el('p',{className:'dim',textContent:'Pick what to send. With a secret, each message carries an X-Tessera-Signature header (HMAC-SHA256 of the body).'}),
      el('div',{className:'bar wrap'},boxes),el('div',{className:'bar',style:'margin-top:12px'},btn('Add webhook',add,'main'))),
    heading('Your webhooks'),rows.length?card(rows):emptyState('webhooks','No webhooks yet','Add one above to start sending events.'),
    heading('Last.fm for scrobbling'),
    gpanel(null,el('p',{className:'dim',textContent:'Members can send their plays to Last.fm once you add an API account. Create one at last.fm/api, then paste its key and shared secret here.'}),
      el('div',{className:'formgrid'},fieldLabel('API key',fmKey),fieldLabel('Shared secret',fmSecret)),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Save Last.fm keys',async()=>{if(await api('admin_lastfm_keys',{key:fmKey.value,secret:fmSecret.value})){toast('Last.fm keys saved');loadHooks()}})))];
}
let scrobbleInfo=null;
async function loadScrobble(){scrobbleInfo=await api('scrobble_status',{});if(page==='settings')drawSettings()}
function scrobbleSettings(){
  if(!scrobbleInfo){loadScrobble();return loadingTiles('Loading…')}
  const have=n=>(scrobbleInfo.services||[]).find(x=>x.service===n);
  const refresh=()=>loadScrobble();
  const status=x=>[x.ok+' sent',x.queued?x.queued+' waiting to send':'',x.last_error?'Last problem: '+x.last_error:''].filter(Boolean).join(', ');
  const lb=have('listenbrainz'),fm=have('lastfm'),ss=have('subsonic');
  const token=field('ListenBrainz user token',{autocomplete:'off',spellcheck:false});
  const fmUser=field('Last.fm username',{autocomplete:'off',autocapitalize:'none'}),fmPass=field('Last.fm password',{type:'password',autocomplete:'off'});
  const gone=n=>async()=>{if(confirm('Stop sending plays to '+(n==='lastfm'?'Last.fm':n==='subsonic'?'your Subsonic servers':'ListenBrainz')+'?')&&await api('scrobble_disconnect',{service:n}))refresh()};
  return [el('p',{className:'dim',textContent:'A play is sent once you have heard half a song, or 30 seconds of it. If a service can’t be reached, plays wait and go out later.'}),
    heading('ListenBrainz'),
    lb?card(setting('Connected as '+lb.name,status(lb),pill('Disconnect',gone('listenbrainz')))):
      gpanel(null,el('p',{className:'dim',textContent:'Copy your user token from your ListenBrainz profile page.'}),fieldLabel('Token',token),el('div',{className:'bar',style:'margin-top:12px'},btn('Connect ListenBrainz',async()=>{const d=await api('scrobble_connect',{service:'listenbrainz',token:token.value});if(d){toast('Connected as '+d.name);refresh()}},'main'))),
    heading('Last.fm'),
    fm?card(setting('Connected as '+fm.name,status(fm),pill('Disconnect',gone('lastfm')))):
      scrobbleInfo.lastfm_ready?gpanel(null,el('p',{className:'dim',textContent:'Your password is used once to sign in and is not kept.'}),el('div',{className:'formgrid'},fieldLabel('Username',fmUser),fieldLabel('Password',fmPass)),el('div',{className:'bar',style:'margin-top:12px'},btn('Connect Last.fm',async()=>{const d=await api('scrobble_connect',{service:'lastfm',username:fmUser.value,password:fmPass.value});if(d){fmPass.value='';toast('Connected as '+d.name);refresh()}},'main'))):
        card(setting('Not set up on this server','Ask an admin to add the Last.fm API key in Administration, then Webhooks.')),
    heading('Subsonic servers'),
    ss?card(setting('Reporting to your Subsonic servers',status(ss),pill('Turn off',gone('subsonic')))):
      gpanel(null,el('p',{className:'dim',textContent:'Tell the Subsonic, Navidrome or Gonic server a song came from that you played it, so its own play counts stay right. Songs from other places are not reported.'}),el('div',{className:'bar',style:'margin-top:12px'},btn('Turn on',async()=>{const d=await api('scrobble_connect',{service:'subsonic'});if(d){toast('Reporting to your Subsonic servers');refresh()}},'main')))];
}
async function loadIp(){adminIp=await api('admin_ip_allow',{});if(page==='security')render()}
function ipCard(){
  if(!adminIp){loadIp();return el('div')}
  const rules=el('textarea',{className:'field',rows:4,value:adminIp.rules||'',placeholder:'192.168.1.0/24\n10.0.0.5',spellcheck:false});rules.setAttribute('aria-label','Allowed addresses');
  let proxy=!!adminIp.proxy;
  const sw=el('button',{type:'button',className:'switch',onclick(){proxy=!proxy;sw.setAttribute('aria-checked',proxy)}},el('i'));sw.setAttribute('role','switch');sw.setAttribute('aria-checked',proxy);sw.setAttribute('aria-label','Behind a reverse proxy');
  const save=async()=>{const d=await api('admin_ip_allow',{rules:rules.value,proxy});if(d){adminIp=d;toast(d.rules?'Only those addresses can connect now':'Everyone can connect again');render()}};
  return [heading('Allowed addresses'),gpanel(null,
    el('p',{className:'dim',textContent:'Leave this empty to allow everyone who can reach the server. Add addresses or ranges, one per line, to let only those connect. This computer can always connect.'}),
    adminIp.overridden?el('p',{className:'dim',textContent:'The CRATE_IP_ALLOW=off setting is on, so this list is ignored until it is removed.'}):null,
    rules,
    setting('Server is behind a reverse proxy','Use the address the proxy forwards. Only turn this on if the proxy always sets it.',sw),
    el('p',{className:'dim',textContent:'Your address right now: '+(adminIp.your_ip||'unknown')}),
    el('div',{className:'bar'},btn('Save addresses',save,'main')))];
}
