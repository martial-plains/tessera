/* ---------- Genre tidy-up ---------- */
let genreInfo=null,genreBusy=false;
async function loadGenres(){genreBusy=true;const d=await api('admin_genres');genreBusy=false;if(d){genreInfo=d;if(page==='genres')render()}}
function genreCard(g){
  const picked=new Set(g.variants.map(v=>v.name)),name=field('Merged genre name',{value:g.name,maxLength:60});
  const run=async(btnEl)=>{
    const from=[...picked];if(!from.length){toast('Pick at least one genre');return}
    const r=await api('genre_merge',{to:name.value,from});if(r){toast('Merged '+plural(r.changed,'song'));genreInfo=null;await load();render()}
  };
  const rows=g.variants.map(v=>{
    const box=el('input',{type:'checkbox',checked:true,onchange(){this.checked?picked.add(v.name):picked.delete(v.name)}});box.setAttribute('aria-label','Include '+v.name);
    return el('label',{className:'gvar'},box,el('span',{className:'gname',textContent:v.name}),el('small',{className:'dim',textContent:plural(v.songs,'song')}))});
  return el('article',{className:'gcard glass'},
    el('div',{className:'gtop'},el('b',{textContent:g.variants.length>1?'Looks like one genre':'Has a standard name'}),el('span',{className:'gtag',textContent:g.reason==='synonym'?'Same meaning':'Spelling'})),
    el('div',{className:'gvars'},rows),fieldLabel('Name it',name),
    el('div',{className:'bar'},btn('Merge into one',run,'main'),btn('These are different',async()=>{if(await api('genre_ignore',{id:g.id})){genreInfo=null;render()}})));
}
function genresPage(){
  const head=(...a)=>pageHead('genres','Genres','Merge the same genre written different ways.',...a);
  if(!genreInfo){if(!genreBusy)loadGenres();return [head(),loadingTiles('Looking at your genres…')]}
  const d=genreInfo;
  const all=async()=>{
    if(!confirm('Merge all '+d.groups.length+' suggestions with the names shown? You can undo each merge afterwards.'))return;
    let n=0;for(const g of d.groups){const r=await api('genre_merge',{to:g.name,from:g.variants.map(v=>v.name)});if(r)n+=r.changed}
    toast('Merged '+plural(n,'song'));genreInfo=null;await load();render();
  };
  const undo=async h=>{if(await api('genre_undo',{id:h.id})){toast('Merge undone');genreInfo=null;await load();render()}};
  return [head(d.groups.length>1?btn('Merge all',all):null,btn('Refresh',()=>{genreInfo=null;render()})),
    statTiles([['Genres in use',number(d.genres),''],['Suggested merges',String(d.groups.length),''],['Dismissed',String(d.dismissed),'']]),
    el('p',{className:'dim',textContent:'Merging changes the genre in Tessera only. Your files and their tags stay as they are, and new scans use the names you chose.'}),
    d.groups.length?d.groups.map(genreCard):emptyState('genres','Your genres look tidy','No spellings or names that mean the same thing were found.',d.dismissed?btn('Show dismissed suggestions',async()=>{if(await api('genre_unignore_all',{})){genreInfo=null;render()}}):null),
    d.history.length?[heading('Recent merges'),gpanel(null,el('ol',{className:'timeline'},d.history.map(h=>el('li',{},el('span',{className:'dot '+(h.undone?'':'good')}),
      el('div',{},el('b',{textContent:h.to+(h.undone?' (undone)':'')}),el('small',{className:'dim',textContent:h.from.join(', ')+' · '+plural(h.songs,'song')})),
      h.undone?el('time',{className:'dim',textContent:when(h.at)}):btn('Undo',()=>undo(h))))))]:null];
}
