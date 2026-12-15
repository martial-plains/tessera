/* ---------- Discover ---------- */
const SECTIONS={featured:'Featured',foryou:'Recommended for you',mixes:'Daily Mixes',mystations:'Stations for you',albums:'New albums',played:'Your most played',moods:'Moods',genres:'Genres',recent:'Jump back in',random:'Picked at random',stations:'Your stations',episodes:'New episodes'};
const COUNTRIES='ag Antigua and Barbuda,ar Argentina,au Australia,bs Bahamas,bb Barbados,bz Belize,br Brazil,ca Canada,co Colombia,dm Dominica,do Dominican Republic,fr France,de Germany,gh Ghana,gd Grenada,gy Guyana,in India,ie Ireland,it Italy,jm Jamaica,jp Japan,ke Kenya,mx Mexico,nl Netherlands,ng Nigeria,za South Africa,kr South Korea,es Spain,kn St Kitts and Nevis,lc St Lucia,vc St Vincent and the Grenadines,sr Suriname,se Sweden,tt Trinidad and Tobago,gb United Kingdom,us United States,ve Venezuela'.split(',').map(x=>[x.slice(0,2),x.slice(3)]);
const countryName=code=>COUNTRIES.find(c=>c[0]===code)?.[1]||code.toUpperCase();
function homeCountry(){
  const said=(S.user.country||'').trim().toLowerCase().replace('&','and');
  const found=COUNTRIES.find(([c,n])=>c===said||n.toLowerCase()===said)?.[0];
  const region=(navigator.language.split('-')[1]||'').toLowerCase();
  return found||(COUNTRIES.some(c=>c[0]===region)?region:'us');
}
const discoverList=()=>P.discover||['featured','foryou','mixes','mystations','albums','chart:'+homeCountry(),'played','moods','genres'];
const sectionName=id=>id.startsWith('chart:')?'Top songs: '+countryName(id.slice(6)):SECTIONS[id];
const charts=new Map(),opened=new Set(),slid=new Map();
function loadChart(code){
  if(!charts.has(code)){
    charts.set(code,null);
    api('chart/'+code).then(d=>{charts.set(code,d?d.songs:false);if(page==='discover'||page==='home')render()});
  }
  return charts.get(code);
}
function daily(list){
  const day=new Date().toDateString();
  return list.map(s=>[hue(day+s.id)*1000+(s.id*7919)%997,s]).sort((a,b)=>a[0]-b[0]).map(x=>x[1]);
}
function newestAlbums(songs){
  const map=new Map();
  for(const s of songs){if(!s.album)continue;const a=map.get(s.album)||{name:s.album,songs:[],added:0};a.songs.push(s);a.added=Math.max(a.added,s.added||0);map.set(s.album,a)}
  return [...map.values()].sort((a,b)=>b.added-a.added);
}
function heading(text,more,fn){return el('div',{className:'shead'},el('h2',{textContent:text}),more?el('button',{type:'button',textContent:more,onclick:fn,ariaLabel:more+', '+text}):null)}
function shelfRow(name,kids,cls='shelf'){
  const box=el('div',{className:cls,onscroll(){slid.set(name,this.scrollLeft)}},kids);
  requestAnimationFrame(()=>box.scrollLeft=slid.get(name)||0);
  return box;
}
function featureCard(label,name,sub,songs){
  const h=hue(name),card=el('button',{type:'button',className:'feature',onclick:()=>play(songs[0],songs)},el('span',{textContent:label}),
    el('span',{className:'foot'},el('span',{},el('b',{textContent:name}),el('small',{textContent:sub})),el('i',{ariaHidden:'true'},icon('play'))));
  card.style.background=`linear-gradient(150deg,hsl(${h} 58% 40%),hsl(${(h+40)%360} 55% 28%))`;return card;
}
function rankRow(n,key,id,title,sub,onclick,end){
  return el('div',{className:'rank'},art(key,id),el('b',{textContent:n}),el(onclick?'button':'div',{className:'grow',...(onclick?{type:'button',onclick}:{})},el('div',{className:'name',textContent:title}),el('div',{className:'sub',textContent:sub})),end);
}
const more=(id,total,few)=>total>few?[opened.has(id)?'Show less':'Show all',()=>{opened.has(id)?opened.delete(id):opened.add(id);render()}]:[];
let rec=null,recAt=0,recBusy=false;
function recommendations(){
  if(!recBusy&&Date.now()-recAt>600000){
    recBusy=true;
    api('recommend').then(d=>{recBusy=false;recAt=Date.now();if(d){rec=d;if(['discover','radio','home'].includes(page))render()}});
  }
  return rec;
}
async function startRadio(seed){
  const d=await api('station/'+encodeURIComponent(seed));if(!d)return;
  const list=d.songs.map(i=>byId.get(i)).filter(s=>s&&pick(s));
  if(!list.length){toast('Not enough music for that station yet');return}
  P.shuffle=false;pref();play(list[0],list);
}
function stationCards(name){
  const r=recommendations();
  if(!r)return el('p',{className:'dim',textContent:'Making your stations…'});
  if(!r.stations.length)return el('p',{className:'dim',textContent:'Add some music and your stations appear here.'});
  return [r.learned?null:el('p',{className:'dim',textContent:'These start from your biggest genres. Play and heart songs to make them yours.'}),
    shelfRow(name,r.stations.map(s=>{const card=featureCard('Station',s.name,s.about,[]);card.onclick=()=>startRadio(s.id);return card}),'features')];
}
function discoverSection(id,base){
  const title=sectionName(id);
  if(id==='mixes')return [heading(title),mixesShelf(id)];
  if(id==='mystations')return [heading(title,'Radio',()=>go('radio')),stationCards(id)];
  if(id==='foryou'){
    const r=recommendations(),keep=new Set(base.map(s=>s.id));
    const list=(r?.recommended||[]).filter(i=>keep.has(i)).map(i=>byId.get(i));
    return [heading(title,...more(id,list.length,6)),!list.length?el('p',{className:'dim',textContent:!r?'Looking…':'Play and heart a few songs, and suggestions appear here.'}):
      el('div',{className:'ranks'},list.slice(0,opened.has(id)?30:6).map(s=>rankRow('',s.album||s.title,s.id,s.title,s.artist,()=>play(s,list),ib('more','More options for '+s.title,()=>songMenu(s)))))];
  }
  if(id.startsWith('chart:')){
    const list=loadChart(id.slice(6));
    if(!list)return [heading(title),el('p',{className:'dim',textContent:list===null?'Loading the chart…':'Could not load this chart.'}),list===false?btn('Try again',()=>{charts.delete(id.slice(6));render()}):null];
    const own=new Map(S.songs.map(s=>[s.song_key,s]));
    return [heading(title,...more(id,list.length,6)),el('p',{className:'dim source',textContent:'Most played on Apple Music'}),
      el('div',{className:'ranks'},list.slice(0,opened.has(id)?50:6).map((c,i)=>{
        const s=own.get(c.key);
        return rankRow(i+1,c.title,s?.id,c.title,c.artist,s?()=>play(s,[s]):null,
          s?ib('play','Play '+c.title,()=>play(s,[s])):c.url.startsWith('https://')?el('a',{href:c.url,target:'_blank',rel:'noopener',className:'out',textContent:'Apple Music'}):null)}))];
  }
  if(id==='featured'){
    const cards=[],byGenre=new Map();
    for(const s of base)for(const g of genres(s))if(g!=='Unknown')(byGenre.get(g)||byGenre.set(g,[]).get(g)).push(s);
    const pool=[...byGenre].filter(x=>x[1].length>2);
    if(pool.length){const [g,x]=pool[hue(new Date().toDateString())%pool.length],mix=daily(x).slice(0,50);cards.push(featureCard('Mix of the day',g+' mix',plural(mix.length,'song'),mix))}
    const album=newestAlbums(base)[0];
    if(album)cards.push(featureCard('Newest album',album.name,album.songs[0].artist+', '+plural(album.songs.length,'song'),album.songs));
    const unheard=base.filter(s=>!s.plays);
    if(unheard.length)cards.push(featureCard('Rediscover','Fresh ears','Songs you never played',daily(unheard).slice(0,50)));
    return cards.length?shelfRow(id,cards,'features'):null;
  }
  if(id==='albums'){
    const list=newestAlbums(base).slice(0,20);
    return list.length?[heading(title,'Show all',()=>{libView='Albums';go('collection')}),
      shelfRow(id,list.map(a=>el('button',{type:'button',className:'card',onclick:()=>go('album',a.name)},art(a.name,a.songs[0].id),el('div',{className:'name',textContent:a.name}),el('div',{className:'sub',textContent:a.songs[0].artist}))))]:null;
  }
  if(id==='played'||id==='recent'){
    const key=id==='played'?'plays':'last_played',list=base.filter(s=>s[key]).sort((a,b)=>b[key]-a[key]).slice(0,50);
    return [heading(title,...more(id,list.length,6)),list.length?el('div',{className:'ranks'},list.slice(0,opened.has(id)?50:6).map((s,i)=>
      rankRow(id==='played'?i+1:'',s.album||s.title,s.id,s.title,s.artist,()=>play(s,list),ib('more','More options for '+s.title,()=>songMenu(s))))):el('p',{className:'dim',textContent:'Play some music and it shows up here.'})];
  }
  if(id==='moods'||id==='genres'){
    const isMood=id==='moods',names=[...new Set(base.flatMap(s=>isMood?s.moods:genres(s)))].sort(),chosen=isMood?mood:genre;
    const has=(s,n)=>(isMood?s.moods:genres(s)).includes(n),choose=x=>{if(isMood)mood=mood===x?null:x;else genre=genre===x?null:x;render()};
    const x=chosen?base.filter(s=>has(s,chosen)):[];
    return [heading(title),!names.length?el('p',{className:'dim',textContent:isMood?'Add moods from any song’s ⋯ menu.':'No genres yet.'}):
      P.cards==='pills'?chips(names,chosen,choose):tiles(names,chosen,n=>base.filter(s=>has(s,n)).length,choose),
      chosen&&x.length?[el('h2',{id:'picked',textContent:cap(chosen)}),playButtons(x),songList(x)]:null];
  }
  if(id==='random'){
    if(!picks)picks=S.songs.map(s=>[Math.random(),s.id]).sort((a,b)=>a[0]-b[0]).map(x=>x[1]);
    const keep=new Set(base.map(s=>s.id)),x=picks.filter(i=>keep.has(i)).slice(0,15).map(i=>byId.get(i));
    return [heading(title,'Shuffle again',()=>{picks=null;render()}),playButtons(x),songList(x)];
  }
  if(id==='stations')return [heading(title,'Radio',()=>go('radio')),S.stations.length?stationGrid(S.stations,true,'mine'):el('p',{className:'dim',textContent:'Save stations on the Radio page.'})];
  if(id==='episodes')return [heading(title,'Podcasts',()=>go('podcasts')),pods.episodes.length?el('div',{className:'ranks'},pods.episodes.slice(0,6).map(e=>{
    const show=pods.feeds.find(f=>f.url===e.feed)?.title||'';
    return rankRow('',show||e.title,null,e.title,show,()=>playEpisode(e,show))})):el('p',{className:'dim',textContent:'Subscribe on the Podcasts page.'})];
  return null;
}
function grip(name,move){
  const b=el('button',{type:'button',className:'grip',textContent:'≡',ariaLabel:'Move '+name,title:'Drag to reorder'});
  const peers=row=>[...row.parentNode.children].filter(x=>x.dataset.sort===row.dataset.sort);
  const middle=x=>{const r=x.getBoundingClientRect();return r.top+r.height/2};
  b.onpointerdown=down=>{
    if(down.button)return;
    down.preventDefault();
    const row=b.closest('[data-sort]'),from=peers(row).indexOf(row);
    let y=down.clientY,box=row.parentElement;
    while(box&&!(box.scrollHeight>box.clientHeight+1&&/auto|scroll/.test(getComputedStyle(box).overflowY)))box=box.parentElement;
    const place=()=>{for(;;){const list=peers(row),i=list.indexOf(row),before=list[i-1],after=list[i+1];
      if(before&&y<middle(before))row.after(before);else if(after&&y>middle(after))row.before(after);else return}};
    box=box||document.scrollingElement;
    const edge=setInterval(()=>{const r=box===document.scrollingElement?{top:0,bottom:innerHeight}:box.getBoundingClientRect(),low=phone()?110:40,by=y<r.top+40?-12:y>r.bottom-low?12:0;if(by){box.scrollTop+=by;place()}},30);
    const drag=e=>{y=e.clientY;place()};
    const drop=()=>{clearInterval(edge);removeEventListener('pointermove',drag);removeEventListener('pointerup',drop);removeEventListener('pointercancel',drop);
      row.classList.remove('dragging');const to=peers(row).indexOf(row);if(to!==from)move(from,to)};
    row.classList.add('dragging');
    addEventListener('pointermove',drag);addEventListener('pointerup',drop);addEventListener('pointercancel',drop);
  };
  b.onkeydown=e=>{
    const row=b.closest('[data-sort]'),list=peers(row),i=list.indexOf(row),to=i+(e.key==='ArrowUp'?-1:e.key==='ArrowDown'?1:0);
    if(to===i||to<0||to>=list.length)return;
    e.preventDefault();
    Promise.resolve(move(i,to)).then(()=>document.querySelector(`[aria-label="Move ${CSS.escape(name)}"]`)?.focus());
  };
  return b;
}
const sortable=(group,node)=>{node.dataset.sort=group;return node};
function discoverChoices(draw){
  const list=discoverList();
  const save=next=>{P.discover=next;pref();render();draw()};
  const where=el('select',{className:'pop',ariaLabel:'Chart country'},COUNTRIES.filter(c=>!list.includes('chart:'+c[0])).map(([c,n])=>el('option',{value:c,textContent:n,selected:c===homeCountry()})));
  return [
    list.map(id=>{
      const n=sectionName(id);
      return sortable('discover',el('div',{className:'editrow'},grip(n,(from,to)=>save(moved(list,from,to))),el('span',{textContent:n}),ib('trash','Remove '+n,()=>save(list.filter(x=>x!==id)))));
    }),
    el('p',{className:'dim',textContent:'Add a top chart'}),el('div',{className:'editrow'},where,btn('Add chart',()=>{if(where.value)save([...list,'chart:'+where.value])})),
    Object.keys(SECTIONS).some(id=>!list.includes(id))?el('p',{className:'dim',textContent:'Add a section'}):null,
    Object.keys(SECTIONS).filter(id=>!list.includes(id)).map(id=>item(SECTIONS[id],()=>save([...list,id]),'Add')),
    P.discover?btn('Reset to usual',()=>{delete P.discover;pref();render();draw()}):null];
}
const editDiscover=()=>editor('discover','Edit Discover',discoverChoices);
