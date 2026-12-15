ICON.grip='<path d="M5 8h14M5 12h14M5 16h14"/>';
ICON.lock='<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>';
let addons=null,addonsAsked=false;
ICON.plug='<path d="M9 3v5M15 3v5M6 8h12v4a6 6 0 0 1-12 0zM12 18v3"/>';
async function loadAddons(){
  addonsAsked=true;
  const d=await quiet('addon_list');
  addons=d||{addons:[],folder:''};
  if(page==='sources')render();
}
const addonsRefresh=()=>{loadAddons();[2500,6000].forEach(ms=>setTimeout(async()=>{if(page==='sources'){await load();loadAddons()}},ms))};
const ADDON_STATE={on:['On','good'],off:['Off',''],setup:['Needs setup','warn'],problem:['Problem','warn'],broken:['Cannot be used','warn']};
function addonCard(x){
  const [word,tone]=ADDON_STATE[x.status]||ADDON_STATE.off;
  const sub=x.status==='broken'?x.error:[x.version?[el('span',{textContent:'Version'}),' '+x.version]:null,x.author?[el('span',{textContent:'by'}),' '+x.author]:null].filter(Boolean).flatMap((p,i)=>i?[' · ',...p]:p);
  const tags=[el('span',{className:'tag'+(tone==='warn'?' warn':''),textContent:word}),...(x.status==='broken'?[]:(x.provides||['songs']).map(w=>el('span',{className:'tag',textContent:{songs:'Songs',cover:'Covers',photo:'Photos',bio:'Bios',analysis:'Analysis'}[w]||w}))),
    x.status==='on'&&x.songs?el('span',{className:'tag',textContent:plural(x.songs,'song')}):null];
  const buttons=x.status==='broken'?[]:x.status==='on'||x.status==='problem'
    ?[btn('Settings',()=>addonForm(x)),btn('Turn off',async()=>{if(await act('addon_off',{id:x.id})){toast('Turned off');loadAddons()}})]
    :[btn(x.status==='off'?'Turn on':'Set up',()=>addonForm(x),'main')];
  return el('div',{className:'addon'},
    el('div',{className:'aicon'},icon('plug')),
    el('div',{className:'ainfo'},el('b',{textContent:x.name}),el('small',{className:'dim'},sub),
      x.error&&x.status!=='broken'?el('small',{className:'aerr',textContent:x.error}):null,
      el('div',{className:'atags'},tags.filter(Boolean))),
    el('div',{className:'abtns'},buttons));
}
function addonForm(x){
  const boxes=x.fields.map(f=>input(f.label,f.secret&&f.has?'Saved. Leave empty to keep it':f.placeholder||'',f.value||'',f.secret));
  const program=input('Program that will run','',x.run);program.disabled=true;
  form(x.name,null,'integrations','This add-on asks for these settings. They are saved sealed, like your other keys.',[...boxes,program],
    {saveText:'Test and turn on',save:async()=>{
      const settings={};x.fields.forEach((f,i)=>settings[f.key]=boxes[i].value);
      const ok=await act('addon_on',{id:x.id,settings});if(ok){toast('Turned on');addonsRefresh()}return ok}});
}
function addonFolder(path){
  sheet('Add-ons folder',el('div',{className:'ssteps'},
    el('p',{textContent:'Put each add-on in its own folder here:'}),el('code',{className:'apath',textContent:path||'addons'}),
    el('p',{className:'dim',textContent:'Each one needs a manifest.json and a program. Tessera does not run anything until you turn an add-on on.'})));
}
function addonsSection(){
  if(!canAdmin('integrations'))return el('div');
  if(!addonsAsked)loadAddons();
  const list=addons?.addons||[];
  return el('div',{},
    el('div',{className:'ahead2'},el('div',{},heading('Add-ons'),el('p',{className:'dim',textContent:'Small programs that bring in another service. Only admins can add them.'})),
      btn('Where add-ons go',()=>addonFolder(addons?.folder))),
    el('div',{className:'addons glass'},
      list.map(addonCard),
      el('div',{className:'adrop dim',textContent:list.length?'Drop a folder into the add-ons folder and it shows up here. Nothing runs until you turn it on.':addons?'No add-ons yet. Drop a folder into the add-ons folder and it shows up here. Nothing runs until you turn it on.':'Looking…'})));
}
