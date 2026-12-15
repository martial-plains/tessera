/* ---------- Versions and quality ---------- */
const MIME={MP3:'audio/mpeg',FLAC:'audio/flac',M4A:'audio/mp4; codecs="mp4a.40.2"',ALAC:'audio/mp4; codecs="alac"',AAC:'audio/aac',OGG:'audio/ogg',OPUS:'audio/ogg; codecs="opus"',WAV:'audio/wav',AIF:'audio/aiff',AIFF:'audio/aiff',WMA:'audio/x-ms-wma',MP4:'video/mp4',M4V:'video/mp4',MOV:'video/mp4',WEBM:'video/webm'};
const probe=document.createElement('video');
const isVideo=v=>['MP4','M4V','MOV','WEBM'].includes(v.format);
const playable=v=>probe.canPlayType(MIME[v.format]||'')!=='';
const label=v=>[v.format,v.lossless&&v.bits?v.bits+'-bit':'',v.lossless&&v.rate?v.rate/1000+' kHz':'',!v.lossless&&v.bitrate?Math.round(v.bitrate/1000)+' kbps':''].filter(Boolean).join(' ');
const where=v=>v.source||'your drive';
const rank=v=>[+!!v.lossless,v.bits||0,v.rate||0,v.bitrate||0];
const better=(a,b)=>{const x=rank(a),y=rank(b);for(let i=0;i<4;i++)if(x[i]!==y[i])return y[i]-x[i];return (a.source?1:0)-(b.source?1:0)};
function pick(s){
  const ok=s.versions.filter(playable);
  const pinned=ok.find(v=>v.id===s.pinned);if(pinned)return pinned;
  const audio=ok.filter(v=>!isVideo(v));
  if(P.quality==='save'){const small=audio.filter(v=>!v.lossless).sort((a,b)=>a.bitrate-b.bitrate);if(small.length)return small[0]}
  if(P.quality==='local'){const mine=audio.filter(v=>!v.source).sort(better);if(mine.length)return mine[0]}
  return audio.slice().sort(better)[0]||ok[0];
}
