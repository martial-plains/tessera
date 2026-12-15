/* ---------- Plugins: Hue lights and the MCP server (Music Assistant's plugin ideas, built in) ---------- */
function hueSend(c){
  if(!c||!c[0]||!has('Hue lights'))return;
  setTimeout(()=>{
    if(typeof M==='undefined'||!M||M.paused)return;
    try{
      const cv=document.createElement('canvas');cv.width=cv.height=1;const x=cv.getContext('2d');x.fillStyle=c[0];x.fillRect(0,0,1,1);
      const d=x.getImageData(0,0,1,1).data;quiet('hue_color',{rgb:[d[0],d[1],d[2]]});
    }catch{}
  },1500);
}
async function hueSheet(){
  const d=await api('hue_info',{});
  if(!d)return;
  if(!d.connected){
    const host=input('Bridge address','192.168.1.20','');
    sheet('Hue lights',
      el('p',{className:'dim',textContent:'Your lights take on the colours of the cover that is playing. Press the round button on top of the Hue bridge, then choose Pair.'}),
      labelled(host),
      el('div',{className:'bar'},btn('Pair',async()=>{const k=await api('hue_pair',{host:host.value});if(!k)return;if(await act('hue_save',{host:host.value,key:k.key})){toast('Paired with the bridge');hueSheet()}},'main')));
    return;
  }
  const chosen=new Set(d.lights.filter(l=>l.on).map(l=>l.id));
  const draw=()=>sheet('Hue lights',
    el('p',{className:'dim',textContent:'Choose the lights that follow the music. Colours change while a song plays.'}),
    d.lights.map(l=>{
      const sw=el('span',{className:'switch'},el('i'));sw.setAttribute('role','switch');sw.setAttribute('aria-checked',String(chosen.has(l.id)));sw.setAttribute('aria-label',l.name);
      return el('button',{type:'button',className:'item',onclick:async()=>{chosen.has(l.id)?chosen.delete(l.id):chosen.add(l.id);await api('hue_choose',{lights:[...chosen]});draw()}},el('span',{className:'grow'},el('span',{textContent:l.name})),sw)}),
    d.lights.length?null:el('p',{className:'dim',textContent:'The bridge has no colour lights.'}),
    el('div',{className:'bar'},btn('Remove Hue lights',async()=>{if(confirm('Remove Hue lights?')&&await act('hue_remove',{})){shut();toast('Removed Hue lights')}})));
  draw();
}
function mcpPanel(){
  const on=has('MCP server');
  return [heading('AI assistants'),
    card(setting('MCP server',on?'On. Assistants sign in with a full-access token':'Lets an AI assistant look up songs and plays',
      flipSwitch('MCP server',on,async v=>{if(await act('mcp_set',{value:v}))toast(v?'MCP server is on':'MCP server is off')}))),
    on?gpanel(null,el('p',{className:'dim',textContent:'Point the assistant at this address and give it a token from Create token above:'}),el('code',{textContent:location.origin+'/api/mcp'}),
      el('p',{className:'dim',textContent:'It can search songs, see a song’s details and read the token owner’s recent plays. It cannot change anything.'})):null];
}
function flipSwitch(name,on,fn){const b=el('button',{type:'button',className:'switch',onclick:()=>fn(!on)},el('i'));b.setAttribute('role','switch');b.setAttribute('aria-checked',String(on));b.setAttribute('aria-label',name);return b}
