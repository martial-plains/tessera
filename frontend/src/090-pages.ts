/* ---------- Pages ---------- */
function songRow(s,list,opts={}){
  const v=pick(s),playing=cur?.kind==='song'&&cur.id===s.id;
  const lead=opts.number?el('span',{className:'tno'},el('span',{className:'n',textContent:playing?'':(s.track_number>0?String(s.track_number):'–')}),playing?eqBars():playGlyph()):art(s.album||s.title,s.id);
  if(playing&&!opts.number)lead.append(eqBars('onart'));
  return el('div',{className:'row'+(playing?' playing':'')+(opts.number?' numbered':'')},lead,
    el('button',{type:'button',className:'grow',onclick:()=>opts.queue?play(s):play(s,list)},el('div',{className:'name',textContent:s.title}),
      el('div',{className:'sub',textContent:[s.artist,s.album,v?v.format:'unavailable'].filter(Boolean).join(', ')+(s.disliked?' (disliked)':'')})),
    el('small',{textContent:time(s.duration)}),
    opts.queue?null:favButton(s),
    opts.queue?null:ib('more','More options for '+s.title,()=>songMenu(s,opts.extra)));
}
function playGlyph(){const i=icon('play');i.classList.add('pl');return i}
function eqBars(extra=''){return el('span',{className:'eqbars '+extra,ariaHidden:'true'},el('i'),el('i'),el('i'))}
let popFav=null;
function favButton(s){
  const b=ib('heart','Favourite',()=>{if(!s.favourite){popFav=s.id;setTimeout(()=>{popFav=null},700)}act('favourite',{id:s.id,value:!s.favourite})},!!s.favourite,!!s.favourite);
  if(popFav===s.id&&s.favourite)b.classList.add('popfav');
  return b;
}
const morphSeen={};
function morphPlay(key,btn,paused){const was=morphSeen[key];morphSeen[key]=paused;if(was!==undefined&&was!==paused)btn.classList.add('morph');return btn}
const seen=new Map();
function endless(name,items,make,props={}){
  const key=[name,page,arg,libView,term].join('|'),box=el('div',props),end=el('div',{className:'end',style:'height:1px'});
  let n=0;
  const add=upTo=>{box.append(...items.slice(n,upTo).map(make));n=Math.min(upTo,items.length);seen.set(key,n)};
  add(Math.max(100,seen.get(key)||0));
  if(n>=items.length)return box;
  const watch=new IntersectionObserver(found=>{
    if(!found.some(f=>f.isIntersecting))return;
    watch.disconnect();add(n+100);
    if(n<items.length)watch.observe(end);else end.remove();  // observing again fills a tall screen
  });
  watch.observe(end);
  return el('div',{},box,end);
}
function songList(songs,empty='Nothing here yet.'){
  if(!songs.length)return el('p',{className:'dim',textContent:empty});
  return endless('songs',songs,s=>songRow(s,songs));
}
const normText=s=>String(s||'').toLowerCase().normalize('NFD').replace(/\p{Diacritic}/gu,'').trim();
function editDist(a,b,max){
  if(a===b) return 0; const la=a.length,lb=b.length; if(Math.abs(la-lb)>max) return max+1;
  if(la>lb){const t=a;a=b;b=t;} const la2=a.length,lb2=b.length;
  let prev=Array.from({length:la2+1},(_,i)=>i);
  for(let j=1;j<=lb2;j++){
    let cur=[j],best=j;
    for(let i=1;i<=la2;i++){
      const cost=a[i-1]===b[j-1]?0:1;
      const v=Math.min(prev[i]+1,cur[i-1]+1,prev[i-1]+cost);
      cur[i]=v; if(v<best) best=v;
    }
    if(best>max) return max+1;
    prev=cur;
  }
  return prev[la2];
}
function scoreTerm(q,...fields){
  q=normText(q); if(!q) return 1;
  const words=q.split(/\s+/).filter(Boolean);
  const hay=fields.map(normText);
  let score=0;
  for(const [i,f] of hay.entries()){
    if(!f) continue;
    const w=i===0?4:i===1?2:1;
    if(f===q) score+=120*w;
    else if(f.startsWith(q)) score+=70*w;
    else{
      const idx=f.indexOf(q);
      if(idx>=0) score+=(idx===0?50:20)*w;
    }
  }
  let covered=0;
  for(const qw of words){
    let best=0;
    for(const [i,f] of hay.entries()){
      if(!f) continue;
      const wt=i===0?4:i===1?2:1;
      if(f===qw) best=Math.max(best,40*wt);
      else if(f.startsWith(qw)) best=Math.max(best,24*wt);
      else if(f.includes(' '+qw)) best=Math.max(best,18*wt);
      else if(f.includes(qw)) best=Math.max(best,10*wt);
      else if(qw.length>=3){
        const tol=qw.length<=4?1:2;
        for(const fw of f.split(/[^a-z0-9]+/).filter(Boolean)){
          if(Math.abs(fw.length-qw.length)>tol) continue;
          const d=editDist(qw,fw,tol);
          if(d<=tol) best=Math.max(best,(d===1?8:5)*wt);
        }
      }
    }
    if(best>0){covered++; score+=best;}
  }
  if(words.length>1 && covered===words.length) score+=40;
  if(words.length>1 && covered!==words.length) return 0;
  return score;
}
const matchesTerm=(...t)=>scoreTerm(term,...t)>0;
const genres=s=>(s.genre||'Unknown').split(/[;\/,]/).map(g=>g.trim()).filter(Boolean);
const chips=(all,chosen,fn)=>el('div',{className:'bar'},all.map(x=>btn(x,()=>fn(x),x===chosen?'on':'')));
function playButtons(songs){
  if(!songs.length)return null;
  return el('div',{className:'bar'},...playActions(songs),btn('Download',()=>downloadMany(songs)));
}
function cards(songs,key,pageName){
  const map=new Map();for(const s of songs){const k=s[key]||'';if(k&&!map.has(k))map.set(k,s)}
  return endless('grid',[...map].sort((a,b)=>a[0].localeCompare(b[0])),(([name,s])=>
    el('button',{type:'button',className:'card',onclick:()=>go(pageName,name)},art(name,s.id),el('div',{className:'name',textContent:name}),el('div',{className:'sub',textContent:key==='album'?s.artist:''}))),{className:'grid'});
}
let libView='Songs';
function musicPage(title,songs,empty){
  const mine=title==='Library',view=!mine&&libView==='Favourites'?'Songs':libView;
  return [el('h1',{textContent:title}),chips(['Songs','Albums','Artists',...(mine?['Favourites']:[]),'Recently added','Recently played'],view,x=>{libView=x;render()}),
    view==='Albums'?cards(songs,'album','album'):view==='Artists'?cards(songs,'artist','artist'):
    (x=>[playButtons(x),songList(x,view==='Recently played'?'Nothing played yet.':empty)])(
      view==='Favourites'?songs.filter(s=>s.favourite):
      view==='Recently added'?[...songs].sort((a,b)=>(b.added||0)-(a.added||0)):
      view==='Recently played'?songs.filter(s=>s.last_played).sort((a,b)=>b.last_played-a.last_played):songs)];
}
async function realStation(st){
  if(!st.tunein)return st;
  const d=await api('tunein_stream',{url:st.url});return d&&{name:st.name,detail:st.detail,url:d.url};
}
const AMBIENT=[['white','White noise'],['brown','Brown noise'],['rain','Rain'],['waves','Ocean waves']].map(([k,name])=>({name,url:'/ambient/'+k+'.wav',detail:'Ambient sound'}));
function stationCard(st,mine){
  const go=async()=>{const x=await realStation(st);if(x)playStation(x)};
  const picture=art(st.name);
  if(st.logo?.startsWith('https://'))picture.append(el('img',{src:st.logo,alt:'',loading:'lazy',referrerPolicy:'no-referrer',className:'logo',onerror(){this.remove()}}));
  const saved=S.stations.some(x=>x.url===st.url);
  return el('div',{className:'station'+(cur?.kind==='radio'&&cur.station.url===st.url?' on':'')},
    el('button',{type:'button',className:'card',onclick:go,ariaLabel:'Play '+st.name},picture,el('div',{className:'name',textContent:st.name}),el('div',{className:'sub',textContent:st.detail||''})),
    mine?ib('trash','Remove '+st.name,()=>act('remove_station',{url:st.url})):
      st.url.startsWith('/ambient/')||!may('stations')?null:saved?el('small',{className:'dim',textContent:'Saved'}):ib('plus','Save '+st.name,async()=>{const x=await realStation(st);if(x)act('save_station',{...x,logo:st.logo||''})}));
}
const stationGrid=(list,mine,name='grid')=>list.length?endless('stations'+name,list,s=>stationCard(s,mine),{className:'grid stations'}):null;
let onAir={country:null,tag:null,all:false};
const browsed=new Map();
const RADIO_TAGS=['pop','soca','reggae','dancehall','calypso','hip hop','r&b','jazz','gospel','rock','news','talk','classical','dance','country','oldies'];
const flag=code=>String.fromCodePoint(...[...code.toUpperCase()].map(c=>127397+c.charCodeAt(0)));
function browseRadio(){
  const home=homeCountry(),first=[...new Set([home,'tt','jm','bb','gy','us','gb','ca','ng','in','br','fr'])];
  const codes=onAir.all?[...first,...COUNTRIES.map(c=>c[0]).filter(c=>!first.includes(c))]:first.slice(0,8);
  const choose=(what,value)=>{onAir[what]=onAir[what]===value?null:value;render();requestAnimationFrame(()=>$('#onair')?.scrollIntoView({behavior:'smooth'}))};
  const box=(cls,key,on,inner,fn)=>{const h=hue(key),b=el('button',{type:'button',className:'tile '+cls+(on?' on':''),onclick:fn},inner);
    b.style.background=`linear-gradient(140deg,hsl(${h} 52% 40%),hsl(${(h+45)%360} 55% 28%))`;b.setAttribute('aria-pressed',!!on);return b};
  const {country:c,tag:t}=onAir,key=(c||'')+'|'+(t||'');
  let results=null;
  if(c||t){
    if(!browsed.has(key)){
      browsed.set(key,null);
      api('radio_search',{name:'',country:c||'',tag:t||''}).then(d=>{browsed.set(key,d?d.stations:false);if(page==='radio')render()});
    }
    const list=browsed.get(key),title=(t?cap(t)+' stations':'Stations')+(c?' in '+countryName(c):'');
    results=[el('h2',{id:'onair',textContent:title}),list?(list.length?stationGrid(list,false,key):el('p',{className:'dim',textContent:'No stations found.'})):
      el('p',{className:'dim',textContent:list===null?'Finding stations…':'Could not reach the station directory.'}),list===false?btn('Try again',()=>{browsed.delete(key);render()}):null];
  }
  return [heading('Browse by country',onAir.all?'Show fewer':'All countries',()=>{onAir.all=!onAir.all;render()}),
    el('div',{className:'tiles'},codes.map(x=>box('place',x,c===x,[el('span',{className:'flag',textContent:flag(x),ariaHidden:'true'}),el('b',{textContent:countryName(x)})],()=>choose('country',x)))),
    heading('Browse by genre'),el('div',{className:'tiles'},RADIO_TAGS.map(x=>box('place',x,t===x,el('b',{textContent:cap(x)}),()=>choose('tag',x)))),
    results];
}
function cover(name,image){
  const box=art(name);
  if(image&&(image.startsWith('https://')||(location.protocol==='http:'&&image.startsWith('http://'))))box.append(el('img',{src:image,alt:'',loading:'lazy',referrerPolicy:'no-referrer',onerror(){this.remove()}}));
  return box;
}
const feedOf=e=>pods.feeds.find(f=>f.url===e.feed);
const epInfo=new Map();
function ensureInfo(e){
  if(!e?.id)return null;
  if(!epInfo.has(e.id))epInfo.set(e.id,api('episode_info/'+e.id).catch(()=>null));
  return epInfo.get(e.id);
}
const chapterAt=(list,t)=>{let at=null;for(const c of list||[]){if(c.t<=t+.3)at=c;else break}return at};
const stamp=n=>{n=Math.max(0,Math.floor(n));const h=Math.floor(n/3600),m=Math.floor(n%3600/60),s=n%60;return (h?h+':'+String(m).padStart(2,'0'):m)+':'+String(s).padStart(2,'0')};
function notesNode(text,seek){
  const re=/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)|(https?:\/\/[^\s)]*[^\s).,;!?])|\b(?:(\d{1,2}):)?(\d{1,2}):(\d{2})\b/g;
  return el('div',{className:'notes'},...text.split(/\n{2,}/).map(par=>el('p',{},...par.split('\n').flatMap((ln,li)=>{
    const out=li?[el('br')]:[];let last=0,m;re.lastIndex=0;
    while((m=re.exec(ln))){
      out.push(ln.slice(last,m.index));
      if(m[1]||m[3])out.push(el('a',{href:m[2]||m[3],textContent:m[1]||m[3],target:'_blank',rel:'noopener noreferrer'}));
      else{const secs=(+(m[4]||0))*3600+(+m[5])*60+(+m[6]);out.push(el('button',{type:'button',className:'ts',textContent:m[0],onclick:()=>seek(secs)}))}
      last=re.lastIndex;
    }
    out.push(ln.slice(last));return out;
  }))));
}
const chapterRow=(c,on,fn)=>{const b=el('button',{type:'button',className:'chap'+(on?' on':''),onclick:fn},el('span',{className:'at',textContent:stamp(c.t)}),el('span',{className:'name',textContent:c.title}),on?icon('play'):null);if(on)b.setAttribute('aria-current','true');return b};
function chapterSheet(){
  const list=cur?.info?.chapters;if(!list?.length)return;
  const now=chapterAt(list,playhead());
  sheet('Chapters',el('div',{className:'chapters'},...list.map(c=>chapterRow(c,c===now,()=>{shut();seekTo(c.t);M.play?.()}))));
}
function episodeSheet(e,show){
  const f=feedOf(e),here=()=>cur?.kind==='episode'&&e.id&&cur.episode?.id===e.id;
  const body=el('div',{className:'epsheet'});
  const seek=t=>{if(here()){shut();seekTo(t);M.play?.()}else{shut();playEpisode({...e,position:t},show)}};
  const draw=info=>{
    const d={...e,...(info||{})},list=info?.chapters||[];
    const where=d.season&&d.number?'Season '+d.season+', episode '+d.number:d.number?'Episode '+d.number:d.season?'Season '+d.season:'';
    const tag=[where,d.kind==='bonus'?'Bonus':d.kind==='trailer'?'Trailer':'',day(e.date)].filter(Boolean).join(', ');
    const chips=[e.seconds?episodeState(e):'',e.video?'Video':'',e.transcript?'Transcript':'',d.explicit?'Explicit':''].filter(Boolean);
    const notes=(info?.notes||e.notes||e.about||'').trim();
    const now=here()?chapterAt(list,playhead()):null;
    body.replaceChildren(...[
      el('div',{className:'eptop'},cover(show,e.image||f?.image),el('div',{},el('small',{className:'dim',textContent:show}),el('b',{textContent:e.title}),tag?el('small',{className:'dim',textContent:tag}):null)),
      chips.length?el('div',{className:'chips'},...chips.map(c=>el('span',{className:'chip',textContent:c}))):null,
      btn(here()?'Resume':e.position>30?'Resume':'Play episode',()=>{shut();if(here())M.play?.();else playEpisode(e,show)}),
      list.length?[el('h3',{textContent:'Chapters'+(info.chapters_from==='notes'?', from the show notes':'')}),el('div',{className:'chapters'},...list.map(c=>chapterRow(c,c===now,()=>seek(c.t))))]:null,
      notes?[el('h3',{textContent:'Show notes'}),notesNode(notes,seek)]:null,
      d.people?.length?[el('h3',{textContent:'People'}),el('div',{className:'chips people'},...d.people.map(p=>el('span',{className:'chip',textContent:p.name+(p.role?', '+p.role:'')})))]:null].flat(Infinity).filter(Boolean));
  };
  draw(null);
  sheet('Episode',body);
  ensureInfo(e)?.then(info=>{if(info&&body.isConnected)draw(info)});
}
const length=n=>n>=3600?Math.floor(n/3600)+' hr '+Math.floor(n%3600/60)+' min':n>=60?Math.round(n/60)+' min':'';
const day=text=>{const d=new Date(text);return isNaN(d)?text.slice(0,16):d.toLocaleDateString(undefined,{day:'numeric',month:'short',year:d.getFullYear()===new Date().getFullYear()?undefined:'numeric'})};
function episodeState(e){
  if(e.played)return 'Played';
  if(e.position>30)return e.seconds>e.position?Math.max(1,Math.round((e.seconds-e.position)/60))+' min left':'Resume at '+Math.floor(e.position/60)+' min';
  return length(e.seconds);
}
function episodeRow(e,show,full){
  const f=feedOf(e),done=e.seconds?Math.min(1,e.position/e.seconds):0;
  const mark=()=>{e.played=e.played?0:1;e.position=0;api('episode',{id:e.id,position:0,played:!!e.played});render()};
  const bar=!e.played&&done>0?el('span',{className:'sofar'},el('i',{style:'width:'+done*100+'%'})):null;
  return el('div',{className:'episode'+(e.played?' heard':'')},cover(show,e.image||f?.image),
    el('button',{type:'button',className:'grow',onclick:()=>playEpisode(e,show)},
      el('small',{className:'dim',textContent:[full?'':show,day(e.date),e.season&&e.number?'S'+e.season+' E'+e.number:e.number?'Episode '+e.number:'',e.kind==='bonus'?'Bonus':e.kind==='trailer'?'Trailer':'',e.video?'Video':'',e.transcript?'Transcript':'',e.explicit?'Explicit':''].filter(Boolean).join(', ')}),
      el('div',{className:'name',textContent:e.title}),full&&e.about?el('div',{className:'about2 dim',textContent:e.about}):null,
      el('small',{className:'dim',textContent:episodeState(e)}),bar),
    ib('info','Episode details: '+e.title,()=>episodeSheet(e,show)),
    e.id?ib('check',e.played?'Mark as not played: '+e.title:'Mark as played: '+e.title,mark,!!e.played):null);
}
function episodeCard(e){
  const f=feedOf(e),show=f?.title||'';
  return el('button',{type:'button',className:'resume',onclick:()=>playEpisode(e,show),ariaLabel:'Play '+e.title},cover(show,e.image||f?.image),
    el('span',{},el('small',{textContent:show}),el('b',{textContent:e.title}),el('small',{textContent:[e.video?'Video':'',episodeState(e)].filter(Boolean).join(', ')})));
}
function showCard(x){
  const have=pods.feeds.some(f=>f.url===x.url);
  return el('div',{className:'station'},
    el('button',{type:'button',className:'card',ariaLabel:'Preview '+x.name,onclick:()=>openPodcast(x)},cover(x.name,x.image),el('div',{className:'name',textContent:x.name}),el('div',{className:'sub',textContent:x.by||''})),
    have?el('small',{className:'dim',textContent:'In your Library'}):may('podcasts')?btn('Add to Library',()=>subscribe(x)):el('small',{className:'dim',textContent:'Adding podcasts is disabled'}));
}
let podcastPreview={url:'',info:null,data:null,loading:false,error:'',request:0};
function openPodcast(x){podcastPreview={url:'',info:x,data:null,loading:false,error:'',request:podcastPreview.request+1};go('feed',x.url)}
function loadPodcastPreview(url){
  if(podcastPreview.url===url&&(podcastPreview.loading||podcastPreview.data||podcastPreview.error))return;
  const request=podcastPreview.request+1;
  podcastPreview={...podcastPreview,url,loading:true,error:'',request};
  api('podcast_preview',{url}).then(data=>{
    if(request!==podcastPreview.request)return;
    podcastPreview={...podcastPreview,data,loading:false,error:data?'':'Could not load this podcast preview.'};
    if(page==='feed'&&arg===url)render();
  });
}
async function subscribe(x){
  if(await act('add_feed',{url:x.url})){
    if(page==='feed'&&arg===x.url){podcastPreview={...podcastPreview,subscribed:true};render()}
    toast('Added '+x.name+' to your Library');watchPods();
  }
}
const TOPICS=['News','Comedy','True crime','Society','Business','Sports','Music','Technology','Health','History','Education','Kids'];
let browse={country:null,topic:null},reread=false;
const tops=new Map(),topics=new Map();
let podcastSearch={term:'',results:null,error:'',busy:false,request:0};
function fetched(map,key,action,body){
  if(!map.has(key)){map.set(key,null);api(action,body).then(d=>{map.set(key,d?d.shows:false);if(page==='podcasts')render()})}
  return map.get(key);
}
function showGrid(list,name,map,key){
  if(!list)return [el('p',{className:'dim',textContent:list===null?'Loading…':'Could not load that.'}),list===false?btn('Try again',()=>{map.delete(key);render()}):null];
  return list.length?endless('shows'+name,list,showCard,{className:'grid stations'}):el('p',{className:'dim',textContent:'No shows found.'});
}
function findShows(){
  const searchEnabled=has('iTunes podcast search')&&may('podcasts');
  const country=browse.country||homeCountry(),q=field('Search for a podcast');
  q.value=podcastSearch.term;
  const where=el('select',{className:'pop',ariaLabel:'Top shows country',onchange(){browse.country=this.value;render()}},COUNTRIES.map(([c,n])=>el('option',{value:c,textContent:n,selected:c===country})));
  const pickTopic=t=>{browse.topic=browse.topic===t?null:t;render();requestAnimationFrame(()=>$('#topic')?.scrollIntoView({behavior:'smooth'}))};
  const t=browse.topic,top=searchEnabled?fetched(tops,country,'top_podcasts',{country}):false;
  const submit=async e=>{
    e.preventDefault();
    const term=q.value.trim();
    if(!term){podcastSearch={...podcastSearch,term:'',results:null,error:'Enter a show name, topic, or host to search.'};render();return}
    if(!searchEnabled)return;
    const request=podcastSearch.request+1;
    podcastSearch={term,results:null,error:'',busy:true,request};
    render();
    const d=await api('podcast_search',{term});
    if(request!==podcastSearch.request)return;
    podcastSearch={term,results:d?.shows||[],error:d?'' : 'Search failed. See the error message above and try again.',busy:false,request};
    if(page==='podcasts')render();
  };
  const feedback=podcastSearch.busy?el('p',{className:'dim',role:'status',textContent:'Searching podcasts…'}):
    podcastSearch.error?el('p',{className:'dim',role:'status',textContent:podcastSearch.error}):
    podcastSearch.results?podcastSearch.results.length
      ?el('div',{},el('h3',{textContent:`Results for “${podcastSearch.term}”`}),showGrid(podcastSearch.results,'search'))
      :el('p',{className:'dim',role:'status',textContent:`No shows found for “${podcastSearch.term}”. Try a different search.`}):null;
  return [el('h2',{textContent:'Find a show'}),
    el('form',{className:'bar',onsubmit:submit},q,worded(el('button',{className:'btn',textContent:podcastSearch.busy?'Searching…':'Search',disabled:!searchEnabled||podcastSearch.busy}),'Search')),
    !has('iTunes podcast search')?el('p',{className:'dim',textContent:'Add the iTunes podcast search provider in Settings > Metadata to search for shows.'}):
      !may('podcasts')?el('p',{className:'dim',textContent:'Podcast search is disabled by the server admin.'}):null,
    feedback,
    searchEnabled?el('p',{className:'dim',textContent:'Search by show name, topic, or host.'}):null,
    searchEnabled?el('div',{className:'shead'},el('h2',{textContent:'Top shows'}),where):null,
    searchEnabled?(top?.length?shelfRow('top'+country,top.map(showCard)):showGrid(top,'top',tops,country)):null,
    searchEnabled?heading('Browse by topic'):null,searchEnabled?el('div',{className:'tiles'},TOPICS.map(x=>{
      const h=hue(x),b=el('button',{type:'button',className:'tile place'+(t===x?' on':''),onclick:()=>pickTopic(x)},el('b',{textContent:x}));
      b.style.background=`linear-gradient(140deg,hsl(${h} 52% 40%),hsl(${(h+45)%360} 55% 28%))`;b.setAttribute('aria-pressed',t===x);return b})):null,
    t&&searchEnabled?[el('h2',{id:'topic',textContent:t+' shows'}),showGrid(fetched(topics,t,'podcast_search',{term:t}),t,topics,t)]:null];
}
function podcastsPage(){
  const link=field('Podcast RSS feed link');
  if(!reread&&pods.feeds.some(f=>f.image===null)){reread=true;api('refresh_feeds',{}).then(()=>watchPods())}
  const started=pods.episodes.filter(e=>!e.played&&e.position>30).slice(0,12),videos=pods.episodes.filter(e=>e.video).slice(0,12),latest=pods.episodes.slice(0,15);
  const waiting=url=>pods.episodes.filter(e=>e.feed===url&&!e.played).length;
  return [el('div',{className:'podcasts-page'},el('div',{className:'dhead'},el('h1',{textContent:'Podcasts'}),btn('Refresh all',async()=>{await act('refresh_feeds');watchPods()})),
    started.length?[heading('Continue listening'),shelfRow('started',started.map(episodeCard),'features')]:null,
    pods.feeds.length?[heading('Your shows'),shelfRow('mine',pods.feeds.map(f=>el('button',{type:'button',className:'card',onclick:()=>go('feed',f.url)},cover(f.title||f.url,f.image),
      el('div',{className:'name',textContent:f.title||f.url}),el('div',{className:'sub',textContent:plural(waiting(f.url),'unplayed episode')}))))]
      :el('p',{className:'dim',textContent:pods.running?'Updating…':'Subscribe to a show to see its episodes here.'}),
    videos.length?[heading('Video podcasts'),shelfRow('videos',videos.map(episodeCard),'features')]:null,
    latest.length?[heading('Latest episodes'),latest.map(e=>episodeRow(e,feedOf(e)?.title||''))]:null,
    findShows(),
    may('podcasts')?[el('h2',{textContent:'Subscribe by link'}),el('form',{className:'bar',onsubmit:async e=>{e.preventDefault();if(await act('add_feed',{url:link.value}))watchPods()}},link,worded(el('button',{className:'btn',textContent:'Subscribe'}),'Subscribe'))]:null)];
}
let unplayedOnly=false;
function showPage(){
  const f=pods.feeds.find(f=>f.url===arg);
  if(!f){
    if(podcastPreview.url!==arg)loadPodcastPreview(arg);
    const show=podcastPreview.data?.show||podcastPreview.info||{},title=show.title||show.name||'Podcast preview';
    const episodes=podcastPreview.data?.episodes||[],added=podcastPreview.subscribed||pods.feeds.some(feed=>feed.url===arg);
    const latest=episodes.find(e=>!e.played)||episodes[0];
    return [hero({kind:'Podcast',title,sub:show.author||show.by||null,note:show.about?el('p',{className:'dim about2',textContent:show.about,onclick(){this.classList.toggle('about2')}}):null,picture:cover(title,show.image),
        actions:[latest?btn('Play latest',()=>playEpisode(latest,title),'main'):null,
          may('podcasts')?added?el('button',{type:'button',className:'btn',textContent:'Added to Library',disabled:true}):btn('Add to Library',()=>subscribe({url:arg,name:title})):null]}),
      heading('Episodes'),
      podcastPreview.loading?el('p',{className:'dim',role:'status',textContent:'Loading podcast preview…'}):null,
      podcastPreview.error?el('div',{},el('p',{className:'dim',role:'status',textContent:podcastPreview.error}),btn('Try again',()=>{podcastPreview.error='';loadPodcastPreview(arg)})):null,
      episodes.length?episodes.map(e=>episodeRow(e,title,true)):null,
      !podcastPreview.loading&&!podcastPreview.error&&!episodes.length?el('p',{className:'dim',textContent:'No playable episodes were found.'}):null];
  }
  const saved=pods.episodes.filter(e=>e.feed===f.url),all=saved.length?saved:podcastPreview.url===f.url?podcastPreview.data?.episodes||[]:[],list=unplayedOnly?all.filter(e=>!e.played):all,next=all.find(e=>!e.played&&e.position>30)||all.find(e=>!e.played)||all[0];
  return [hero({kind:'Podcast',title:f.title,sub:f.author||null,note:f.about?el('p',{className:'dim about2',textContent:f.about,onclick(){this.classList.toggle('about2')}}):null,picture:cover(f.title,f.image),
      actions:[next?btn(next.position>30&&!next.played?'Resume':'Play latest',()=>playEpisode(next,f.title),'main'):null,
        moreButton(f.title,[pinEntry('show',f.url),['Unsubscribe',async()=>{if(confirm('Unsubscribe from '+f.title+'?')){page='podcasts';await act('remove_feed',{url:f.url});watchPods()}}]])]}),
    chips(['All episodes','Unplayed'],unplayedOnly?'Unplayed':'All episodes',x=>{unplayedOnly=x==='Unplayed';render()}),
    list.length?endless('episodes',list,e=>episodeRow(e,f.title,true)):el('p',{className:'dim',textContent:'Nothing left to play.'})];
}
async function searchRadio(q){toast('Searching…',true);const d=await api('radio_search',q);if(!d)return;toast(d.stations.length?'':'No stations found.');found.radio=d.stations;render()}
const bios={};
function aboutArtist(name){
  const box=el('div',{className:'about'}),photo=el('img',{alt:'',src:'/artistart/'+encodeURIComponent(name),onerror(){this.remove()}}),text=el('p',{className:'dim'});
  const fill=d=>{if(d?.bio)text.replaceChildren(d.bio+' ',el('small',{textContent:'From '+d.source}))};
  box.append(photo,text);
  if(bios[name])fill(bios[name]);else if(['Wikipedia','TheAudioDB','Last.fm'].some(has))api('artist/'+encodeURIComponent(name)).then(d=>{if(d){bios[name]=d;fill(d)}});
  return box;
}
function playlistArt(l){
  const albums=new Map();
  for(const e of l.entries){
    const s=byId.get(e.recording_id);
    if(s){if(!albums.has(s.album||s.title))albums.set(s.album||s.title,s.id);continue}
    let r=null;try{r=e.remote?JSON.parse(e.remote):null}catch{}
    if(r&&!albums.has(r.album||r.title))albums.set(r.album||r.title,undefined);
  }
  if(albums.size<2)return albums.size?art(l.name,[...albums.values()][0]):art(l.name);
  return el('div',{className:'mosaic'},[...albums].slice(0,4).map(([k,id])=>art(k,id)));
}
