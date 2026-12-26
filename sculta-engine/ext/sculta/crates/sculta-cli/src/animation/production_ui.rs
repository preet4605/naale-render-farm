//! Accessible local take review and explicitly draft-only editor. No upload/remote dependencies.
use super::production_project::Production;
use serde_json::{json, Value};
fn for_script(v: Value) -> Result<String, String> {
    Ok(serde_json::to_string(&v)
        .map_err(|e| format!("E_UI_SCHEMA {e}"))?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029"))
}
pub fn page(p: &Production, cues: &Value) -> Result<String, String> {
    let inspection = p.shots.iter().map(|s| s.report()).collect::<Vec<_>>();
    let ac=p.action_cuts();
    let limits=p.dialogue.iter().map(|l| {
       let length=super::production_sound::line_span(l).unwrap_or(0).div_ceil(2000) as u32;
       let [from,to]=if l.id=="kept_it" {[ac[0],ac[0]+106]}else{[ac[1],ac[1]+64]};
       [from,to.saturating_sub(length)]
    }).collect::<Vec<_>>();
    let payload = for_script(json!({"project":p,"cues":cues,"cameras":inspection,"line_limits":limits,"rejoin_frame":p.rejoin_frame()}))?;
    Ok(REVIEW.replacen("__SCULTA_PAYLOAD__", &payload, 1))
}

const REVIEW: &str = r####"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; media-src 'self' file:; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'">
<title>The Closing Key · Production Review</title>
<style>
:root{color-scheme:dark;font:16px system-ui,sans-serif;background:#151a1d;color:#f1eddf}
body{max-width:72rem;margin:auto;padding:clamp(12px,4vw,46px)}
h1{font:700 clamp(2rem,5vw,3.4rem) Georgia,serif;margin:.22em 0}.k{color:#ddb97e;letter-spacing:.12em;text-transform:uppercase;font-size:.7rem}
p{line-height:1.55} .layout{display:grid;grid-template-columns:minmax(0,1.65fr) minmax(16rem,1fr);gap:1rem}
@media(max-width:760px){.layout{grid-template-columns:1fr}}
.panel{border:1px solid #4c5657;background:#202a2d;padding:1rem;border-radius:6px}
.view{background:#060809;aspect-ratio:16/9;display:grid;place-items:center;border:1px solid #5e615d}
.view img{display:block;width:100%;height:100%;object-fit:contain}
.controls{display:flex;gap:.45rem;align-items:center;flex-wrap:wrap;margin:.7rem 0}
button,input,select,textarea{font:inherit}input[type=range]{width:100%;min-height:1.5rem}.line{display:flex;justify-content:space-between;gap:.5rem;margin:.5rem 0}
button{padding:.42rem .68rem;border:1px solid #6b7169;border-radius:4px;background:#2b393c;color:#f9f0db;cursor:pointer}
button.primary{background:#dbbd86;color:#152029}button:focus-visible,input:focus-visible,textarea:focus-visible,select:focus-visible{outline:3px solid #fff0a9;outline-offset:2px}
input[type=number]{width:5rem}textarea{width:100%;box-sizing:border-box;background:#111a1c;color:#f5e7c8;border:1px solid #778582}
.small{font-size:.85rem;color:#d1d5ce}h2{font-size:1.17rem;margin:.2rem 0 .7rem}.rail{display:flex;gap:.4rem;flex-wrap:wrap}.pill{font-size:.72rem;color:#dbbd86}
</style></head><body>
<div class="k">Sculta Pro · native sequence review</div><h1>The Closing Key</h1>
<p class="small">Unreviewed by the renderer. The source take, cut, lights and camera are immutable in a hesitation retake; a separate reviewer decides quality.</p>
<main class="layout">
<section aria-label="Play and inspect the native cut">
<div class="view"><img id="picture" src="frames/f00000.png" alt="Native animation frame"></div>
<audio id="mix" src="audio.wav" preload="metadata"></audio>
<div class="controls"><button id="play" class="primary">Play with sound</button><button id="back">Previous frame</button><button id="next">Next frame</button><span id="read" class="small">Frame 0</span></div>
<label for="frame" class="small">Frame / sample-clock scrub</label><input type="range" id="frame" min="0" value="0">
<div class="rail" id="shots" aria-label="Jump to a shot"></div><p id="detail" class="small"></p>
<div id="voice" class="small" aria-live="polite"></div>
</section>
<section class="panel" aria-label="Agent-facing studio controls">
<h2>Draft a protected retake</h2>
<div class="line"><label for="pause">Extra hesitation (frames)</label><input type="number" id="pause" min="1" max="11" value="8" step="1"></div>
<button id="make">Generate request for the CLI</button>
<p id="decision" class="small">Only the release and its linked Foley may move.</p>
<label for="request" class="small">Copy this request into a JSON file</label>
<textarea id="request" rows="4" readonly></textarea>
<hr>
<h2>Separate authoring copy</h2>
<p class="small">These edits start a new review, not a retake of approved footage. The offline reviewer makes no file or project changes.</p>
<p id="planWarn" class="small" aria-live="polite"></p>
<div class="line"><label for="travel">Walk distance (m)</label><input id="travel" type="number" required min="2" max="3.6" step="any"></div>
<div class="line"><label for="warm">Tungsten warmth</label><input id="warm" type="number" required min="0" max="1" step="any"></div>
<div class="line"><label for="ambient">Ambient fill</label><input id="ambient" type="number" required min="0.35" max="2" step="any"></div>
<div class="line"><label for="threshold">Door spill</label><input id="threshold" type="number" required min="0" max="2" step="any"></div>
<div class="line"><label for="look">Current shot field of view</label><input id="look" type="number" required min="18" max="95" step="any"></div>
<div class="line"><label for="aperture">Current shot aperture</label><input id="aperture" type="number" required min="1.2" max="22" step="any"></div>
<label class="small"><input id="dust" type="checkbox"> Dust in window beam</label>
<div id="linePlans" aria-label="Dialogue timing and mix"></div>
<div class="controls"><button id="plan">Generate authoring JSON</button></div>
<label for="authorCopy" class="small">Copy this plan into a new JSON file</label>
<textarea id="authorCopy" rows="4" readonly></textarea>
</section>
</main>
<script>
'use strict';
const d=__SCULTA_PAYLOAD__;
const p=d.project;
const g=x=>document.getElementById(x);
const audio=g('mix'), frame=g('frame'), picture=g('picture');
const fps=p.fps;
let cursor=-1, raf=0, currentShot=-1;
frame.max=String(p.frame_count-1);
g('travel').value=String(p.travel_m);g('warm').value=String(p.lighting.tungsten);g('dust').checked=p.lighting.dust;
g('ambient').value=String(p.lighting.ambient);g('threshold').value=String(p.lighting.threshold);
const dialogueControls=p.dialogue.map((line,index)=>{
  const timing=d.line_limits[index];
  const make=(caption,name,value,min,max)=>{
    const row=document.createElement('div');row.className='line';
    const label=document.createElement('label');
    const input=document.createElement('input');input.id=name+index;input.type='number';input.required=true;
    input.min=String(min);input.max=String(max);input.step='1';input.value=String(value);
    label.htmlFor=input.id;label.textContent=caption;row.append(label,input);g('linePlans').append(row);return input;
  };
  return {at:make(line.speaker+' begins (frame)','lineAt',line.at,timing[0],timing[1]),
    level:make(line.speaker+' gain (%)','lineLevel',line.gain_percent,50,150)};
});
const file=n=>'frames/f'+String(n).padStart(5,'0')+'.png';
const buffer=new Map();
function preload(n){
  for(let f=n;f<Math.min(p.frame_count,n+9);f++){
    if(!buffer.has(f)){const cache=new Image();cache.src=file(f);buffer.set(f,cache);}
  }
  for(const key of buffer.keys())if(key<n-2||key>n+12)buffer.delete(key);
}
function show(n){
  n=Math.max(0,Math.min(p.frame_count-1,n));
  if(n===cursor)return;
  cursor=n; picture.src=file(n);frame.value=String(n);preload(n);
  const i=p.shots.findIndex(s=>s.start<=n&&n<s.end);
  if(currentShot!==i){currentShot=i;g('look').value=String(p.shots[i].path.fov);g('aperture').value=String(p.shots[i].path.fstop);}
  const s=p.shots[i];
  g('read').textContent='Frame '+n+' · '+(n/fps).toFixed(3)+' s';
  g('detail').textContent=s.id+' / '+d.cameras[i].family.replaceAll('_',' ')+' · '+d.cameras[i].world_path_m.toFixed(2)+' m. '+s.purpose;
  const t=Math.round(n*48000/fps);
  const candidates=(d.cues.cues||[]).filter(x=>x.kind==='dialogue'&&x.onset_sample<=t&&t<x.end_sample_exclusive);
  g('voice').textContent=candidates.map(c=>'Dialogue · '+c.id+' · sample '+c.onset_sample).join('  ');
}
function seek(n){
  n=Math.max(0,Math.min(p.frame_count-1,Number(n)));
  if(Number.isFinite(audio.duration))audio.currentTime=n/fps;show(n);
}
function sync(){show(Math.floor(audio.currentTime*fps));if(!audio.paused)raf=requestAnimationFrame(sync);}
audio.onplay=()=>{g('play').textContent='Pause';cancelAnimationFrame(raf);sync();};
audio.onpause=()=>{g('play').textContent='Play with sound';cancelAnimationFrame(raf);};
audio.onended=()=>seek(p.frame_count-1);
g('play').onclick=()=>{if(audio.paused){if(audio.ended)seek(0);audio.play().catch(()=>{g('voice').textContent='Audio could not be played here. Open the rendered mix or phone video separately.';});}
else audio.pause();};
g('back').onclick=()=>{audio.pause();seek(cursor-1);};
g('next').onclick=()=>{audio.pause();seek(cursor+1);};
frame.oninput=()=>{audio.pause();seek(frame.value);};
for(const s of p.shots){const b=document.createElement('button');b.textContent=s.id; b.onclick=()=>{audio.pause();seek(s.start);};g('shots').append(b);}
g('make').onclick=()=>{
 const a=Number(g('pause').value);
 if(!Number.isInteger(a)||a<1||a>11||p.release_frame+a+26>d.rejoin_frame){g('decision').textContent='Not enough idle hold for that request; no drafting.';g('request').value='';return;}
 g('request').value=JSON.stringify({scope:'handoff.release',expected_revision:p.revision,delay_frames:a},null,2);
 g('decision').textContent='Draft only. Apply with: sculta animation production apply PROJECT.json REQUEST.json --out RETAKE.json';
};
g('plan').onclick=()=>{
 g('authorCopy').value='';g('planWarn').textContent='';
 const invalid=()=>{g('planWarn').textContent='No authoring draft: enter every required value within range.';};
 for(const x of ['travel','warm','ambient','threshold','look','aperture']) if(!g(x).reportValidity()){invalid();return;}
 for(const c of dialogueControls)if(!c.at.reportValidity()||!c.level.reportValidity()){invalid();return;}
 const q=JSON.parse(JSON.stringify(p));q.revision=1;
 q.travel_m=Number(g('travel').value);q.lighting.tungsten=Number(g('warm').value);q.lighting.dust=g('dust').checked;
 q.lighting.ambient=Number(g('ambient').value);q.lighting.threshold=Number(g('threshold').value);
 const lens=q.shots[currentShot].path, baseFov=Number(g('look').value);
 if(baseFov!==lens.fov){
   const nextEnd=lens.end_fov+(baseFov-lens.fov);
   if(nextEnd<18||nextEnd>95){g('planWarn').textContent='This edit would push the ending lens beyond its valid range.';return;}
   lens.fov=baseFov;lens.end_fov=nextEnd;
 }
 lens.fstop=Number(g('aperture').value);
 q.dialogue.forEach((line,i)=>{line.at=Number(dialogueControls[i].at.value);line.gain_percent=Number(dialogueControls[i].level.value);});
 g('authorCopy').value=JSON.stringify(q,null,2);
};
show(0);
</script></body></html>"####;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_payload_never_breaks_out_of_script() {
        let mut p = Production::fixture("visual </script><bad>");
        p.shots[1].purpose = "arrow < and &".into();
        let h = page(&p, &json!({"cues":[]})).unwrap();
        assert_eq!(h.matches("</script>").count(), 1);
        assert!(!h.contains("<bad>") && h.contains("\\u003cbad"));
        assert!(h.contains("handoff.release"));
        assert!(h.contains("draft a protected retake") || h.contains("Draft a protected retake"));
    }
}
