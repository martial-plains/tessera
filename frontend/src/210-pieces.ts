/* ---------- Page pieces shared by the newer screens ---------- */
const when=t=>t?new Date(t*1000).toLocaleString(LOC(),{dateStyle:'medium',timeStyle:'short'}):'';
const pageHead=(pic,title,sub,...actions)=>{
  const acts=actions.flat(Infinity).filter(Boolean);
  return el('header',{className:'phead'},el('span',{className:'ptile',ariaHidden:'true'},icon(pic)),
    el('div',{className:'ptext'},el('h1',{textContent:title}),sub?el('p',{className:'dim',textContent:sub}):null),acts.length?el('div',{className:'pact'},acts):null);
};
const gpanel=(title,...kids)=>el('section',{className:'gpanel glass'},title?el('h2',{textContent:title}):null,...kids);
const statTiles=list=>el('div',{className:'statgrid'},list.map(([label,value,note])=>el('div',{className:'statbox glass'},el('small',{textContent:label}),el('b',{textContent:value}),note?el('small',{className:'dim',textContent:note}):null)));
function rankList(title,items,none='Nothing yet.'){
  items=[...items].sort((a,b)=>(b.value||0)-(a.value||0));
  const top=Math.max(1,...items.map(x=>x.value||0));
  return gpanel(title,items.length?el('ol',{className:'rankbars'},items.map((x,i)=>el('li',{},el('span',{className:'rn',textContent:i+1}),
    el('span',{className:'rwhat'},el('b',{textContent:x.name}),x.sub?el('small',{className:'dim',textContent:x.sub}):null,el('span',{className:'meter'},el('i',{style:'width:'+Math.max(3,(x.value||0)/top*100)+'%'}))),
    el('span',{className:'rval',textContent:x.text})))):el('p',{className:'dim',textContent:none}));
}
const emptyState=(pic,title,text,...actions)=>el('div',{className:'emptyst glass',role:'status'},el('span',{className:'ptile big',ariaHidden:'true'},icon(pic)),
  el('b',{textContent:title}),text?el('p',{className:'dim',textContent:text}):null,actions.flat().filter(Boolean).length?el('div',{className:'bar'},actions):null);
const loadingTiles=text=>el('div',{role:'status'},el('div',{className:'statgrid'},[0,1,2].map(()=>el('div',{className:'statbox glass sk'},el('small',{textContent:' '}),el('b',{textContent:' '})))),el('p',{className:'dim',textContent:text}));
function menu(title,entries){sheet(title,el('div',{className:'menu'},entries.filter(Boolean).map(([text,fn,end])=>item(text,()=>{shut();fn()},end))))}
const moreButton=(title,entries)=>ib('more','More about '+title,()=>menu(title,entries));
const pinEntry=(t,k)=>[isPinned({t,k})?'Unpin from Home':'Pin to Home',()=>togglePin({t,k})];
function hero({kind,title,sub,meta,note,picture,round,actions=[]}){
  const bg=picture.cloneNode(true);bg.className='art hbg';bg.setAttribute('aria-hidden','true');
  return el('header',{className:'hero glass'+(round?' round':'')},bg,el('div',{className:'hcover'},picture),
    el('div',{className:'htext'},kind?el('small',{className:'herokind',textContent:kind}):null,el('h1',{textContent:title}),
      sub?el('div',{className:'hsub'},sub):null,meta?el('p',{className:'dim hmeta',textContent:meta}):null,note||null,
      actions.filter(Boolean).length?el('div',{className:'hact'},actions):null));
}
function onoff(name,on,change){const b=flip(name,on,()=>{});b.onclick=()=>{on=!on;b.setAttribute('aria-checked',on);change(on)};return b}
function artistBio(name){
  const text=el('p',{className:'dim about2'});
  const fill=d=>{if(d?.bio){text.textContent=d.bio+' (From '+d.source+')';text.onclick=()=>text.classList.toggle('about2')}};
  if(bios[name])fill(bios[name]);else if(['Wikipedia','TheAudioDB','Last.fm'].some(has)||S.providers.some(p=>p.kind==='addon'))api('artist/'+encodeURIComponent(name)).then(d=>{if(d){bios[name]=d;fill(d)}});
  return text;
}
const mores={};
function artistMore(name){
  const box=el('div',{className:'amore'});
  const fill=d=>{
    if(!d||!(d.similar?.length||d.tags?.length))return;
    box.replaceChildren(...[
      d.similar?.length?el('div',{className:'achips'},el('b',{textContent:'Similar artists'}),d.similar.map(x=>x.have
        ?el('button',{type:'button',className:'achip have',onclick:()=>go('artist',x.name)},x.name,el('small',{className:'dim',textContent:'In your library'}))
        :el('span',{className:'achip',textContent:x.name}))):null,
      d.tags?.length?el('div',{className:'achips tags'},d.tags.map(t=>el('span',{className:'atag',textContent:t}))):null,
      el('small',{className:'dim'},el('span',{textContent:'From'}),' '+d.source)].flat(Infinity).filter(Boolean));
  };
  if(mores[name])fill(mores[name]);else if(has('Last.fm'))api('artist_more/'+encodeURIComponent(name)).then(d=>{if(d){mores[name]=d;fill(d)}});
  return box;
}
function playActions(songs){
  if(!songs.length)return [];
  return [btn('Play',()=>{P.shuffle=false;const s=songs.find(s=>!s.disliked&&pick(s));if(s)play(s,songs)},'main'),
    btn('Shuffle',()=>{const ok=songs.filter(s=>!s.disliked&&pick(s));if(!ok.length)return;P.shuffle=true;play(ok[Math.floor(Math.random()*ok.length)],ok)})];
}

const PAGES={
  home:()=>{
    const hour=new Date().getHours(),greet=hour<12?'Good morning':hour<18?'Good afternoon':'Good evening',sections=homeList();
    const title=el('h1',{textContent:greet+', '+(S.user.name||'').split(' ')[0]});
    if(editing==='home')return [el('div',{className:'dhead'},el('h1',{textContent:'Customise Home'}),doneEditing()),inlineEditor(homeChoices)];
    const parts=sections.map(homeSection);
    parts.splice(sections[0]==='pins'?1:0,0,libraryRows());
    return [el('div',{className:'dhead'},title,btn('Customise',customiseHome,'custom')),parts];
  },
  overview:()=>canAdmin('analytics')?overviewPage():PAGES.more(),
  usersadmin:()=>canAdmin('users')?usersAdminPage():PAGES.more(),
  analytics:()=>canAdmin('analytics')?analyticsPage():PAGES.more(),
  editorial:()=>canAdmin('editorial')?editorialPage():PAGES.more(),
  audit:()=>canAdmin('security')?auditPage():PAGES.more(),
  integrations:()=>canAdmin('integrations')?integrationsPage():PAGES.more(),
  sources:()=>canAdmin('library')||canAdmin('integrations')?sourcesPage():PAGES.more(),
  streaming:()=>canAdmin('streaming')?streamingPage():PAGES.more(),
  transcoding:()=>canAdmin('streaming')?transcodingPage():PAGES.more(),
  security:()=>canAdmin('security')?securityPage():PAGES.more(),
  invites:()=>canAdmin('users')?invitesPage():PAGES.more(),
  webhooks:()=>canAdmin('integrations')?webhooksPage():PAGES.more(),
  curation:()=>canAdmin('editorial')?curationAdminPage():PAGES.more(),
  recommendations:()=>canAdmin('editorial')?recommendationsPage():PAGES.more(),
  playlist_intelligence:()=>canAdmin('editorial')?playlistIntelligencePage():PAGES.more(),
  intelligence:()=>canAdmin('library')?libraryIntelligencePage():PAGES.more(),
  diagnostics:()=>canAdmin('automation')?diagnosticsPage():PAGES.more(),
  metaqueue:()=>canAdmin('library')?metaQueuePage():PAGES.more(),
  genres:()=>canAdmin('library')?genresPage():PAGES.more(),
  recap:recapPage,dna:dnaPage,decades:decadesPage,calendar:calendarPage,
  lib:()=>libraryPage(arg),
  tasks:()=>canAdmin('automation')?tasksPage():PAGES.more(),
  collection:()=>musicPage('Collection',S.songs,S.user.admin?'No music yet. Add a folder in Settings.':'No music yet. An admin needs to add some.'),
  videos:()=>[el('h1',{textContent:'Videos'}),songList(S.songs.filter(s=>s.versions.some(isVideo)),'No music videos found.')],
  album:()=>{
    const x=S.songs.filter(s=>s.album===arg).sort(trackOrder),artists=[...new Set(x.map(s=>s.artist).filter(Boolean))];
    const total=x.reduce((n,s)=>n+(s.duration||0),0),discs=[...new Set(x.map(s=>s.disc_number||1))].sort((a,b)=>a-b),
      years=[...new Set(x.map(s=>String(s.release_date||'').slice(0,4)).filter(y=>/^\d{4}$/.test(y)))].sort();
    const who=artists.length===1?el('button',{type:'button',className:'textlink',textContent:artists[0],onclick:()=>go('artist',artists[0])}):el('span',{textContent:artists.slice(0,3).join(', ')+(artists.length>3?' and more':'')});
    return [hero({kind:'Album',title:arg,sub:who,meta:[years.length?years[0]:'',discs.length>1?discs.length+' discs':'',plural(x.length,'song'),length(total)].filter(Boolean).join(' · '),picture:art(arg,x[0]?.id),
      actions:[...playActions(x),x.length?moreButton(arg,[pinEntry('album',arg),['Download',()=>downloadMany(x)]]):null]}),
      discs.length>1?discs.map(d=>{const part=x.filter(s=>(s.disc_number||1)===d);
        return el('div',{className:'disc'},el('div',{className:'dischead'},icon('album'),el('b',{textContent:'Disc '+d}),el('span',{className:'dim',textContent:[part.find(s=>s.disc_title)?.disc_title,plural(part.length,'song')].filter(Boolean).join(' · ')}),el('span',{style:'flex:1'}),
          ib('play','Play disc '+d,()=>{const s=part.find(s=>!s.disliked&&pick(s));if(s){P.shuffle=false;play(s,part)}})),
          el('div',{},...part.map(s=>songRow(s,part,{number:true}))))}):
        x.length?el('div',{},...x.map(s=>songRow(s,x,{number:x.some(s=>s.track_number>0)}))):songList(x),
      alsoOnBlock(arg,artists.length===1?artists[0]:'',x.length,()=>{if(page==='album')render()})];
  },
  artist:()=>{
    const x=S.songs.filter(s=>s.artist===arg),albums=new Set(x.map(s=>s.album).filter(Boolean)).size;
    const photo=art(arg);photo.append(el('img',{src:'/artistart/'+encodeURIComponent(arg),alt:'',onerror(){this.remove()}}));
    return [hero({kind:'Artist',round:true,title:arg,meta:[plural(x.length,'song'),albums?plural(albums,'album'):''].filter(Boolean).join(' · '),picture:photo,note:el('div',{},artistFacts(arg),artistBio(arg),artistMore(arg)),
      actions:[...playActions(x),x.length?moreButton(arg,[pinEntry('artist',arg),['Download',()=>downloadMany(x)]]):null]}),
      albums?[heading('Albums'),cards(x,'album','album')]:null,heading('Songs'),songList(x)];
  },
  insights:()=>{
    const i=rec?.insights,head=()=>[pageHead('insights','Listening insights','What you have been playing, and what to go back to.'),hubLinks('insights')];
    if(!i)return [head(),emptyState('insights','Nothing to show yet','Play some music and your favourite artists and genres will appear here.')];
    const ranked=(list)=>(list||[]).map(x=>({name:x.name,value:x.plays||0,text:plural(x.plays||0,'play')}));
    return [head(),statTiles([['Tracks you have heard',number(i.heard_tracks),''],['Plays',number(i.total_plays),'']]),
      el('div',{className:'twocol'},rankList('Top artists',ranked(i.top_artists),'No plays yet.'),rankList('Top genres',ranked(i.top_genres),'No plays yet.')),
      (i.rediscover||[]).length?[heading('Rediscover'),songList((i.rediscover||[]).map(id=>byId.get(id)).filter(Boolean),'Nothing to rediscover yet.')]:null];
  },
  journal:()=>{
    const title=field('Title'),body=el('textarea',{className:'field',placeholder:'Write a note about an album, song or listening moment',rows:4});body.setAttribute('aria-label','Note');
    const form=el('form',{className:'jcomposer glass',onsubmit:async e=>{e.preventDefault();if(await act('journal_save',{title:title.value,body:body.value,kind:'note'})){title.value='';body.value=''}}},
      title,body,el('div',{className:'bar'},worded(el('button',{className:'btn main',textContent:'Save note'}),'Save note')));
    const items=(S.journal||[]).map(j=>el('article',{className:'jnote glass'},el('div',{className:'ntop'},el('b',{textContent:j.title||'Untitled note'}),el('time',{className:'dim',textContent:new Date((j.created||0)*1000).toLocaleDateString(LOC(),{dateStyle:'medium'})})),
      j.body?el('p',{textContent:j.body}):null,el('div',{className:'bar'},ib('trash','Delete note '+(j.title||''),()=>act('journal_delete',{id:j.id})))));
    return [pageHead('journal','Listening journal','Notes about what you listened to and how it felt.'),form,
      items.length?el('div',{className:'jnotes'},items):emptyState('journal','No notes yet','Write down an album that stuck with you, or the song that fit a moment.')];
  },
  party:()=>partyPage(),
  social:()=>{
    const unread=(S.notifications||[]).filter(n=>!n.seen).length;
    const people=(S.profiles||[]).map(p=>{
      const following=(S.follows||[]).some(f=>f.user_id===p.id);
      return el('div',{className:'row'},art(p.name),el('div',{className:'grow'},el('div',{className:'name',textContent:p.name}),el('div',{className:'sub',textContent:p.about||''})),
        btn(following?'Following':'Follow',async()=>{await act('follow',{id:p.id,on:!following})}));
    });
    const notifs=(S.notifications||[]).slice(0,30).map(n=>el('div',{className:'row'+(n.seen?'':' unread')},el('div',{className:'grow'},el('div',{className:'name',textContent:n.text}),el('div',{className:'sub',textContent:new Date((n.created||0)*1000).toLocaleString(LOC())})),
      n.link?btn('Open',()=>{location.hash=n.link}):null,n.seen?null:btn('Mark read',()=>act('notification_read',{id:n.id}))));
    const shared=(S.shared_playlists||[]).slice(0,8).map(l=>el('div',{className:'row'},art(l.name),el('div',{className:'grow'},el('div',{className:'name',textContent:l.name}),el('div',{className:'sub',textContent:'By '+(l.owner||'unknown')+(l.description?' · '+l.description:'')})),btn('Save copy',()=>act('playlist_import_shared',{id:l.id}))));
    return [pageHead('social','Social','Notifications, the people here and what they share.',unread?btn('Mark all read',()=>act('notification_read',{all:true})):null),
      heading('Notifications'),notifs.length?gpanel(null,notifs):emptyState('social','You are all caught up','New followers and shared playlists show up here.'),
      ...(S.server.federation==='on'?[heading('On other servers'),...peopleBlock()]:[]),
      heading('People'),people.length?gpanel(null,people):el('p',{className:'dim',textContent:'No other profiles yet.'}),
      heading('Shared playlists'),shared.length?gpanel(null,shared):el('p',{className:'dim',textContent:'No shared playlists yet.'})];
  },
  discover:()=>{
    if(editing==='discover')return [el('div',{className:'dhead'},el('h1',{textContent:'Edit Discover'}),doneEditing()),inlineEditor(discoverChoices)];
    const scopes={'All':()=>true,'In my Library':s=>s.in_library,'Not in Library':s=>!s.in_library,'Never played':s=>!s.plays};
    const base=S.songs.filter(s=>!s.disliked&&scopes[pool](s));
    const insights=rec?.insights;
    const insight=insights?el('div',{},statTiles([['Tracks you have heard',number(insights.heard_tracks)],['Plays',number(insights.total_plays)],['Top genre',insights.top_genres?.[0]?.name||'—',insights.top_genres?.[0]?plural(insights.top_genres[0].plays||0,'play'):'']]),
      el('div',{className:'bar'},btn('See all insights',()=>go('insights')))):null;
    const jump=insights?.rediscover?.length?el('div',{className:'bar'},btn('Rediscover old favourites',()=>play(byId.get(insights.rediscover[0]),insights.rediscover.map(id=>byId.get(id)).filter(Boolean)))):null;
    return [el('div',{className:'dhead'},el('h1',{textContent:'Discover'}),el('div',{className:'bar'},btn('Charts',()=>go('charts'),'desktop-chart'),btn('Edit',editDiscover))),chips(Object.keys(scopes),pool,x=>{pool=x;render()}),insight,jump,lbShelf(),
      discoverList().map(id=>discoverSection(id,base))];
  },
  charts:()=>{
    if(chartKind()==='network')return networkCharts();
    const code=el('select',{className:'pop',ariaLabel:'Chart country'},COUNTRIES.map(([c,n])=>el('option',{value:c,textContent:n,selected:c===country})));
    return [pageHead('charts','Charts','The most played songs on Apple Music, by country.'),chartTabs(),
      el('form',{className:'bar fieldrow',onsubmit:async e=>{e.preventDefault();country=code.value.trim().toLowerCase();toast('Loading…',true);const d=await api('chart/'+encodeURIComponent(country));if(!d)return;toast('');chart=d.songs;render()}},code,worded(el('button',{className:'btn main',textContent:'Show top songs'}),'Search')),
      (chart||[]).length?gpanel(null,chart.map((c,i)=>{const own=S.songs.find(s=>s.song_key===c.key);return el('div',{className:'row'},el('b',{textContent:i+1,style:'width:28px'}),el('div',{className:'grow'},el('div',{className:'name',textContent:c.title}),el('div',{className:'sub',textContent:c.artist})),
        own?btn('Play yours',()=>play(own,[own])):c.url.startsWith('https://')?el('a',{href:c.url,target:'_blank',rel:'noopener',textContent:'Apple Music',className:'btn'}):null)})):
        emptyState('charts','Pick a country','Choose where you are, or anywhere else, to see its top songs.')];
  },
  radio:()=>{
    const name=field('Station name'),cc=field('Country code, such as tt'),tag=field('Genre, such as soca'),own=field('Name'),link=field('Stream link');
    return [el('h1',{textContent:'Radio'}),el('h2',{textContent:'Made for you'}),stationCards('radio'),el('h2',{textContent:'My stations'}),S.stations.length?stationGrid(S.stations,true,'mine'):el('p',{className:'dim',textContent:'Save a station and it appears here.'}),
      has('RadioBrowser')?browseRadio():null,
      has('RadioBrowser')?[el('h2',{textContent:'Find stations'}),el('form',{className:'bar',onsubmit:e=>{e.preventDefault();searchRadio({name:name.value,country:cc.value,tag:tag.value})}},name,cc,tag,worded(el('button',{className:'btn',textContent:'Search'}),'Search')),stationGrid(found.radio||[],false,'search')]:null,
      has('TuneIn Radio')?[el('h2',{textContent:'Search TuneIn'}),(f=>el('form',{className:'bar',onsubmit:async e=>{e.preventDefault();const d=await api('tunein_search',{term:f.value});if(d){found.tunein=d.stations;if(!d.stations.length)toast('No stations found.');render()}}},f,worded(el('button',{className:'btn',textContent:'Search'}),'Search')))(field('Station or programme')),stationGrid(found.tunein||[],false,'tunein')]:null,
      has('Sveriges Radio')?[el('h2',{textContent:'Sveriges Radio'}),found.sr?stationGrid(found.sr,false,'sr'):el('div',{className:'bar'},btn('Show channels',async()=>{const d=await api('sveriges');if(d){found.sr=d.stations;render()}}))]:null,
      has('Ambient sounds')?[el('h2',{textContent:'Ambient sounds'}),stationGrid(AMBIENT,false,'ambient')]:null,
      !may('stations')?null:[el('h2',{textContent:'Add by link'}),el('form',{className:'bar',onsubmit:e=>{e.preventDefault();act('add_station',{name:own.value,url:link.value})}},own,link,worded(el('button',{className:'btn',textContent:'Add station'}),'Add station'))]];
  },
  podcasts:()=>podcastsPage(),
  feed:()=>showPage(),
  search:()=>{
    const results=el('div');
    let showTerm='',showResults=null,showTimer=0,showRequest=0;
    const draw=()=>{
      results.replaceChildren();
      const q=term.trim();
      if(scope==='Radio'){
        const mineHits=S.stations.map(s=>({s,score:scoreTerm(q,s.name,s.detail)})).filter(x=>!q||x.score>0).sort((a,b)=>b.score-a.score||a.s.name.localeCompare(b.s.name)).map(x=>x.s);
        const mine=stationGrid(mineHits,true,'found');if(mine)results.append(mine);
        if(q&&has('RadioBrowser'))results.append(el('p',{},btn('Search all stations for “'+q+'”',()=>searchRadio({name:q,country:'',tag:''}).then(()=>go('radio')))));
        if(q&&!mineHits.length)results.append(el('p',{className:'dim',textContent:'No saved stations match.'}));
      }else if(!q){results.append(el('p',{className:'dim',textContent:'Type to search.'}))}
      else if(scope==='Podcasts'){
        if(q!==showTerm){
          showTerm=q;showResults=null;clearTimeout(showTimer);
          const request=++showRequest;
          if(has('iTunes podcast search')&&may('podcasts')){
            showTimer=setTimeout(async()=>{
              const d=await api('podcast_search',{term:q});
              if(request!==showRequest||page!=='search'||scope!=='Podcasts'||term.trim()!==q)return;
              showResults=d?d.shows:false;
              draw();
            },300);
          }
        }
        if(has('iTunes podcast search')&&may('podcasts')){
          if(showResults===null)results.append(el('p',{className:'dim',role:'status',textContent:'Searching podcast shows…'}));
          else if(showResults.length)results.append(el('div',{},el('h2',{textContent:'Shows'}),el('div',{className:'grid stations'},showResults.map(showCard))));
          else results.append(el('p',{className:'dim',role:'status',textContent:showResults===false?'Podcast show search failed. Check the error message and try again.':'No podcast shows match.'}));
        }else results.append(el('p',{className:'dim',textContent:!has('iTunes podcast search')?'Add the iTunes podcast search provider in Settings > Metadata to search for shows.':'Podcast search is disabled by the server admin.'}));
        const x=pods.episodes.map(e=>{const feed=pods.feeds.find(f=>f.url===e.feed)?.title||'';return {e,feed,score:scoreTerm(q,e.title,feed)}})
          .filter(x=>x.score>0).sort((a,b)=>b.score-a.score||+(b.e.date||0)-+(a.e.date||0)).slice(0,100);
        if(x.length)results.append(el('div',{},el('h2',{textContent:'Subscribed episodes'}),...x.map(x=>episodeRow(x.e,x.feed))));
        else results.append(el('p',{className:'dim',textContent:'No subscribed episodes match.'}));
      }else{
        const ranked=S.songs.filter(s=>scope==='All music'||s.in_library)
          .map(s=>({s,score:scoreTerm(q,s.title,s.artist,s.album,s.genre)}))
          .filter(x=>x.score>0)
          .sort((a,b)=>b.score-a.score||(b.s.plays||0)-(a.s.plays||0)||(b.s.favourite|0)-(a.s.favourite|0)||a.s.title.localeCompare(b.s.title));
        const groups=new Map();
        for(const x of ranked){const k=x.s.song_key||x.s.id; const g=groups.get(k); if(!g||x.score>g.score) groups.set(k,x)}
        const list=[...groups.values()].sort((a,b)=>b.score-a.score).map(x=>x.s);
        results.append(songList(list,'No songs match.'));
        if(scope==='All music'){const more=remoteSongsBlock(q,()=>{if(page==='search')draw()});if(more)results.append(more)}
      }
    };
    const input=field('Search '+scope.toLowerCase(),{type:'search',value:term,id:'q',oninput(){term=this.value;draw()}});
    draw();
    return [el('h1',{textContent:'Search'}),el('div',{className:'bar'},input),chips(['Library','All music','Podcasts','Radio'],scope,x=>{scope=x;P.scope=x;pref();render();$('#q').focus()}),results];
  },
  more:()=>{
    const destinations={
      collection:['Collection','collection'],playlists:['Playlists','playlists'],radio:['Radio','radio'],charts:['Charts','charts'],
      insights:['Listening insights','analytics'],journal:['Listening journal','journal'],party:['Listening party','party'],social:['Social','social'],
      settings:['Settings','settings']
    };
    const group=(title,pages)=>pages.length?[el('h2',{textContent:title}),...pages.map(p=>{
      const [label,pic]=destinations[p];
      return el('button',{type:'button',className:'row',style:'width:100%',onclick:()=>go(p)},icon(pic),el('span',{className:'grow',textContent:label}));
    })]:null;
    const personal=['collection','playlists','radio','charts','insights','journal','party','social'].filter(p=>shown(p)||['insights','journal','party','social'].includes(p)).filter(p=>!(phone()&&p==='charts'));
    return [el('h1',{textContent:'More'}),group('Your music',personal),group('Account',['settings'])];
  }
};
