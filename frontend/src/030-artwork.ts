/* ---------- Artwork and colour ---------- */
function hue(text){let h=0;for(const c of text)h=(h*31+c.charCodeAt(0))%360;return h}
function art(key,id){
  const h=hue(key||'?'),box=el('div',{className:'art'},(key||'?').trim().charAt(0).toUpperCase());
  box.style.setProperty('--a1',`hsl(${h} 55% 52%)`);box.style.setProperty('--a2',`hsl(${(h+55)%360} 60% 32%)`);
  if(id)box.append(el('img',{src:'/art/'+id,alt:'',loading:'lazy',onerror(){this.remove()}}));
  return box;
}
let washFlip=false,washKey=null,artColors=null;
function paint(layer,c){layer.style.background=`radial-gradient(80% 70% at 12% 8%,${c[0]},transparent 70%),radial-gradient(70% 80% at 92% 22%,${c[1]},transparent 70%),radial-gradient(90% 80% at 55% 105%,${c[2]},transparent 70%)`}
function hueOf(css){
  const m=css.match(/^hsl\((\d+)/);if(m)return +m[1];
  const [r,g,b]=css.match(/\d+/g).map(Number),hi=Math.max(r,g,b),d=hi-Math.min(r,g,b);if(!d)return 14;
  return (Math.round(60*(hi===r?(g-b)/d:hi===g?(b-r)/d+2:(r-g)/d+4))+360)%360;
}
function wash(c){
  artColors=c||null;
  if(c)artHue=hueOf(c[0]);
  const a=$('#washA'),b=$('#washB'),n=$('#washC');
  if(!c||P.colour===false){washKey=null;[a,b,n].forEach(x=>x.classList.remove('on'));return}
  washFlip=!washFlip;const [on,off]=washFlip?[a,b]:[b,a];paint(on,c);paint(n,c);on.classList.add('on');off.classList.remove('on');n.classList.add('on');
  hueSend(c);
}
function colour(key,id,image){
  const src=id?'/art/'+id:image&&image.startsWith('https://')?'/api/remote_art?u='+encodeURIComponent(image):null;
  if(washKey===key+id+(image||''))return;washKey=key+id+(image||'');
  const h=hue(key||'?'),fallback=[`hsl(${h} 65% 55%)`,`hsl(${(h+45)%360} 65% 42%)`,`hsl(${(h+290)%360} 55% 45%)`];
  if(!src){wash(fallback);return}
  const img=new Image(),mine=washKey;
  img.onload=()=>{if(mine!==washKey)return;const c=document.createElement('canvas');c.width=c.height=12;const g=c.getContext('2d');g.drawImage(img,0,0,12,12);
    const px=(x,y)=>{const d=g.getImageData(x,y,1,1).data;return `rgb(${d[0]},${d[1]},${d[2]})`};wash([px(2,2),px(9,3),px(6,9)])};
  img.onerror=()=>{if(mine===washKey)wash(fallback)};img.src=src;
}
const LOOKS={backdrop:'plain',glass:'frosted',corners:'rounded',text:'normal',motion:'on',rows:'comfortable',listart:'on',grid:'medium',cover:'rounded',lyrics:'normal',lyricsStyle:'liquid',lyricsAlign:'center',lyricsBlur:'balanced',lyricsMotion:'flow',contrast:'off',controls:'normal'};
function theme(){
  const dark=P.theme==='dark'||(P.theme!=='light'&&matchMedia('(prefers-color-scheme: dark)').matches);
  const root=document.documentElement;root.dataset.theme=dark?'dark':'light';
  const colour=P.accent||systemAccent(),[r,g,b]=rgb(colour);
  root.style.setProperty('--accent',colour);
  LOOKS.contrast=matchMedia('(prefers-contrast: more)').matches?'high':'off';
  for(const [key,usual] of Object.entries(LOOKS))root.dataset[key]=P[key]??usual;
  root.style.setProperty('--on-accent',r*.299+g*.587+b*.114>150?'#17181c':'#fff');  // readable button text
}
const ORANGE='#d9532c';
function rgb(colour){const c=document.createElement('canvas').getContext('2d');c.fillStyle=colour;const v=c.fillStyle;return [1,3,5].map(i=>parseInt(v.slice(i,i+2),16))}
function systemAccent(){
  if(S.system_accent)return S.system_accent;
  if(!CSS.supports('color','AccentColor'))return ORANGE;
  const probe=document.body.appendChild(el('i',{style:'color:AccentColor'})),found=getComputedStyle(probe).color;probe.remove();
  return /^rgb\(/.test(found)?found:ORANGE;
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change',theme);
matchMedia('(prefers-contrast: more)').addEventListener('change',theme);
