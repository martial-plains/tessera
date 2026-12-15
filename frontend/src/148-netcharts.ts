/* ---------- Network charts: what listeners on connected servers are playing ---------- */
let chartTab=null,net={week:'this',scope:'global',genre:'',rising:false,data:null,opt:null,busy:false};
const chartKind=()=>S.server.federation==='on'?(chartTab||'network'):'apple';
const chartTabs=()=>S.server.federation==='on'?el('nav',{className:'bar',ariaLabel:'Chart source'},btn('Apple Music',()=>{chartTab='apple';render()},chartKind()==='apple'?'on':''),btn('Network',()=>{chartTab='network';render()},chartKind()==='network'?'on':'')):null;
async function loadNet(){
  if(net.busy)return;net.busy=true;
  const [d,o]=await Promise.all([api('network_chart',{week:net.week,scope:net.scope,genre:net.genre,rising:net.rising}),api('network_opt',{})]);
  net.busy=false;if(d){net.data=d;net.opt=o;net.at=Date.now();if(page==='charts')render()}
}
function networkCharts(){
  if(!net.data||net.week!==(net.data.last?'last':'this')||net.scope!==net.data.scope||net.genre!==net.data.genre||net.rising!==net.data.rising||Date.now()-net.at>30000){if(!net.busy)loadNet()}
  const d=net.data,wk=btn=>btn;
  const weeks=el('div',{className:'bar'},btn('This week',()=>{net.week='this';net.data=null;render()},net.week==='this'?'on':''),btn('Last week',()=>{net.week='last';net.data=null;render()},net.week==='last'?'on':''),btn('Rising',()=>{net.rising=!net.rising;net.data=null;render()},net.rising?'on':''));
  const pick=d?el('div',{className:'bar'},popup('Chart for',net.scope,d.scopes.map(x=>[x.id,x.name]),v=>{net.scope=v;net.genre='';net.data=null;render()}),popup('Genre',net.genre,[['','All genres'],...d.genres.map(g=>[g.name,g.name])],v=>{net.genre=v;net.data=null;render()})):null;
  const opt=net.opt?gpanel(null,setting('Include my plays','Only song counts are shared. Never your name, your history or when you played. A song needs '+net.opt.min_listeners+' or more listeners on a server before that server reports it, and no listener counts more than '+net.opt.user_cap+' plays of a song a week.',
    flip('Include my plays',net.opt.on,async v=>{const r=await api('network_opt',{on:v});if(r){net.opt=r;net.data=null;render()}}))):null;
  const head=[pageHead('charts','Charts','What people on connected Tessera servers are playing.'),chartTabs(),weeks,pick,opt];
  if(!d)return [head,el('p',{className:'dim',textContent:'Loading the chart…'})];
  const from=d.servers.length>1?'Counted from '+d.servers.join(', ')+'.':net.scope==='global'?'Only this server so far. Connect to other servers in Settings, Federation.':'Counted from '+(d.servers[0]||'no servers')+'.';
  const rows=d.tracks.map(c=>{const own=c.mine&&S.songs.find(s=>s.id===c.mine);
    return el('div',{className:'row'},el('b',{textContent:c.rank,style:'width:28px'}),el('div',{className:'grow'},el('div',{className:'name',textContent:c.title}),
      el('div',{className:'sub',textContent:[c.artist,c.plays+(c.plays===1?' play':' plays'),c.listeners+(c.listeners===1?' listener':' listeners'),c.servers>1?c.servers+' servers':'',c.gain!=null?(c.gain===c.plays?'New this week':'Up '+c.gain):''].filter(Boolean).join(' · ')})),
      own?btn('Play yours',()=>play(own,[own])):null)});
  return [head,el('p',{className:'dim',textContent:from+(d.updated?' Updated '+when(d.updated)+'.':'')}),
    rows.length?gpanel(null,rows):emptyState('charts','Nothing on the chart yet',net.rising?'Songs show up here when they gain plays on the week before.':'A song appears once '+d.min_listeners+' or more listeners who joined have played it '+(net.week==='last'?'last week.':'this week.'))];
}
