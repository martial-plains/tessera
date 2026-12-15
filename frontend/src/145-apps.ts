/* ---------- Connected apps: access tokens for other apps and your own interfaces ---------- */
let appTokens=null;
async function loadTokens(){const d=await api('tokens');if(!d)return;appTokens=d.tokens||[];if(page==='settings')drawSettings()}
function tokenCreated(made){
  const box=el('input',{className:'field mono',value:made.token,readOnly:true,spellcheck:false});box.setAttribute('aria-label','New token');
  sheet('Your new token',
    el('p',{className:'dim',textContent:'Copy it now. It is shown only once, so make a new one if you lose it. Anyone with it can use Tessera as you, within its access.'}),
    box,el('div',{className:'bar',style:'margin-top:12px'},btn('Copy token',()=>copyText(made.token,'Token copied'),'main')));
  box.focus();box.select();
}
function connectedApps(){
  if(!appTokens){loadTokens();return loadingTiles('Loading…')}
  const off=S.server?.api_enabled==='off';
  const name=field('Name, like Pixel phone',{maxLength:60,autocomplete:'off'});
  const scope=select('Access',[['full','Full access'],['read','Read only']],'full');
  const days=select('Expires',[[0,'Never'],[30,'In 30 days'],[90,'In 90 days'],[365,'In a year']],0);
  const make=async()=>{
    const made=await api('token_create',{name:name.value,scope:scope.value,days:+days.value});
    if(made){name.value='';tokenCreated(made);loadTokens()}
  };
  const used=t=>t.last_used?'Last used '+when(t.last_used):'Never used';
  const list=appTokens.map(t=>card(setting(t.name,[t.scope==='read'?'Read only':'Full access',used(t),t.expires?'Expires '+when(t.expires):'Never expires'].join(' · '),
    pill('Remove',async()=>{if(confirm('Remove “'+t.name+'”? Any app using it is signed out.')&&await api('token_revoke',{id:t.id})){toast('Token removed');loadTokens()}}))));
  return [
    el('p',{className:'dim',textContent:'Other apps, and interfaces you or others build, sign in to Tessera with a token instead of your password. You can remove one at any time.'}),
    off?el('p',{className:'dim',textContent:'An admin has turned off outside apps, so tokens do not work for now.'}):null,
    gpanel(null,el('p',{className:'dim',textContent:'Address for apps: '+location.origin}),
      el('div',{className:'formgrid'},fieldLabel('Name',name),fieldLabel('Access',scope),fieldLabel('Expires',days)),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Create token',make,'main'),btn('Open API reference',()=>window.open('/api/v1/docs','_blank','noopener')))),
    heading('Your tokens'),
    list.length?list:emptyState('integrations','No tokens yet','Make one to sign in from another app.'),
    canAdmin('integrations')?mcpPanel():null];
}
