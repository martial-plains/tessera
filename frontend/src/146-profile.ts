/* ---------- Your profile on other servers ---------- */
let socialMe=null,socialAt=0;
async function loadSocialMe(){const d=await api('social_me',{});if(d){socialMe=d;socialAt=Date.now();if(page==='social')render()}}
function socialNetwork(){
  if(!socialMe||Date.now()-socialAt>4000){loadSocialMe();if(!socialMe)return loadingTiles('Loading…')}
  const m=socialMe;
  const bio=field('A line about you',{value:m.bio||'',maxLength:300,autocomplete:'off'});
  const set=async args=>{const d=await api('social_me',args);if(d){socialMe=d;socialAt=Date.now();render();return d}};
  return [
    el('p',{className:'dim',textContent:'People on servers your admin has connected can look you up, follow you and open your public playlists. It is off until you turn it on. Nobody else can see it.'}),
    !m.enabled?el('p',{className:'dim',textContent:'An admin has not turned on federation, so this does nothing yet.'}):null,
    gpanel(null,setting('Show my profile to connected servers',m.handle?'People find you as '+m.handle:'Your admin needs to set this server\'s public address first',
      flip('Show my profile',m.on,v=>set({on:v}))),
      el('div',{className:'formgrid'},fieldLabel('About you',bio)),
      el('div',{className:'bar',style:'margin-top:12px'},btn('Save',async()=>{if(await set({bio:bio.value}))toast('Saved')},'main'),
        m.handle?btn('Copy my address',()=>copyText(m.handle,'Copied')):null)),
    heading('Followers on other servers'),
    m.followers.length?gpanel(null,m.followers.map(f=>setting(f.name,'on '+f.server+' · since '+when(f.added)))):
      el('p',{className:'dim',textContent:m.on?'No one yet. Share your address so people can find you.':'Turn on your profile and people can follow you.'})];
}
