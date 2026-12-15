/* ---------- Sign in ---------- */
function show(signedIn){$('#gate').hidden=signedIn;$('#app').hidden=!signedIn;$('#tabs').hidden=!signedIn;$('#round').hidden=!signedIn}
async function signIn(){
  savePlayer(true);clearTimeout(playbackPollTimer);playbackOwner=false;
  M.pause();M=media[0];speaker.entity=null;speaker.sent=false;cur=null;queue=[];order=[];index=-1;closeNow();shut();show(false);$('#mini').hidden=true;wash(null);P={};theme();
  const me=await api('me');if(!me)return;
  if(me.signed_in)return boot();
  let chosen=me.names[0]?.username||'';
  const typed=me.setup||!me.names.length;   // an admin can show names to pick from instead
  document.title=me.server||'Tessera';
  const username=field('Username',{autocomplete:'username',autocapitalize:'none',spellcheck:false}),name=field('Your name (optional)',{autocomplete:'name'}),
    password=field('Password',{type:'password',autocomplete:me.setup?'new-password':'current-password'}),code=field('Setup code',{type:'password'}),
    authCode=field('Authenticator code (if enabled)',{inputMode:'numeric',autocomplete:'one-time-code',maxLength:6});
  const hashCode=(location.hash.match(/^#\/join\/([a-z0-9]+)/i)||[])[1]||'';
  let joining=!me.setup&&!!hashCode;
  const inviteCode=field('Invite code',{value:hashCode,autocapitalize:'none',autocomplete:'off',spellcheck:false});
  const inviteNote=el('p',{className:'dim',role:'status'});
  const checkInvite=async()=>{const c=inviteCode.value.trim();if(!c){inviteNote.textContent='';return}const d=await api('invite/'+encodeURIComponent(c));inviteNote.textContent=d?(d.valid?(d.note?'Invite for '+d.note:'This invite is ready to use.'):'This invite is not valid any more. Ask for a new one.'):''};
  const form=el('form',{className:'glass',onsubmit:async e=>{
    e.preventDefault();
    if(joining){const d=await api('join',{code:inviteCode.value,username:username.value,name:name.value,password:password.value});if(d){history.replaceState(null,'',location.pathname);boot()}return}
    const d=await api(me.setup?'setup':'login',{username:typed?username.value:chosen,password:password.value,code:me.setup?code.value:authCode.value,...(me.setup?{name:name.value}:{})});
    if(d)boot();
  }});
  const drawJoin=()=>{form.replaceChildren(el('h1',{textContent:'Join '+(me.server||'Tessera')}),el('p',{className:'dim',textContent:'Choose a name and password for your own account.'}),inviteCode,inviteNote,username,name,password,
    el('button',{className:'btn main',textContent:'Create account'}),el('button',{type:'button',className:'pill',textContent:'Back to sign in',onclick:()=>{joining=false;draw()}}));checkInvite()};
  inviteCode.onchange=checkInvite;
  const draw=()=>joining?drawJoin():form.replaceChildren(el('h1',{textContent:me.setup?'Welcome to Tessera':typed?'Sign in to '+me.server:'Who’s listening?'}),
    me.setup?el('p',{className:'dim',textContent:'Create the first profile. It will be the admin and keeps any Library and playlists you already had.'}):
      typed?'':el('div',{className:'faces'},me.names.map(p=>el('button',{type:'button',className:'face'+(p.username===chosen?' on':''),onclick:()=>{chosen=p.username;draw();password.focus()}},art(p.name),el('span',{textContent:p.name})))),
    typed?username:'',me.setup?name:'',password,me.needs_code?code:'',!me.setup?authCode:'',el('button',{className:'btn main',textContent:me.setup?'Create profile':'Sign in'}),
    me.setup?null:el('button',{type:'button',className:'pill',textContent:'Have an invite code?',onclick:()=>{joining=true;draw()}}));
  draw();$('#gate').replaceChildren(form);
}
async function boot(){
  const d=await api('state');if(!d)return;
  S=d;byId=new Map(S.songs.map(s=>[s.id,s]));for(const [k,v] of remoteSongs)byId.set(k,v);
  try{P=JSON.parse(localStorage.getItem('crate:'+S.user.id))||{}}catch{P={}}
  playbackDeviceId=deviceIdForUser();playbackDeviceName=deviceName();playbackOwner=false;clearTimeout(playbackPollTimer);clearTimeout(playbackWriteTimer);
  panel=P.panel||null;reread=false;found={};rec=null;recAt=0;readAddress();found={};chart=null;picks=null;pods={feeds:[],episodes:[]};matches={pairs:[]};
  if(S.user.two_factor_setup_required){page='settings';spath=['profile'];arg=null;address()}
  country=homeCountry();
  theme();show(true);render();
  if(S.user.two_factor_setup_required)return;
  partyResume();
  sharedPlayback=await playbackRequest('playback');
  const saved=sharedPlayer(),fresh=sharedPlayback?.active;
  lastCommandId=sharedPlayback?.command_id||0;lastCommandAck=null;
  if(sharedPlayback?.device!==playbackDeviceId&&fresh){
    playbackOwner=false;if(saved)drawMini();else $('#mini').hidden=true;
  }else{
    P.player=saved||(sharedPlayback?.device?null:P.player);claimPlayback();
    restorePlayer(P.player,false);
    if(cur)savePlayer(true,true);else syncPlayback(true,true);
  }
  pollPlayback();watchScan();watchPods();if(S.user.admin)watchMatches();
}
addEventListener('beforeunload',()=>savePlayer(true));
document.addEventListener('visibilitychange',()=>{ if(document.hidden) savePlayer(true); });
initLanguage().finally(()=>signIn());
