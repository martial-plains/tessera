/* ---------- Recap, Musical DNA, decades, release calendar, Daily Mixes ---------- */
Object.assign(ICON,{
  recap:'<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',
  world:'<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
  dna:'<path d="M7 4c0 4 10 4 10 8s-10 4-10 8M17 4c0 4-10 4-10 8s10 4 10 8M8.500 7.500h7M8.500 16.500h7"/>',
  decades:'<path d="M4 6h6M4 12h11M4 18h16"/>',
  calendar:'<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M4 10h16M9 3v4M15 3v4"/>',
  mixes:'<path d="M3 7h4l10 10h4M3 17h4l3-3M14 10l3-3h4M18 4l3 3-3 3M18 14l3 3-3 3"/>',
  review:'<path d="M8.500 12.500l2.500 2.500 4.500-5"/><rect x="3" y="3" width="18" height="18" rx="4"/>',
  share:'<path d="M12 3v12M8 7l4-4 4 4M5 13v6h14v-6"/>'
});
const HUB=[['recap','Year in review'],['dna','Musical DNA'],['decades','Decades'],['calendar','Release calendar']];
const hubLinks=here=>el('nav',{className:'hub',ariaLabel:'Listening insights'},[['insights','Insights'],...HUB].map(([p,t])=>btn(t,()=>go(p),p===here?'on':'')));
const MONTHS=['January','February','March','April','May','June','July','August','September','October','November','December'];
const hourName=h=>h==null?'':(h%12||12)+(h<12?' am':' pm');
const meterBar=(value,label)=>el('span',{className:'dmeter',role:'img',ariaLabel:label},el('i',{style:'width:'+Math.max(2,Math.min(100,value))+'%'}));

let recapView={period:'year',year:new Date().getFullYear(),n:Math.floor(new Date().getMonth()/3)+1},recapData=null,recapBusy=false;
async function loadRecap(){
  recapBusy=true;const d=await api('recap',recapView);recapBusy=false;
  if(d){recapData=d;if(page==='recap')render()}
}
function recapChoose(change){recapView={...recapView,...change};recapData=null;render();loadRecap()}
function recapImage(d){
  const W=1080,H=1350,c=document.createElement('canvas');c.width=W;c.height=H;const x=c.getContext('2d');
  const hu=hue(d.label),face='system-ui,-apple-system,Segoe UI,Roboto,sans-serif';
  const g=x.createLinearGradient(0,0,W,H);g.addColorStop(0,`hsl(${hu} 52% 34%)`);g.addColorStop(1,`hsl(${(hu+50)%360} 55% 16%)`);
  x.fillStyle=g;x.fillRect(0,0,W,H);
  x.fillStyle='rgba(255,255,255,.08)';x.beginPath();x.arc(W-120,160,300,0,7);x.fill();
  const t=(s,px,py,size,w,a=1,max=W-px-80)=>{x.font=`${w} ${size}px ${face}`;x.fillStyle=`rgba(255,255,255,${a})`;let s2=String(s);while(x.measureText(s2).width>max&&s2.length>2)s2=s2.slice(0,-2);if(s2!==String(s))s2+='…';x.fillText(s2,px,py)};
  t('Tessera',80,120,40,600,.8);t(d.label,80,190,64,700);
  t(number(d.minutes),80,400,190,700);t('minutes listened',84,460,44,500,.8);
  t(`${number(d.plays)} plays · ${number(d.songs)} songs · ${number(d.artists)} artists`,80,530,34,500,.75);
  const col=(title,rows,px,py)=>{t(title,px,py,32,600,.7);rows.slice(0,5).forEach((r,i)=>{t((i+1)+'  '+r[0],px,py+62+i*74,40,600,1,440);if(r[1])t(r[1],px+52,py+96+i*74,26,500,.65,400)})};
  col('Top artists',d.top_artists.map(a=>[a.name,plural(a.plays,'play')]),80,660);
  col('Top songs',d.top_songs.map(s=>[s.title,s.artist]),580,660);
  if(d.top_genres.length)t('Mostly '+d.top_genres.slice(0,3).map(g=>g.name).join(', '),80,1160,38,600,.9,W-160);
  if(d.streak>1)t(`Longest streak: ${d.streak} days`,80,1225,32,500,.7);
  return c;
}
function shareRecap(d){
  const c=recapImage(d);
  c.toBlob(blob=>{
    if(!blob){toast('Could not make the image');return}
    const file=new File([blob],'tessera-'+d.label.replace(/\W+/g,'-').toLowerCase()+'.png',{type:'image/png'}),url=URL.createObjectURL(blob);
    c.className='recapimg';c.setAttribute('aria-label','Your recap as an image');
    const save=()=>{const a=el('a',{href:url,download:file.name});document.body.append(a);a.click();a.remove()};
    sheet('Share your recap',c,el('div',{className:'bar'},
      navigator.canShare?.({files:[file]})?btn('Share',()=>navigator.share({files:[file],title:'My Tessera recap'}).catch(()=>{}),'main'):null,
      btn('Save image',save,navigator.canShare?.({files:[file]})?'':'main')));
  },'image/png');
}
function recapPage(){
  const head=()=>[pageHead('recap','Year in review','What you listened to, by month, quarter or year.',recapData?.plays?[btn('Story',()=>openStory(recapData),'main'),btn('Share card',()=>shareRecap(recapData))]:null),hubLinks('recap')];
  if(!recapData){if(!recapBusy)loadRecap();return [head(),loadingTiles('Adding up your plays…')]}
  const d=recapData,now=new Date().getFullYear(),years=[...new Set([...(d.years||[]),now,recapView.year])].sort((a,b)=>b-a);
  const sel=(label,value,opts,fn)=>{const s=el('select',{className:'field recapsel',onchange(){fn(this.value)}},opts.map(([v,t])=>el('option',{value:String(v),textContent:t,selected:String(v)===String(value)})));s.setAttribute('aria-label',label);return s};
  const controls=el('div',{className:'recapbar'},
    el('div',{className:'seg',role:'group','aria-label':'Period'},[['month','Month'],['quarter','Quarter'],['year','Year']].map(([p,t])=>btn(t,()=>recapChoose({period:p,n:p==='month'?new Date().getMonth()+1:Math.min(recapView.n,4)||1}),recapView.period===p?'on':''))),
    recapView.period==='month'?sel('Month',recapView.n,MONTHS.map((m,i)=>[i+1,m]),v=>recapChoose({n:+v})):null,
    recapView.period==='quarter'?sel('Quarter',recapView.n,[1,2,3,4].map(q=>[q,'Q'+q]),v=>recapChoose({n:+v})):null,
    sel('Year',recapView.year,years.map(y=>[y,y]),v=>recapChoose({year:+v})));
  if(!d.plays)return [head(),controls,emptyState('recap','Nothing to count for '+d.label,d.since?`Tessera has been recording your plays since ${d.since}. Pick a later period.`:'Tessera records each play from now on, so there is no history before this version. Play some music and come back.')];
  const best=Math.max(1,...d.months),showMonths=d.period!=='month';
  const first=(d.period==='year'?1:d.period==='quarter'?d.n*3-2:d.n)-1,count=d.period==='year'?12:d.period==='quarter'?3:1;
  const days=d.busiest_day?`You listen most on ${d.busiest_day}s${d.busiest_hour!=null?', around '+hourName(d.busiest_hour):''}.`:'';
  return [head(),controls,
    el('section',{className:'recaphero glass',style:`--rh:${hue(d.label)}`},el('small',{textContent:d.label}),el('b',{textContent:number(d.minutes)}),el('span',{textContent:'minutes listened'}),
      el('p',{textContent:plural(d.plays,'play')+' across '+plural(d.songs,'song')+' and '+plural(d.artists,'artist')+'.'})),
    statTiles([['Days listened',number(d.days),''],['Longest streak',plural(d.streak,'day'),''],['Top genre',d.top_genres[0]?.name||'—','']]),
    days?el('p',{className:'dim recapnote',textContent:days}):null,
    showMonths?gpanel('Minutes by month',el('div',{className:'mbars',role:'img',ariaLabel:'Minutes listened in each month'},
      Array.from({length:count},(_,i)=>el('div',{className:'mb'},el('i',{style:'height:'+Math.max(3,d.months[first+i]/best*100)+'%',title:MONTHS[first+i]+': '+number(d.months[first+i])+' min'}),el('small',{textContent:MONTHS[first+i].slice(0,3)}))))):null,
    el('div',{className:'twocol'},
      rankList('Top artists',d.top_artists.map(a=>({name:a.name,value:a.plays,text:plural(a.plays,'play')}))),
      rankList('Top songs',d.top_songs.map(s=>({name:s.title,sub:s.artist,value:s.plays,text:plural(s.plays,'play')})))),
    d.top_genres.length?rankList('Top genres',d.top_genres.map(g=>({name:g.name,value:g.plays,text:plural(g.plays,'play')}))):null,
    el('p',{className:'dim',textContent:'Recaps count plays recorded by Tessera'+(d.since?' since '+d.since:'')+'. Minutes use each song\'s full length.'})];
}

let dnaData=null,dnaBusy=false;
async function loadDna(){dnaBusy=true;const d=await api('dna');dnaBusy=false;if(d){dnaData=d;if(page==='dna')render()}}
function dnaPage(){
  const head=()=>[pageHead('dna','Musical DNA','What your listening says about you.',dnaData?.ready?btn('Share card',()=>shareCard('Share your Musical DNA',f=>dnaCard(dnaData,f),'dna')):null,btn('Refresh',()=>{dnaData=null;render();loadDna()})),hubLinks('dna')];
  if(!dnaData){if(!dnaBusy)loadDna();return [head(),loadingTiles('Reading your listening…')]}
  const d=dnaData;
  if(!d.ready)return [head(),emptyState('dna','Not enough listening yet',`Play at least five songs and your traits show up here. So far Tessera has counted ${plural(d.plays||0,'play')}.`)];
  const traits=d.traits.filter(t=>t.value!=null);
  const max=Math.max(1,...d.hours);
  return [head(),
    el('section',{className:'recaphero glass',style:`--rh:${hue(d.archetype)}`},el('small',{textContent:'You are a'}),el('strong',{className:'archetype',textContent:d.archetype}),el('p',{textContent:'Based on '+plural(d.plays,'play')+' of music you have heard.'})),
    gpanel('Your traits',el('ul',{className:'dnalist'},traits.map(t=>el('li',{},el('span',{className:'dnaname'},el('b',{textContent:t.name}),el('small',{className:'dim',textContent:t.note})),meterBar(t.value,t.name+' '+t.value+' out of 100'),el('span',{className:'dnaval',textContent:t.value})))),
      d.traits.some(t=>t.value==null)?el('p',{className:'dim',textContent:'Add mood tags to songs (chill, energetic…) and keep listening to see more traits.'}):null),
    d.genres.length?gpanel('Top genres',el('div',{className:'tags'},d.genres.map(g=>el('span',{className:'tag',textContent:g.name+' · '+g.share+'%'})))):null,
    d.decades.length?gpanel('Favourite eras',el('div',{className:'tags'},d.decades.map(g=>el('span',{className:'tag',textContent:g.name+' · '+plural(g.plays,'play')}))),
      d.average_year?el('p',{className:'dim',textContent:'Your average release year is '+d.average_year+'.'}):null):null,
    d.logged>=20?gpanel('When you listen',el('div',{className:'hours',role:'img',ariaLabel:'Plays by hour of the day'},d.hours.map((n,h)=>el('i',{style:'height:'+Math.max(4,n/max*100)+'%',title:hourName(h)+': '+plural(n,'play')}))),
      el('div',{className:'hourkey dim'},el('small',{textContent:'12 am'}),el('small',{textContent:'6 am'}),el('small',{textContent:'12 pm'}),el('small',{textContent:'6 pm'}))):null,
    el('p',{className:'dim',textContent:'Worked out on this server from your plays and tags. Nothing is guessed from the audio, and none of it leaves Tessera.'})];
}

let decadeData=null,decadeBusy=false,decadeScope='mine',decadePick=null,decadeIds=null;
async function loadDecades(){decadeBusy=true;const d=await api('decades');decadeBusy=false;if(d){decadeData=d;if(page==='decades')render()}}
async function pickDecade(d){
  if(decadePick===d){decadePick=null;render();return}
  decadePick=d;decadeIds=null;render();const r=await api('decade/'+d);if(decadePick===d&&r){decadeIds=r;render()}
}
function decadesPage(){
  const head=(...x)=>[pageHead('decades','Decade explorer','Your music by the decade it came out.',...x),hubLinks('decades')];
  if(!decadeData){if(!decadeBusy)loadDecades();return [head(),loadingTiles('Sorting by decade…')]}
  const key=decadeScope==='mine'?'mine':'n',rows=decadeData.decades.filter(r=>r[key]>0),max=Math.max(1,...rows.map(r=>r[key]));
  const scope=chips(['In my Library','Everything'],decadeScope==='mine'?'In my Library':'Everything',x=>{decadeScope=x==='Everything'?'all':'mine';render()});
  if(!rows.length)return [head(),scope,emptyState('decades',decadeScope==='mine'?'No dated songs in your Library':'No dated songs yet',decadeScope==='mine'?'Add songs to your Library, or switch to Everything.':'Songs show up here once their release dates are in the tags. The metadata editor can fill them in.')];
  const open=r=>{
    if(decadePick!==r.d)return null;
    const ids=decadeIds?(decadeScope==='mine'?decadeIds.mine:decadeIds.all):null;
    if(!ids)return el('p',{className:'dim',textContent:'Loading…'});
    const list=ids.map(i=>byId.get(i)).filter(Boolean);
    return el('div',{className:'decopen'},playButtons(list),songList(list.slice(0,300),'Nothing here yet.'),list.length>300?el('p',{className:'dim',textContent:'Showing the first 300 songs.'}):null);
  };
  return [head(btn('Share card',()=>shareCard('Share your decades',f=>decadesCard(rows,key,f),'decades'))),scope,statTiles([['Decades',String(rows.length),''],['Songs with a date',number(rows.reduce((n,r)=>n+r[key],0)),decadeData.unknown?number(decadeData.unknown)+' have no date':'']]),
    gpanel(null,el('ol',{className:'declist'},rows.map(r=>el('li',{},
      el('button',{type:'button',className:'decrow'+(decadePick===r.d?' on':''),'aria-expanded':String(decadePick===r.d),onclick:()=>pickDecade(r.d)},
        el('b',{textContent:r.d+'s'}),el('span',{className:'dtrack'},el('i',{style:'width:'+Math.max(3,r[key]/max*100)+'%'})),el('span',{className:'dim dcount',textContent:number(r[key])})),
      open(r)))))];
}

let calData=null,calBusy=false,calMonth=new Date(new Date().getFullYear(),new Date().getMonth(),1);
async function loadCalendar(refresh){
  if(calBusy)return;calBusy=true;if(page==='calendar')render();
  if(!refresh){const d=await api('calendar');if(d){calData=d;if(page==='calendar')render();if(!d.stale){calBusy=false;if(page==='calendar')render();return}}}
  const d=await api('calendar_refresh',{});calBusy=false;if(d)calData=d;if(page==='calendar')render();
}
const isoDay=d=>d.getFullYear()+'-'+String(d.getMonth()+1).padStart(2,'0')+'-'+String(d.getDate()).padStart(2,'0');
function calendarPage(){
  const head=()=>[pageHead('calendar','Release calendar','New releases from the artists you play most.',btn(calBusy?'Checking…':'Check again',()=>loadCalendar(true))),hubLinks('calendar')];
  if(!calData&&!calBusy)loadCalendar(false);
  if(!calData)return [head(),loadingTiles('Checking your top artists…'),el('p',{className:'dim',textContent:'The first check takes about 15 seconds.'})];
  const all=calData.releases||[],y=calMonth.getFullYear(),m=calMonth.getMonth(),prefix=y+'-'+String(m+1).padStart(2,'0');
  const inMonth=all.filter(r=>r.date.startsWith(prefix)),byDay=new Map();
  all.forEach(r=>{const k=r.date.slice(0,10);byDay.set(k,(byDay.get(k)||0)+1)});
  const lead=(new Date(y,m,1).getDay()+6)%7,total=new Date(y,m+1,0).getDate(),today=isoDay(new Date());
  const cells=[...Array.from({length:lead},()=>el('span',{className:'cday blank',ariaHidden:'true'})),...Array.from({length:total},(_,i)=>{
    const k=prefix+'-'+String(i+1).padStart(2,'0'),n=byDay.get(k)||0;
    return el('span',{className:'cday'+(n?' has':'')+(k===today?' today':''),role:n?'img':null,ariaLabel:n?plural(n,'release')+' on '+MONTHS[m]+' '+(i+1):null,textContent:String(i+1)})})];
  const row=r=>el('li',{className:'crow'+(r.upcoming?'':' past')},el('span',{className:'cdate',textContent:new Date(r.date.slice(0,10)+'T12:00:00').toLocaleDateString(LOC(),{month:'short',day:'numeric'})}),
    el('span',{className:'cwhat'},el('b',{textContent:r.title}),el('small',{className:'dim',textContent:r.artist})),el('span',{className:'dim',textContent:r.kind}));
  const failed=calData.checked&&calData.failed>=calData.checked;
  return [head(),
    el('div',{className:'calnav'},ib('above','Previous month',()=>{calMonth=new Date(y,m-1,1);render()}),el('b',{textContent:MONTHS[m]+' '+y}),ib('below','Next month',()=>{calMonth=new Date(y,m+1,1);render()})),
    gpanel(null,el('div',{className:'cgrid'},['M','T','W','T','F','S','S'].map(d=>el('span',{className:'chead',ariaHidden:'true',textContent:d})),cells)),
    failed?el('p',{className:'dim',textContent:'MusicBrainz could not be reached. Check your connection and try again.'}):null,
    heading(inMonth.length?'Releases in '+MONTHS[m]:'Nothing this month'),
    inMonth.length?gpanel(null,el('ol',{className:'clist'},inMonth.map(row))):el('p',{className:'dim',textContent:calData.checked?'None of your top artists have a release in '+MONTHS[m]+'. Try another month.':'Play some music and your top artists show up here.'}),
    el('p',{className:'dim',textContent:'Dates come from MusicBrainz for your '+(calData.checked||12)+' most played artists, from the last 30 days to the next 4 months'+(calData.fetched?'. Checked '+when(calData.fetched)+'.':'.')})];
}

function startMix(m){
  const list=m.songs.map(i=>byId.get(i)).filter(s=>s&&pick(s));
  if(!list.length){toast('Those songs are not playable here');return}
  P.shuffle=false;pref();play(list[0],list);
}
function mixesShelf(name){
  const r=recommendations();
  if(!r)return el('p',{className:'dim',textContent:'Making your mixes…'});
  if(!r.mixes?.length)return el('p',{className:'dim',textContent:'Add and play some music and your Daily Mixes appear here.'});
  return shelfRow(name,r.mixes.map(m=>{const c=featureCard('Daily Mix',m.name,m.about,[]);c.onclick=()=>mixMenu(m);return c}),'features');
}
function mixMenu(m){
  const list=m.songs.map(i=>byId.get(i)).filter(Boolean);
  sheet(m.name+' · '+m.about,el('p',{className:'dim',textContent:plural(list.length,'song')+', refreshed every morning.'}),
    el('div',{className:'bar'},btn('Play',()=>{shut();startMix(m)},'main'),btn('Save as playlist',async()=>{if(await act('new_playlist',{name:'Daily '+m.name+' · '+m.about+' · '+new Date().toLocaleDateString(LOC(),{month:'short',day:'numeric'}),songs:list.map(s=>s.id)})){shut();toast('Playlist saved')}})),
    el('div',{className:'sheetlist'},songList(list.slice(0,30))));
}

function suggestFix(s){
  const fields=[['title','Title',s.title],['artist','Artist',s.artist],['album','Album',s.album||''],['genre','Genre',s.genre||''],['release_date','Release date',''],['composer','Composer','']];
  const inputs=fields.map(([k,l,v])=>[k,el('input',{className:'field',value:v,placeholder:k==='release_date'?'2019 or 2019-05-24':l,ariaLabel:l})]);
  const note=el('textarea',{className:'field',rows:2,maxLength:300,placeholder:'Why? (optional)',ariaLabel:'Note for the reviewer'});
  sheet('Suggest a fix',el('p',{className:'dim',textContent:'An administrator reviews this before anything changes.'}),
    el('div',{className:'details'},inputs.map(([k,i])=>el('label',{className:'detail'},el('span',{className:'dim',textContent:fields.find(f=>f[0]===k)[1]}),i))),note,
    btn('Send suggestion',async()=>{
      const changes={};inputs.forEach(([k,i],n)=>{if(i.value.trim()!==fields[n][2])changes[k]=i.value.trim()});
      if(!Object.keys(changes).length){toast('Change at least one detail first');return}
      if(await act('meta_suggest',{id:s.id,note:note.value,...changes})){shut();toast('Sent for review')}
    },'main'));
}
let metaQueue=null,metaBusy=false;
async function loadMetaQueue(){metaBusy=true;const d=await api('admin_meta_queue');metaBusy=false;if(d){metaQueue=d;if(page==='metaqueue')render()}}
const FIELD_NAME={title:'Title',artist:'Artist',album:'Album',genre:'Genre',release_date:'Release date',composer:'Composer'};
function metaQueuePage(){
  const head=()=>pageHead('review','Metadata queue','Fixes that people suggest, waiting for your say.',btn('Refresh',()=>{metaQueue=null;render()}));
  if(!metaQueue){if(!metaBusy)loadMetaQueue();return [head(),loadingTiles('Loading suggestions…')]}
  const decide=async(i,approve)=>{
    let reason='';if(!approve){reason=prompt('Reason for declining (optional)');if(reason===null)return}
    if(await act('meta_decide',{id:i.id,approve,reason})){toast(approve?'Fix applied':'Suggestion declined');metaQueue=null;await load();render()}
  };
  const diff=i=>el('div',{className:'mdiff'},Object.entries(i.changes).map(([k,v])=>el('div',{className:'mrow'},el('small',{className:'dim',textContent:FIELD_NAME[k]||k}),
    el('span',{className:'old',textContent:i[k]||'(empty)'}),el('i',{ariaHidden:'true',textContent:'→'}),el('b',{className:'new',textContent:v||'(empty)'}))));
  const pending=metaQueue.items.filter(i=>i.status==='pending'),done=metaQueue.items.filter(i=>i.status!=='pending');
  const card1=i=>el('article',{className:'mcard glass'},el('div',{className:'ntop'},el('b',{textContent:(i.title||'Song')+(i.artist?' · '+i.artist:'')}),el('time',{className:'dim',textContent:when(i.created)})),
    el('small',{className:'dim',textContent:'Suggested by '+(i.who||'someone')}),diff(i),i.note?el('p',{className:'mnote',textContent:'“'+i.note+'”'}):null,
    el('div',{className:'bar'},btn('Approve',()=>decide(i,true),'main'),btn('Decline',()=>decide(i,false))));
  return [head(),
    pending.length?pending.map(card1):emptyState('review','Nothing waiting','When someone uses Suggest a fix on a song, it shows up here.'),
    done.length?[heading('Reviewed'),gpanel(null,el('ol',{className:'timeline'},done.slice(0,40).map(i=>el('li',{},el('span',{className:'dot '+(i.status==='approved'?'good':'bad')}),
      el('div',{},el('b',{textContent:(i.title||'Song')+' · '+i.status}),el('small',{className:'dim',textContent:Object.keys(i.changes).map(k=>FIELD_NAME[k]||k).join(', ')+(i.reason?' · '+i.reason:'')})),el('time',{className:'dim',textContent:when(i.decided||i.created)})))))]:null];
}
