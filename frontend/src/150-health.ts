/* ---------- Library health and diagnostics ---------- */
let libraryHealth=null,diagnostics=null,diagnosticsRunning=false;
async function loadHealth(){libraryHealth=await api('admin_library_health',{});if(page==='intelligence')render()}
function healthCard(){
  if(!libraryHealth){loadHealth();return null}
  const h=libraryHealth;
  if(h.score==null)return gpanel('Library health',el('p',{className:'dim',textContent:'Add some music and a score appears here.'}));
  const tone=h.score>=90?'good':h.score>=75?'ok':h.score>=50?'warn':'bad';
  const bars=h.parts.map(p=>el('div',{className:'hpart'},
    el('div',{className:'hline'},el('b',{textContent:p.name}),el('span',{className:'dim',textContent:Math.round(p.score)+'%'})),
    el('div',{className:'hbar'},el('i',{className:p.score>=90?'good':p.score>=60?'warn':'bad',style:'width:'+p.score+'%'})),
    el('small',{className:'dim',textContent:p.detail}),p.fix?el('small',{className:'hfix',textContent:p.fix}):null));
  return [heading('Library health'),el('section',{className:'gpanel glass hcard'},
    el('div',{className:'hscore '+tone,role:'img','aria-label':'Library health '+h.score+' out of 100, '+h.grade},el('b',{textContent:h.score}),el('small',{textContent:'out of 100'})),
    el('div',{className:'hparts'},el('h2',{textContent:h.grade}),el('p',{className:'dim',textContent:'Across '+h.songs.toLocaleString(LOC())+' songs. Fixing the first item below helps most.'}),bars))];
}
async function runDiagnostics(){
  if(diagnosticsRunning)return;
  diagnosticsRunning=true;if(page==='diagnostics')render();
  diagnostics=await api('admin_diagnostics',{});diagnosticsRunning=false;if(page==='diagnostics')render();
}
function diagnosticsPage(){
  const head=(...a)=>pageHead('diagnostics','Diagnostics','Checks the database, music folders, services and settings, and says what to fix.',...a);
  if(!diagnostics&&!diagnosticsRunning)runDiagnostics();
  if(!diagnostics)return [head(),loadingTiles('Running checks…')];
  const d=diagnostics;
  const rows=d.checks.map(c=>el('li',{className:'dg '+c.status},el('span',{className:'dot '+(c.status==='ok'?'good':c.status==='fail'?'bad':'amber'),role:'img','aria-label':c.status==='ok'?'Passed':c.status==='fail'?'Failed':'Needs a look'}),
    el('div',{},el('b',{textContent:c.label}),el('small',{className:'dim',textContent:c.detail}))));
  return [head(btn(diagnosticsRunning?'Checking…':'Run again',runDiagnostics),btn('Copy report',()=>copyText(d.text,'Report copied'))),
    statTiles([['Passed',String(d.ok),''],['Need a look',String(d.warn),''],['Failed',String(d.fail),'']]),
    gpanel(null,el('ol',{className:'timeline dgl'},rows)),
    el('p',{className:'dim',textContent:'Last run '+when(d.ran)+'. The copied report has no passwords or tokens, so it is safe to paste into a bug report.'})];
}
