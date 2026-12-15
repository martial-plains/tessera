/* ---------- Story slides, share cards and importing history ---------- */
const SHAPES={story:[1080,1920],square:[1080,1080]};
const FACE='system-ui,-apple-system,Segoe UI,Roboto,sans-serif';
function artBase(fmt,h){
  const [W,H]=SHAPES[fmt]||SHAPES.story,c=document.createElement('canvas');c.width=W;c.height=H;const x=c.getContext('2d');
  const g=x.createLinearGradient(0,0,W,H);g.addColorStop(0,`hsl(${h} 52% 36%)`);g.addColorStop(1,`hsl(${(h+50)%360} 55% 16%)`);
  x.fillStyle=g;x.fillRect(0,0,W,H);x.fillStyle='rgba(255,255,255,.07)';x.beginPath();x.arc(W-90,H*.1,W*.3,0,7);x.fill();
  const t=(s,px,py,size,w=600,a=1,max=W-px-90)=>{
    s=String(s);let z=size;x.font=`${w} ${z}px ${FACE}`;
    while(x.measureText(s).width>max&&z>size*.62){z-=2;x.font=`${w} ${z}px ${FACE}`}
    while(x.measureText(s).width>max&&s.length>2)s=s.slice(0,-2);
    x.fillStyle=`rgba(255,255,255,${a})`;x.fillText(s,px,py)};
  const bar=(px,py,w,share,hgt=22)=>{x.fillStyle='rgba(255,255,255,.22)';x.beginPath();x.roundRect(px,py,w,hgt,hgt/2);x.fill();x.fillStyle='#fff';x.beginPath();x.roundRect(px,py,Math.max(hgt,w*share),hgt,hgt/2);x.fill()};
  return {c,x,W,H,t,bar,P:80};
}
const mark=(a,label)=>a.t('Tessera · '+label,a.P,a.H*.085,40,600,.8);
const clockName=h=>h==null?'':(h%12||12)+(h<12?' am':' pm');
function slideArt(kind,d,dna,fmt,i){
  const a=artBase(fmt,(hue(d.label)+i*37)%360),{t,H,W,P}=a,tall=fmt==='story';
  mark(a,d.label);
  if(kind==='minutes'){
    t('You listened for',P,H*.38,52,500,.85);t(number(d.minutes),P-6,H*.38+(tall?250:190),tall?250:200,700);
    t('minutes',P,H*.38+(tall?340:260),64,600,.9);t(`That's about ${Math.max(0.1,Math.round(d.minutes/144)/10)} days of music.`,P,H*.38+(tall?430:340),44,500,.75);
    t(`${number(d.plays)} plays · ${number(d.songs)} songs`,P,H*.9,40,500,.75);
  }else if(kind==='artist'){
    const top=d.top_artists[0];t('Your top artist',P,H*.3,52,500,.85);t(top.name,P,H*.3+(tall?170:130),tall?130:110,700,1,W-2*P);
    t(plural(top.plays,'play'),P,H*.3+(tall?250:200),52,500,.85);
    d.top_artists.slice(1,4).forEach((r,n)=>{const y=H*(tall?.6:.62)+n*(tall?120:100);t(String(n+2),P,y,46,600,.7);t(r.name,P+70,y,50,600,1,W-2*P-220);t(String(r.plays),W-P-110,y,40,500,.7,110)});
  }else if(kind==='songs'){
    t('Your top songs',P,H*.2,60,700);
    d.top_songs.slice(0,5).forEach((r,n)=>{const y=H*(tall?.3:.3)+n*(tall?190:130);t(String(n+1),P,y,tall?76:60,700,.8,90);t(r.title,P+110,y-(tall?8:4),tall?54:46,600,1,W-2*P-110);t(r.artist,P+110,y+(tall?52:44),tall?38:32,500,.7,W-2*P-110)});
  }else if(kind==='genres'){
    t('What you played most',P,H*.2,60,700);const gs=d.top_genres.slice(0,5),max=Math.max(1,...gs.map(g=>g.plays));
    gs.forEach((g,n)=>{const y=H*.32+n*(tall?200:135);t(g.name,P,y,tall?60:50,600,1,W-2*P-200);t(plural(g.plays,'play'),W-P-190,y,34,500,.7,190);a.bar(P,y+26,W-2*P,g.plays/max,tall?26:20)});
  }else if(kind==='habits'){
    t('How you listen',P,H*.2,60,700);
    [[number(d.days),'days with music'],[d.streak+' days','longest streak in a row'],d.busiest_day?[d.busiest_day+'s','your busiest day'+(d.busiest_hour!=null?', around '+clockName(d.busiest_hour):'')]:null].filter(Boolean).forEach(([v,l],n)=>{
      const y=H*.34+n*(tall?330:230);t(v,P,y+(tall?90:70),tall?120:90,700,1,W-2*P);t(l,P,y+(tall?160:120),46,500,.8,W-2*P)});
  }else{
    const word=dna?.ready?dna.archetype:'That was '+d.label;
    t(dna?.ready?'Your Musical DNA':'That is a wrap',P,H*.4,52,500,.85);t(word,P,H*.4+(tall?150:120),tall?116:96,700,1,W-2*P);
    t(dna?.ready?(dna.genres||[]).slice(0,3).map(g=>g.name).join(' · '):'',P,H*.4+(tall?240:190),48,500,.8,W-2*P);
  }
  return a.c;
}
const slideKinds=d=>['minutes',d.top_artists.length?'artist':null,d.top_songs.length?'songs':null,d.top_genres.length?'genres':null,'habits','end'].filter(Boolean);
function blobOf(c,name){return new Promise(r=>c.toBlob(b=>r(b&&new File([b],name,{type:'image/png'})),'image/png'))}
function saveFile(f){const u=URL.createObjectURL(f),a=el('a',{href:u,download:f.name});document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(u),4000)}
async function shareFiles(files,title){
  if(navigator.canShare?.({files})){try{await navigator.share({files,title});return}catch(e){if(e?.name==='AbortError')return}}
  files.forEach((f,n)=>setTimeout(()=>saveFile(f),n*350));
}
const slug=s=>String(s).replace(/\W+/g,'-').toLowerCase();
async function openStory(d){
  const dna=await api('dna');let fmt='story',i=0;const kinds=slideKinds(d),cache={};
  const art=n=>cache[fmt+n]||(cache[fmt+n]=slideArt(kinds[n],d,dna,fmt,n));
  const ov=el('div',{className:'storyov',role:'dialog','aria-modal':'true','aria-label':'Your recap story',tabIndex:-1});
  const close=()=>{ov.remove();document.removeEventListener('keydown',keys);$('#app')?.removeAttribute('inert')};
  const go2=n=>{if(n<0)return;if(n>=kinds.length){close();return}i=n;draw()};
  const keys=e=>{if(e.key==='Escape')close();else if(e.key==='ArrowRight')go2(i+1);else if(e.key==='ArrowLeft')go2(i-1)};
  const file=async n=>blobOf(art(n),`tessera-${slug(d.label)}-${n+1}-${fmt}.png`);
  function draw(){
    const c=art(i);c.className='storyimg';c.setAttribute('aria-label','Slide '+(i+1)+' of '+kinds.length);
    const stage=el('div',{className:'storystage'},c,el('button',{type:'button',className:'tap l','aria-label':'Previous slide',onclick:()=>go2(i-1)}),el('button',{type:'button',className:'tap r','aria-label':'Next slide',onclick:()=>go2(i+1)}));
    ov.replaceChildren(
      el('div',{className:'storytop'},el('div',{className:'storypg'},kinds.map((_,n)=>el('i',{className:n<=i?'on':''}))),ib('close','Close',close)),
      stage,
      el('div',{className:'storybar'},
        el('div',{className:'seg'},[['story','Story'],['square','Square']].map(([k,t])=>btn(t,()=>{fmt=k;draw()},fmt===k?'on':''))),
        btn('Share slide',async()=>{const f=await file(i);if(f)shareFiles([f],'My Tessera recap')},'main'),
        btn('Save all',async()=>{const fs=[];for(let n=0;n<kinds.length;n++){const f=await file(n);if(f)fs.push(f)}shareFiles(fs,'My Tessera recap')})));
    ov.focus({preventScroll:true});
  }
  document.addEventListener('keydown',keys);document.body.append(ov);draw();
}
function shareCard(title,make,name){
  let fmt='story';const holder=el('div',{className:'sharebox'});
  const draw=()=>{const c=make(fmt);c.className='recapimg';c.setAttribute('aria-label',title);holder.replaceChildren(c);return c};
  const c0=draw();
  sheet(title,holder,el('div',{className:'bar'},el('div',{className:'seg'},[['story','Story'],['square','Square']].map(([k,t])=>btn(t,()=>{fmt=k;draw();sheet.__f=null},fmt===k?'on':'')))),
    el('div',{className:'bar'},btn('Share',async()=>{const f=await blobOf(holder.firstChild,`tessera-${name}-${fmt}.png`);if(f)shareFiles([f],title)},'main')));
}
function dnaCard(d,fmt){
  const a=artBase(fmt,hue(d.archetype)),{t,H,W,P}=a,tall=fmt==='story';mark(a,'Musical DNA');
  t('You are a',P,H*.2,52,500,.85);t(d.archetype,P,H*.2+(tall?130:100),tall?110:92,700,1,W-2*P);
  d.traits.filter(x=>x.value!=null).slice(0,5).forEach((x,n)=>{const y=H*(tall?.4:.42)+n*(tall?170:110);t(x.name,P,y,tall?50:42,600,1,W-2*P-130);t(String(x.value),W-P-110,y,tall?50:42,700,1,110);a.bar(P,y+22,W-2*P,x.value/100,tall?24:18)});
  t((d.genres||[]).slice(0,3).map(g=>g.name).join(' · '),P,H*.93,40,500,.8);
  return a.c;
}
function decadesCard(rows,key,fmt){
  const a=artBase(fmt,hue('decades')),{t,H,W,P}=a,tall=fmt==='story';mark(a,'Decades');
  t('Your music by decade',P,H*.2,64,700);const max=Math.max(1,...rows.map(r=>r[key])),show=rows.slice(0,tall?9:6);
  const gap=tall?150:110;show.forEach((r,n)=>{const y=H*.3+n*gap;t(r.d+'s',P,y+30,50,600,1,200);a.bar(P+210,y+6,W-2*P-420,r[key]/max,34);t(number(r[key]),W-P-170,y+30,44,500,.85,170)});
  return a.c;
}

let imp={stage:'idle'};
const impDraw=()=>{if(page==='settings')drawSettings()};
async function unzipTexts(buf){
  const v=new DataView(buf),u8=new Uint8Array(buf);let end=-1;
  for(let n=buf.byteLength-22;n>=Math.max(0,buf.byteLength-70000);n--)if(v.getUint32(n,true)===0x06054b50){end=n;break}
  if(end<0)throw new Error('That does not look like a zip file');
  const count=v.getUint16(end+10,true);let p=v.getUint32(end+16,true);const out=[],dec=new TextDecoder();
  for(let n=0;n<count;n++){
    if(v.getUint32(p,true)!==0x02014b50)break;
    const method=v.getUint16(p+10,true),csize=v.getUint32(p+20,true),nlen=v.getUint16(p+28,true),xlen=v.getUint16(p+30,true),clen=v.getUint16(p+32,true),off=v.getUint32(p+42,true);
    const name=dec.decode(u8.subarray(p+46,p+46+nlen));p+=46+nlen+xlen+clen;
    if(!/\.(json|csv)$/i.test(name)||/(^|\/)__MACOSX/.test(name))continue;
    const start=off+30+v.getUint16(off+26,true)+v.getUint16(off+28,true),data=u8.subarray(start,start+csize);
    let text;
    if(method===0)text=dec.decode(data);
    else if(method===8){const s=new Blob([data]).stream().pipeThrough(new DecompressionStream('deflate-raw'));text=await new Response(s).text()}
    else continue;
    out.push({name,text});
  }
  return out;
}
function csvRows(text){
  const rows=[];let row=[],cell='',q=false;
  for(let n=0;n<text.length;n++){const ch=text[n];
    if(q){if(ch==='"'){if(text[n+1]==='"'){cell+='"';n++}else q=false}else cell+=ch}
    else if(ch==='"')q=true;else if(ch===','){row.push(cell);cell=''}
    else if(ch==='\n'||ch==='\r'){if(ch==='\r'&&text[n+1]==='\n')n++;row.push(cell);cell='';if(row.length>1||row[0])rows.push(row);row=[]}
    else cell+=ch}
  if(cell||row.length){row.push(cell);rows.push(row)}
  return rows;
}
const utc=s=>{const t=Date.parse(/[zZ]|[+-]\d\d:?\d\d$/.test(s)?s:String(s).replace(' ','T')+'Z');return isFinite(t)?Math.floor(t/1000):0};
function readPlays(files){
  const rows=[];let short=0,source='';
  const add=(ts,artist,title,ms)=>{if(!ts||!artist||!title)return;if(ms!=null&&ms<30000){short++;return}rows.push([ts,String(artist).trim(),String(title).trim()])};
  for(const f of files){
    if(/\.json$/i.test(f.name)){
      let list;try{list=JSON.parse(f.text)}catch{continue}if(!Array.isArray(list))continue;
      for(const o of list){
        if(o&&o.master_metadata_track_name!==undefined){source='Spotify';add(utc(o.ts),o.master_metadata_album_artist_name,o.master_metadata_track_name,o.ms_played)}
        else if(o&&o.trackName!==undefined){source='Spotify';add(utc(o.endTime),o.artistName,o.trackName,o.msPlayed)}
      }
    }else{
      const all=csvRows(f.text);if(all.length<2)continue;const h=all[0].map(x=>x.trim().toLowerCase()),at=n=>h.indexOf(n);
      const col=(...names)=>{for(const n of names){const k=at(n);if(k>=0)return k}return -1};
      const song=col('song name'),art=col('artist name','container artist name'),when=col('event start timestamp','event end timestamp'),ms=col('play duration milliseconds'),desc=col('track description'),day=col('date played');
      const lt=col('track'),la=col('artist'),lts=col('uts','utc_time','timestamp','date');
      if(song>=0&&when>=0){source='Apple Music';for(const r of all.slice(1))add(utc(r[when]),r[art],r[song],ms>=0&&r[ms]!==''?+r[ms]:null)}
      else if(desc>=0&&day>=0){source='Apple Music';for(const r of all.slice(1)){const m=String(r[desc]).match(/^(.*?) - (.*)$/);const d=String(r[day]);if(m)add(utc(d.length===8?`${d.slice(0,4)}-${d.slice(4,6)}-${d.slice(6)}T12:00:00`:d),m[1],m[2],ms>=0&&r[ms]!==''?+r[ms]:null)}}
      else if(lt>=0&&la>=0&&lts>=0){source='Last.fm';for(const r of all.slice(1)){const v=r[lts];add(/^\d{9,}$/.test(v)?+v:utc(v),r[la],r[lt],null)}}
    }
  }
  return {rows,short,source};
}
async function importPick(file){
  imp={stage:'reading',name:file.name};impDraw();
  try{
    const files=/\.zip$/i.test(file.name)?await unzipTexts(await file.arrayBuffer()):[{name:file.name,text:await file.text()}];
    const {rows,short,source}=readPlays(files);
    if(!rows.length){imp={stage:'idle',error:'No plays found in that file. Pick the file from your Spotify, Apple Music or Last.fm export.'};impDraw();return}
    rows.sort((a,b)=>a[0]-b[0]);imp={stage:'checking',rows,short,source,done:0};impDraw();
    const sum={matched:0,skipped:0,duplicates:0,new:0};
    for(let n=0;n<rows.length;n+=3000){
      const r=await api('import_history',{rows:rows.slice(n,n+3000),commit:false});if(!r){imp={stage:'idle',error:'Could not check those plays.'};impDraw();return}
      for(const k in sum)sum[k]+=r[k];imp.done=Math.min(rows.length,n+3000);impDraw();
    }
    imp={...imp,stage:'ready',sum};impDraw();
  }catch(e){imp={stage:'idle',error:e.message||'Could not read that file.'};impDraw()}
}
async function importCommit(){
  const rows=imp.rows;let added=0;imp={...imp,stage:'importing',done:0};impDraw();
  for(let n=0;n<rows.length;n+=3000){
    const r=await api('import_history',{rows:rows.slice(n,n+3000),commit:true});if(!r){imp={...imp,stage:'ready',error:'Importing stopped part way. Run it again to finish; plays already added are not counted twice.'};impDraw();return}
    added+=r.inserted;imp.done=Math.min(rows.length,n+3000);impDraw();
  }
  recapData=null;dnaData=null;await load();imp={stage:'done',added,source:imp.source};impDraw();
}
function importSettings(){
  const input=el('input',{type:'file',accept:'.zip,.json,.csv',hidden:true,onchange(){const f=this.files[0];this.value='';if(f)importPick(f)}});
  const year=t=>new Date(t*1000).getFullYear();
  const pickBtn=btn('Choose export file',()=>input.click(),'main');
  const steps=gpanel(null,el('p',{className:'dim',textContent:'Bring your past plays into Tessera so recaps and Musical DNA cover more than the time since you started.'}),
    el('ul',{className:'impnotes'},el('li',{textContent:'Spotify: request Extended streaming history in your privacy settings, then choose the zip.'}),
      el('li',{textContent:'Apple Music: request your data at privacy.apple.com, then choose the Play Activity or Play History file (or the zip).'}),
      el('li',{textContent:'Last.fm: use a CSV export of your scrobbles.'})),
    el('p',{className:'dim',textContent:'The file is read in your browser. Only artist, title and time are sent to this server, and plays under 30 seconds are left out.'}));
  const err=imp.error?el('p',{className:'impbad',role:'alert',textContent:imp.error}):null;
  let body;
  if(imp.stage==='reading')body=loadingTiles('Reading '+imp.name+'…');
  else if(imp.stage==='checking'||imp.stage==='importing')body=gpanel(null,el('b',{textContent:imp.stage==='checking'?'Matching plays to your music…':'Adding plays…'}),el('div',{className:'impprog',role:'progressbar','aria-valuemin':0,'aria-valuemax':imp.rows.length,'aria-valuenow':imp.done},el('i',{style:'width:'+Math.round(100*imp.done/imp.rows.length)+'%'})),el('p',{className:'dim',textContent:number(imp.done)+' of '+number(imp.rows.length)}));
  else if(imp.stage==='ready'){
    const s=imp.sum;
    body=gpanel(null,el('b',{textContent:`Found ${number(imp.rows.length)} ${imp.source||''} plays from ${year(imp.rows[0][0])} to ${year(imp.rows.at(-1)[0])}`.replace('  ',' ')}),
      el('p',{textContent:`${number(s.matched)} match songs you can hear. ${number(s.skipped)} were not found and will be skipped${imp.short?', and '+number(imp.short)+' under 30 seconds were left out':''}.`}),
      s.duplicates?el('p',{className:'dim',textContent:number(s.duplicates)+' are already in your history.'}):null,
      el('p',{className:'dim',textContent:'Songs are matched by artist and title, so some will be missed. Imported plays also count toward each song\'s play count.'}),
      el('div',{className:'bar'},s.new?btn('Import '+number(s.new)+' plays',importCommit,'main'):null,btn('Cancel',()=>{imp={stage:'idle'};impDraw()})));
  }else if(imp.stage==='done')body=gpanel(null,el('b',{textContent:'Imported '+number(imp.added)+' plays'}),el('p',{className:'dim',textContent:'Your recap and Musical DNA now include them.'}),el('div',{className:'bar'},btn('See your recap',()=>go('recap'),'main'),btn('Import another file',()=>{imp={stage:'idle'};impDraw()})));
  else body=[steps,err,el('div',{className:'bar'},pickBtn)];
  return [input,body];
}
