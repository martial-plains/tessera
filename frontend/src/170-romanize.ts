/* ---------- Romanization and Learn mode for lyrics ---------- */
const ROMA={
  kana:Object.fromEntries('あa いi うu えe おo かka きki くku けke こko がga ぎgi ぐgu げge ごgo さsa しshi すsu せse そso ざza じji ずzu ぜze ぞzo たta ちchi つtsu てte とto だda ぢji づzu でde どdo なna にni ぬnu ねne のno はha ひhi ふfu へhe ほho ばba びbi ぶbu べbe ぼbo ぱpa ぴpi ぷpu ぺpe ぽpo まma みmi むmu めme もmo やya ゆyu よyo らra りri るru れre ろro わwa ゐi ゑe をo んn ゔvu'.split(' ').map(x=>[x[0],x.slice(1)])),
  hangulI:['g','kk','n','d','tt','r','m','b','pp','s','ss','','j','jj','ch','k','t','p','h'],
  hangulM:['a','ae','ya','yae','eo','e','yeo','ye','o','wa','wae','oe','yo','u','wo','we','wi','yu','eu','ui','i'],
  hangulF:['','k','k','k','n','n','n','t','l','k','m','l','l','l','p','l','m','p','p','t','t','ng','t','t','k','t','p','t'],
  cyr:Object.fromEntries('а:a б:b в:v г:g д:d е:e ё:yo ж:zh з:z и:i й:y к:k л:l м:m н:n о:o п:p р:r с:s т:t у:u ф:f х:kh ц:ts ч:ch ш:sh щ:shch ъ: ы:y ь: э:e ю:yu я:ya і:i ї:yi є:ye ґ:g'.split(' ').map(x=>x.split(':'))),
  grk:Object.fromEntries('α:a β:v γ:g δ:d ε:e ζ:z η:i θ:th ι:i κ:k λ:l μ:m ν:n ξ:x ο:o π:p ρ:r σ:s ς:s τ:t υ:y φ:f χ:ch ψ:ps ω:o'.split(' ').map(x=>x.split(':')))
};
function romanize(text){
  if(!text||/[㐀-鿿]/.test(text))return '';
  if(!/[぀-ヿ가-힯Ѐ-ӿͰ-Ͽ]/.test(text))return '';
  const chars=Array.from(text.replace(/[Ͱ-Ͽ]+/g,m=>m.normalize('NFD').replace(/[̀-ͯ]/g,'')));
  let out='',last='',pause=false;
  const put=s=>{if(pause&&s){s=(s.startsWith('ch')?'t':s[0])+s;pause=false}out+=s;last=s};
  for(const ch of chars){
    const code=ch.codePointAt(0),low=ch.toLowerCase();
    let k=code>=0x30a1&&code<=0x30f6?String.fromCodePoint(code-0x60):ch;
    if(code>=0xac00&&code<=0xd7a3){const n=code-0xac00;put(ROMA.hangulI[Math.floor(n/588)]+ROMA.hangulM[Math.floor(n%588/28)]+ROMA.hangulF[n%28]);continue}
    if(ROMA.kana[k]){put(ROMA.kana[k]);continue}
    if('ゃゅょ'.includes(k)&&last){const v={ゃ:'a',ゅ:'u',ょ:'o'}[k],base=last.slice(0,-1);out=out.slice(0,-last.length);put(['sh','ch','j'].includes(base)?base+v:base+'y'+v);continue}
    if('ぁぃぅぇぉ'.includes(k)&&last){const v='aiueo'['ぁぃぅぇぉ'.indexOf(k)],base=last.slice(0,-1);out=out.slice(0,-last.length);put((base||'w')+v);continue}
    if(k==='っ'||k==='ッ'){pause=true;continue}
    if(k==='ー'&&last){put(last.slice(-1));continue}
    const m=ROMA.cyr[low]??ROMA.grk[low];
    if(m!==undefined){put(ch!==low&&m?m[0].toUpperCase()+m.slice(1):m);continue}
    out+=ch;last=''; pause=false;
  }
  out=out.trim();return out&&out.toLowerCase()!==text.trim().toLowerCase()?out:'';
}
let romaOn=!!P.romanize,learn={on:false,loop:null,slow:false},romaCache=new Map();
const romaOf=l=>{if(!romaCache.has(l.text))romaCache.set(l.text,romanize(l.text));return romaCache.get(l.text)};
const romaShare=()=>lines.length?lines.filter(l=>romaOf(l)).length/lines.length:0;
function setLearnRate(){try{M.playbackRate=learn.on&&learn.slow?.8:1}catch{}}
function endLearn(){learn={on:false,loop:null,slow:false};setLearnRate()}
function paintRoman(){
  const box=$('#lines');if(!box||cur?.kind!=='song')return;
  box.querySelectorAll('.say').forEach((b,i)=>{
    b.querySelector('.rom')?.remove();
    const r=romaOn&&lines[i]?romaOf(lines[i]):'';
    if(r)b.append(el('span',{className:'rom',textContent:r}));
  });
}
function lookupLine(){
  const l=lines[Math.max(0,lineAt)];if(!l)return;
  const words=[...new Set(l.text.split(/[\s,.!?;:()"“”¿¡、。]+/).filter(w=>w.length>1&&!/\d/.test(w)))].slice(0,24);
  const open=url=>window.open(url,'_blank','noopener,noreferrer');
  sheet('Look up this line',el('p',{className:'learnline',textContent:l.text}),romaOf(l)?el('p',{className:'dim',textContent:romaOf(l)}):null,
    el('div',{className:'bar'},btn('Translate this line',()=>open('https://translate.google.com/?sl=auto&tl=en&op=translate&text='+encodeURIComponent(l.text)),'main')),
    words.length>1?[group('Words'),el('div',{className:'tags'},words.map(w=>el('a',{className:'tag',href:'https://en.wiktionary.org/wiki/'+encodeURIComponent(w.toLowerCase()),target:'_blank',rel:'noopener noreferrer',textContent:w})))]:null,
    el('p',{className:'dim',textContent:'Translate and Wiktionary open in a new tab, and only when you tap them. Nothing is sent otherwise.'}));
}
function drawLyricBar(){
  const side=$('#side2'),box=$('#lines');if(!side||!box)return;
  side.querySelectorAll('.lbar').forEach(x=>x.remove());
  if(cur?.kind!=='song'||!lines.length)return;
  const rows=[];
  const canRoma=romaShare()>=.3;
  const top=el('div',{className:'lrow'},canRoma?pill(romaOn?'Romanized':'Romanize',()=>{romaOn=!romaOn;P.romanize=romaOn;pref();paintRoman();drawLyricBar()}):null,
    pill(learn.on?'Learning':'Learn',()=>{learn.on?endLearn():learn.on=true;drawLyricBar()}));
  top.querySelectorAll('.pill').forEach(b=>b.setAttribute('aria-pressed',String(b.textContent==='Romanized'||b.textContent==='Learning')));
  if(canRoma&&romaOn)top.firstChild.classList.add('on');
  if(learn.on)top.lastChild.classList.add('on');
  rows.push(top);
  if(learn.on)rows.push(el('div',{className:'lrow learnrow'},
    pill(learn.loop?'Repeating line':'Repeat line',()=>{
      if(learn.loop){learn.loop=null}else{const i=Math.max(0,lineAt);learn.loop={t:lines[i].t,end:lines[i+1]?lines[i+1].t:lines[i].t+8}}
      drawLyricBar()}),
    pill(learn.slow?'Speed 0.8×':'Slow down',()=>{learn.slow=!learn.slow;setLearnRate();drawLyricBar()}),
    pill('Look up',lookupLine)));
  const bar=el('div',{className:'lbar'},rows);
  bar.querySelectorAll('.learnrow .pill').forEach((b,i)=>{if((i===0&&learn.loop)||(i===1&&learn.slow))b.classList.add('on')});
  side.insertBefore(bar,box);
}
function learnTick(t){
  if(learn.loop&&!scrubbing&&t>=learn.loop.end-.05&&t>=learn.loop.t)seekTo(learn.loop.t);
}
