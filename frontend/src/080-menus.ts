/* ---------- Menus ---------- */
function sheet(title,...kids){$('#sheet').replaceChildren(el('h2',{textContent:title}),...kids.flat(Infinity).filter(Boolean),el('div',{className:'bar',style:'justify-content:flex-end;margin:12px 0 0'},btn('Done',shut)));$('#shade').hidden=false;$('#sheet button, #sheet input')?.focus()}
const shut=()=>$('#shade').hidden=true;
$('#shade').onclick=e=>{if(e.target===$('#shade'))shut()};
addEventListener('keydown',e=>{
  if(e.key==='Escape'){if(!$('#shade').hidden)shut();else closeNow()}
  if(e.code==='Space'&&cur&&!/INPUT|SELECT|BUTTON|TEXTAREA/.test(document.activeElement.tagName)){e.preventDefault();toggle()}
});
const item=(text,fn,end)=>{const b=el('button',{type:'button',className:'item',onclick:fn},el('span',{textContent:text}),end?el('span',{className:'end',textContent:end}):null);return worded(b,text)};
const group=text=>el('h3',{textContent:text});
function songMenu(s,extra){
  const again=()=>{const x=byId.get(s.id);if(x&&!$('#shade').hidden)songMenu(x,extra);else shut()};
  const run=async(name,args)=>{if(await act(name,args))again()};
  const versions=s.versions.map(v=>{
    const playing=cur?.kind==='song'&&cur.id===s.id&&cur.version===v.id;
    return el('div',{style:'display:flex;align-items:center;gap:4px'},icon(isVideo(v)?'videos':'wave'),
      item((isVideo(v)?'Music video, ':'')+label(v),()=>{const at=playing||cur?.id===s.id&&!isVideo(v)?M.currentTime:0;shut();play(s,null,v,at)},playing?'Playing':playable(v)?where(v):'Not playable here'),
      btn(s.pinned===v.id?'Preferred':'Prefer',()=>run('pin',{id:s.id,value:s.pinned===v.id?null:v.id}),s.pinned===v.id?'on':''),
      S.user.admin&&s.versions.length>1?btn('Split',()=>run('split',{file:v.id})):null);
  });
  const others=S.songs.filter(o=>o.id!==s.id&&o.song_key===s.song_key);
  sheet(s.title,
    group('Version'),versions,
    songSources(s,again),
    others.length?[group('Other versions of this song'),others.map(o=>item(o.title,()=>{shut();play(o,others)},o.album))]:null,
    soundChips(s),
    group('Queue'),item('Start radio from this song',()=>{shut();startRadio('song:'+s.id)}),item('Play next',()=>{shut();enqueue(s,true)}),item('Add to queue',()=>{shut();enqueue(s,false)}),
    group('Add to playlist'),S.playlists.map(l=>item(l.name,()=>run('playlist_add',{playlist:l.id,id:s.id}),l.entries.some(e=>e.recording_id===s.id)?'Added':'')),
    item('New playlist…',()=>{const n=prompt('Playlist name');if(n)run('new_playlist',{name:n,song:s.id})}),
    group('Song'),
    item('Go to artist',()=>{shut();closeNow();go('artist',s.artist)}),
    s.album?item('Go to album',()=>{shut();closeNow();go('album',s.album)}):null,
    has('Genius')?item('About this song…',()=>songAbout(s)):null,
    item(s.favourite?'Remove from favourites':'Favourite',()=>run('favourite',{id:s.id,value:!s.favourite})),
    item(s.disliked?'Undo dislike':'Dislike',async()=>{const was=!s.disliked;await run('disliked',{id:s.id,value:was});if(was&&cur?.id===s.id){const n=upcoming();n?play(n):stop()}}),
    item(s.in_library?'Remove from Library':'Add to Library',()=>run('library',{id:s.id,value:!s.in_library})),
    group('Downloads'),
    ...s.versions.map(v=>item(downloadedFile(v.id)?'Remove offline download':'Download for offline',()=>downloadedFile(v.id)?removeDownload(v.id):downloadMedia(v.id,s.id))),
    item('Add a mood…',()=>{const m=prompt('Mood (chill, energetic, sad…)');if(m)run('mood',{id:s.id,mood:m})},s.moods.join(', ')),
    s.moods.map(m=>item('Remove mood: '+m,()=>run('mood',{id:s.id,mood:m,on:false}))),
    !canAdmin('library')?item('Suggest a fix…',()=>suggestFix(s)):null,
    S.user.admin?item('Same as another song…',()=>{merging=s.id;shut();closeNow();toast('Now open ⋯ on the matching song and choose “Merge into this”.');render()}):null,
    merging&&merging!==s.id?item('Merge into this',()=>{const other=merging;merging=null;run('merge',{keep:s.id,other})}):null,
    extra);
}

async function songAbout(s){
  const d=await api('song_about/'+s.id);
  if(!d?.text){toast('Genius has nothing on this song');return}
  sheet('About this song',el('p',{className:'aboutsong',textContent:d.text}),el('small',{className:'dim'},el('span',{textContent:'From'}),' '+d.source+'. ',el('span',{textContent:'Lyrics are not shown.'})));
}

function soundChips(s){
  const box=el('div',{className:'sound',hidden:true});
  api('sound/'+s.id).then(d=>{
    if(!d?.found||!box.isConnected)return;
    const bits=[[d.tempo!=null?Math.round(d.tempo):'','beats per minute'],[d.key,'key'],[d.energy,'energy'],[d.mood,'mood']].filter(b=>b[0]!=='');
    box.replaceChildren(group('Sound'),el('div',{className:'sbits'},bits.map(b=>el('div',{className:'sbit'},el('b',{textContent:String(b[0])}),el('span',{textContent:b[1]})))),
      el('small',{className:'dim'},el('span',{textContent:'Found by'}),' '+d.by));
    box.hidden=false;
  });
  return box;
}
