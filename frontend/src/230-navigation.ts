/* ---------- Navigation ---------- */
const startPage=()=>!P.start||P.start==='library'?'home':P.start;
function address(){
  const parts=[page,...(page==='settings'?spath:arg!=null?[arg]:[])];
  const hash='#/'+parts.map(encodeURIComponent).join('/');
  if(location.hash!==hash)history[location.hash?'pushState':'replaceState'](null,'',hash);
}
function readAddress(){
  editing=null;
  let parts=[];try{parts=location.hash.slice(2).split('/').map(decodeURIComponent)}catch{}
  if(parts[0]==='library')parts=['lib','added'];
  page=Object.hasOwn(PAGES,parts[0])||parts[0]==='settings'?parts[0]:startPage();
  spath=page==='settings'?parts.slice(1):[];
  arg=page==='settings'||parts[1]===undefined?null:page==='playlist'?Number(parts[1]):parts[1];
}
addEventListener('popstate',()=>{if($('#app').hidden)return;readAddress();shut();closeNow();if(page==='podcasts'||page==='feed')watchPods();render()});
const cap=s=>s[0].toUpperCase()+s.slice(1);
const motionOn=()=>!matchMedia('(prefers-reduced-motion:reduce)').matches && document.documentElement.dataset.motion!=='off';
function go(p,a,dir=0){
  editing=null;
  if(p==='library'){p='lib';a='added'}
  if(p==='settings'){spath=[];about=null}
  if(p==='search'&&page!=='search')scope=page==='podcasts'||page==='feed'?'Podcasts':page==='radio'?'Radio':P.scope||'Library';
  page=p;arg=a??null;if(p==='podcasts')watchPods();render();
  const main=document.querySelector('main');
  main.scrollTo({top:0,behavior:motionOn()?'smooth':'auto'});
  if(motionOn()){
    const view=$('#view');
    view.getAnimations().forEach(animation=>animation.cancel());
    view.animate([{opacity:0,transform:`translate3d(0,${dir<0?-14:14}px,0) scale(.99)`,filter:'blur(3px)'},{opacity:1,transform:'none',filter:'blur(0)'}],
      {duration:360,easing:'cubic-bezier(.2,.8,.2,1)'});
  }
  if(p==='search')$('#q').focus();
}
function navButton(p,label=cap(p)){return el('button',{type:'button',className:'nav'+(page===p?' on':''),onclick:()=>go(p),ariaCurrent:page===p?'page':null},icon(p),label)}
function render(){
  if($('#app').hidden||document.querySelector('.dragging'))return;
  const playlistNav=l=>el('button',{type:'button',className:'nav'+(page==='playlist'&&arg===l.id?' on':''),onclick:()=>go('playlist',l.id)},icon('playlists'),el('span',{className:'clip',textContent:l.name}));
  const intelligenceNav=el('button',{type:'button',className:'nav'+(page==='intelligence'?' on':''),onclick:()=>go('intelligence'),ariaCurrent:page==='intelligence'?'page':null},icon('intelligence'),el('span',{className:'clip',textContent:'Music intelligence'}));
  const adminNav=(p,label,iconName)=>el('button',{type:'button',className:'nav'+(page===p?' on':''),onclick:()=>go(p),ariaCurrent:page===p?'page':null},icon(iconName),el('span',{className:'clip',textContent:label}));
  const side=$('#side'),at=side.scrollTop;
  side.replaceChildren(
    navButton('search'),
    el('h3',{textContent:'Browse'}),
    ...['home','discover','charts','collection','radio','podcasts'].filter(p=>p==='home'||p==='charts'||shown(p)).map(p=>navButton(p)),
    navButton('insights','Listening insights'),navButton('journal','Listening journal'),navButton('party','Listening party'),navButton('social','Social'),
    ...sideLibrary(),
    el('h3',{textContent:'Playlists'}),
    el('button',{type:'button',className:'nav'+(page==='playlists'?' on':''),onclick:()=>go('playlists')},icon('playlists'),'All playlists'),
    ...S.playlists.map(playlistNav),
    el('h3',{textContent:'Account'}),
    navButton('settings')
  );
  side.scrollTop=at;
  const more=['more','collection','playlists','radio','charts','insights','journal','party','social','settings'];
  const tabs=[
    ['home','Home','home',()=>go('home'),page==='home'],
    ['library','Library','library',()=>go('lib','added'),page==='lib'],
    ['discover','Discover','discover',()=>go('discover'),page==='discover'],
    ['podcasts','Podcasts','podcasts',()=>go('podcasts'),page==='podcasts'||page==='feed'],
    ['more','More','more',()=>go('more'),more.includes(page)]
  ].filter(([id])=>id==='home'||id==='library'||id==='more'||shown(id));
  $('#tabs').replaceChildren(...tabs.map(([id,label,pic,open,active])=>el('button',{
    type:'button',className:active?'on':'',onclick:open,ariaCurrent:active?'page':null,'aria-label':label
  },icon(pic),el('span',{className:'tl',textContent:label}))));
  if(page==='settings'){$('#view').dataset.page=page;drawSettings();return}
  address();
  const a=document.activeElement;
  if(a&&a.tagName==='INPUT'&&a.type!=='range'&&a.type!=='checkbox'&&a.type!=='color'&&$('#view').contains(a)&&$('#view').dataset.page===page)return;
  $('#view').dataset.page=page;
  $('#view').replaceChildren(...[PAGES[page]()].flat(4).filter(Boolean));
  const title=$('#view > h1')||$('#view > .dhead > h1'),picture=page==='lib'?libName(arg)?.[2]||'clock':{album:'album',artist:'user',playlist:'playlists',feed:'podcasts'}[page]||page;
  if(title&&ICON[picture]){title.className='ic';title.prepend(icon(picture))}
}
addEventListener('submit',()=>document.activeElement?.blur(),true);
$('#round').append(icon('search'));$('#round').onclick=()=>go('search');
