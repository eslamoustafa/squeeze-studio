import {messages} from './i18n.js';
const $=id=>document.getElementById(id),api=window.studio;
const boot=api.boot||{};
let language=boot.language||'en',theme=boot.themeChoice||'system',accent=boot.accent||'green',reduceMotion=!!boot.reduceMotion,autoCompress=true,fullMode=false,lastStats={id:null,out:null},formats=[],items=[],current=null,selected=new Set(),busy=false,importing=false,userPresets=[],advanced={},rotation=0,flopped=false,previewToken=0,zoom=1,pan={x:0,y:0},activeSignature='',toastTimer,autoTimer,queueTimer,view='wipe';
const autoPending=new Set();
const defaults={format:'webp',quality:82,lossless:false,resizeEnabled:false,resizeWidth:'',resizeHeight:'',aspectLock:true,enlarge:false,kernel:'lanczos3',targetEnabled:false,targetKB:200,quantize:false,colors:256,dither:1,grayscale:false,background:'#ffffff',subsampling:'420',firstFrame:false,suffix:'-squeezed',autoQuality:false,trim:false,flatten:false,metadata:'strip',sizes:'',preset:'balanced',pdfPreset:'balanced',pdfQuality:75,pdfPpi:'200',pdfGray:false,pdfStrip:true,psdHistory:true,psdZip:true,psdPreview:false,videoPreset:'balanced',videoTarget:25,videoHeight:'1080',videoCodec:'h264',videoQuality:45,videoStart:'',videoEnd:'',videoRotate:false,videoFps:'0',videoAudio:'aac128',videoGpu:true,rotation:0,flopped:false,advanced:{}};
const fieldIds=['format','quality','lossless','resizeEnabled','resizeWidth','resizeHeight','aspectLock','enlarge','kernel','targetEnabled','targetKB','quantize','colors','dither','grayscale','background','subsampling','firstFrame','suffix','autoQuality','trim','flatten','metadata','sizes','preset','pdfPreset','pdfQuality','pdfPpi','pdfGray','pdfStrip','psdHistory','psdZip','psdPreview','videoPreset','videoTarget','videoHeight','videoFps','videoAudio','videoGpu','videoCodec','videoQuality','videoStart','videoEnd','videoRotate'];
const t=key=>messages[language]?.[key]||messages.en[key]||key;
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const icon=name=>`<i class="ic" style="--i:url(icons/${name}.svg)"></i>`;
function bytes(n){if(n===null||n===undefined)return'—';if(n<1024)return n+' B';const k=n<1048576?1024:1048576;return(n/k).toLocaleString('en',{maximumFractionDigits:n/k<10?2:1})+(k===1024?' KB':' MB');}
const calm=()=>reduceMotion||matchMedia('(prefers-reduced-motion: reduce)').matches;
// Native names, so everyone can find their own language.
const LANGS=[['en','English','English'],['ar','العربية','Arabic'],['es','Español','Spanish'],['fr','Français','French'],['de','Deutsch','German'],['pt','Português','Portuguese'],['it','Italiano','Italian'],['ru','Русский','Russian'],['tr','Türkçe','Turkish'],['zh','中文（简体）','Chinese, Simplified'],['ja','日本語','Japanese'],['ko','한국어','Korean'],['hi','हिन्दी','Hindi'],['id','Bahasa Indonesia','Indonesian'],['fa','فارسی','Persian']];
const RTL=['ar','fa'];const isRtl=()=>RTL.includes(language);
const darkQuery=matchMedia('(prefers-color-scheme: dark)');
function resolvedTheme(){return theme==='system'?(darkQuery.matches?'dark':'light'):theme;}
function applyLook(){const h=document.documentElement,r=resolvedTheme();h.dataset.theme=r==='amoled'?'dark':r;h.classList.toggle('amoled',r==='amoled');h.dataset.accent=accent;h.classList.toggle('calm-ui',reduceMotion);api.appearance(r==='amoled'?'dark':r);syncSettingsDialog();}
function syncSettingsDialog(){
  for(const b of document.querySelectorAll('[data-theme-choice]'))b.setAttribute('aria-checked',String(b.dataset.themeChoice===theme));
  for(const b of document.querySelectorAll('[data-accent-choice]'))b.setAttribute('aria-checked',String(b.dataset.accentChoice===accent));
  for(const b of document.querySelectorAll('[data-lang]'))b.setAttribute('aria-checked',String(b.dataset.lang===language));
  $('reduceMotion').checked=reduceMotion;$('autoCompress').checked=autoCompress;}
function hideToast(){const el=$('toast');if(el.hidden)return;el.classList.add('leaving');toastTimer=setTimeout(()=>{el.hidden=true;el.classList.remove('leaving');},180);}
function notify(message,error=false,click){const el=$('toast');clearTimeout(toastTimer);el.classList.remove('leaving');el.textContent=message;el.classList.toggle('error',error);if(!el.hidden){el.style.animation='none';void el.offsetWidth;el.style.animation='';}el.hidden=false;el.onclick=click||null;el.style.cursor=click?'pointer':'default';toastTimer=setTimeout(hideToast,error?8000:4000);}
// Sheets leave faster than they arrive and accelerate out.
function closeDialog(d){if(!d.open||d.classList.contains('closing'))return;if(calm()){d.close();return;}d.classList.add('closing');setTimeout(()=>{d.classList.remove('closing');d.close();},160);}
for(const d of document.querySelectorAll('dialog'))d.addEventListener('cancel',e=>{e.preventDefault();closeDialog(d);});
// Theme and language swap in one frame under a short cross-fade, with every other transition held.
function switchLook(change){const html=document.documentElement;html.classList.add('switching');const done=()=>requestAnimationFrame(()=>html.classList.remove('switching'));if(document.startViewTransition&&!calm()&&!document.querySelector('dialog[open]')){const t=document.startViewTransition(change);t.ready.catch(()=>{});t.updateCallbackDone.catch(()=>{});t.finished.catch(()=>{}).finally(done);}else{change();done();}}
function syncRange(){$('quality').style.setProperty('--v',(Number($('quality').value)-1)/99*100+'%');}
// Counters step every frame and land on the real value.
function countTo(el,from,to,format){cancelAnimationFrame(el._raf);if(calm()||from===to){el.textContent=format(to);return;}const start=performance.now();const step=now=>{const k=Math.min(1,(now-start)/520),e=1-Math.pow(1-k,4);el.textContent=format(from+(to-from)*e);if(k<1)el._raf=requestAnimationFrame(step);};el._raf=requestAnimationFrame(step);}
function state(){const s={};for(const id of fieldIds){const e=$(id);s[id]=e.type==='checkbox'?e.checked:e.type==='number'||e.type==='range'?e.value===''?'':Number(e.value):e.value;}return{...s,rotation,flopped,advanced};}
function options(){const s=state();return{format:s.format,quality:Number(s.quality),lossless:s.lossless,resize:{enabled:s.resizeEnabled,width:Number(s.resizeWidth)||undefined,height:Number(s.resizeHeight)||undefined,fit:s.aspectLock?'inside':'fill',kernel:s.kernel,enlarge:s.enlarge},rotate:rotation,flop:flopped,targetKB:s.targetEnabled?Number(s.targetKB)||1:undefined,targetSimilarity:s.autoQuality&&!s.targetEnabled?0.995:undefined,trim:s.trim,flatten:s.flatten,metadata:s.metadata,quantize:s.quantize,colors:s.colors,dither:s.dither,grayscale:s.grayscale,background:s.background,subsampling:s.subsampling,firstFrame:s.firstFrame,advanced:advanced[s.format]||{}};}
const pdfIds=['pdfPreset','pdfQuality','pdfPpi','pdfGray','pdfStrip'];
const pdfPresets={balanced:{pdfQuality:75,pdfPpi:'200',pdfGray:false},quality:{pdfQuality:88,pdfPpi:'300',pdfGray:false},small:{pdfQuality:62,pdfPpi:'150',pdfGray:false},keep:{}};
function pdfOptions(){const s=state();return{quality:Number(s.pdfQuality),maxPpi:Number(s.pdfPpi),grayscale:s.pdfGray,strip:s.pdfStrip,lossless:s.pdfPreset==='keep'};}
const isPdf=i=>i?.kind==='pdf';
const isPsd=i=>i?.format==='psd';
const isVideo=i=>i?.kind==='video';
const videoIds=['videoPreset','videoTarget','videoHeight','videoFps','videoAudio','videoGpu','videoCodec','videoQuality','videoStart','videoEnd','videoRotate'];
const videoPresets={balanced:45,quality:70,small:35,web:40};
function videoOptions(){
  const s=state();
  return {preset:s.videoPreset,codec:s.videoCodec,quality:s.videoPreset==='size'?undefined:s.videoQuality,
    targetMB:s.videoPreset==='size'?s.videoTarget:undefined,maxHeight:Number(s.videoHeight),fps:Number(s.videoFps),
    audio:s.videoAudio,gpu:s.videoGpu,start:Number(s.videoStart),end:Number(s.videoEnd),rotate:s.videoRotate};
}
function syncVideo(){
  const size=$('videoPreset').value==='size',hevc=$('videoCodec').value==='hevc';
  $('videoQualityRow').hidden=size;$('videoTargetRow').hidden=!size;
  $('videoQualityValue').value=$('videoQuality').value;
  $('videoQuality').style.setProperty('--v',($('videoQuality').value-1)/99*100+'%');
  $('videoHint').textContent=t(hevc?'hevcHint':'videoNote');
  $('videoGpu').disabled=hevc;if(hevc)$('videoGpu').checked=true;
  for(const b of document.querySelectorAll('[data-mb]'))b.setAttribute('aria-pressed',String(b.dataset.mb?b.dataset.mb===$('videoTarget').value:!['8','25','50'].includes($('videoTarget').value)));
}
function videoPreset(){
  const preset=$('videoPreset').value;
  if(videoPresets[preset])$('videoQuality').value=videoPresets[preset];
  $('videoHeight').value=['balanced','small','web'].includes(preset)?'1080':'0';
  $('videoFps').value=preset==='web'?'30':'0';
}
const clock=s=>{s=Math.round(s||0);return Math.floor(s/60)+':'+String(s%60).padStart(2,'0');};
function psdOptions(){const s=state();return{history:s.psdHistory,zip:s.psdZip,dropComposite:s.psdPreview};}
// Images and PDFs have separate settings, so changing one never marks the other out of date.
function signature(kind){return kind==='video'?'video:'+JSON.stringify(videoOptions()):kind==='pdf'?'pdf:'+JSON.stringify(pdfOptions()):kind==='psd'?'psd:'+JSON.stringify(psdOptions()):JSON.stringify(options());}
const sigOf=i=>signature(isPsd(i)?'psd':i?.kind);
function fresh(item){return item?.result&&item.resultSig===sigOf(item);}
function applyState(s){for(const id of fieldIds){if(!(id in s))continue;const e=$(id);if(e.type==='checkbox')e.checked=!!s[id];else e.value=s[id]??'';}advanced=structuredClone(s.advanced||{});rotation=s.rotation||0;flopped=!!s.flopped;$('qualityNumber').value=$('quality').value;syncRange();$('rotationValue').textContent=rotation+'°';$('flipBtn').setAttribute('aria-pressed',String(flopped));renderAdvanced();syncSettings();}
// Trim and rotation apply to this batch only, never to a future import or CLI run.
function persist(){api.preferences({language,theme,accent,reduceMotion,autoCompress,settings:{...state(),videoStart:'',videoEnd:'',videoRotate:false},presets:userPresets,lastOptions:{...options(),pdf:pdfOptions(),psd:psdOptions(),video:{...videoOptions(),start:0,end:0,rotate:false},filename:$('suffix').value}}).then(r=>{if(r?.error)console.warn(r.error);});}
function translate(){
  document.documentElement.lang=language;document.documentElement.dir=isRtl()?'rtl':'ltr';document.documentElement.classList.toggle('rtl',isRtl());
  for(const e of document.querySelectorAll('[data-t]'))e.textContent=t(e.dataset.t);
  for(const e of document.querySelectorAll('[data-tip]')){e.title=t(e.dataset.tip);e.setAttribute('aria-label',t(e.dataset.tip));}
  for(const id of ['queuePanel','queueBody'])$(id).setAttribute('aria-label',t('yourImages'));
  $('selectAll').setAttribute('aria-label',t('selectFiles'));
  renderUpdate();
  $('beforeImage').alt=t('originalView');$('afterImage').alt=t('outputView');renderAdvanced();syncSettings();renderQueue();renderStats();
}
function syncSettings(){
  syncPdf();syncVideo();
  const format=$('format').value,f=formats.find(f=>f.id===format),lossless=$('lossless').checked;
  $('losslessRow').hidden=!f?.lossless;
  $('qualityField').hidden=lossless||['png','png-native','bmp'].includes(format);
  $('targetEnabled').disabled=lossless||['png','png-native','bmp'].includes(format);
  if($('targetEnabled').disabled)$('targetEnabled').checked=false;
  $('autoQuality').disabled=$('targetEnabled').disabled;if($('autoQuality').disabled)$('autoQuality').checked=false;
  $('quantize').disabled=lossless;$('grayscale').disabled=lossless;
  if(lossless){$('quantize').checked=false;$('grayscale').checked=false;}
  $('resizeBadge').textContent=$('resizeEnabled').checked?($('resizeWidth').value||t('auto'))+' × '+($('resizeHeight').value||t('auto')):t('original');
  $('rotationValue').textContent=rotation+'°';$('flipBtn').setAttribute('aria-pressed',String(flopped));
  for(const id of ['resizeWidth','resizeHeight','aspectLock','enlarge','kernel'])$(id).disabled=!$('resizeEnabled').checked;
  $('targetKB').disabled=!$('targetEnabled').checked;
  for(const id of ['colors','dither'])$(id).disabled=!$('quantize').checked;
  for(const input of $('advancedFields').querySelectorAll('input[data-advanced]'))input.disabled=lossless&&['near_lossless','photonNoiseIso','lossyPalette','lossyModular'].includes(input.dataset.advanced);
}
const optionLimits={method:[0,6],sns_strength:[0,100],filter_strength:[0,100],filter_sharpness:[0,7],filter_type:[0,1],partitions:[0,3],segments:[1,4],pass:[1,10],preprocessing:[0,7],autofilter:[0,1],partition_limit:[0,100],alpha_compression:[0,1],alpha_filtering:[0,2],alpha_quality:[0,100],image_hint:[0,3],emulate_jpeg_size:[0,1],thread_level:[0,1],low_memory:[0,1],near_lossless:[0,100],use_delta_palette:[0,1],use_sharp_yuv:[0,1],target_size:[0,150000000],target_PSNR:[0,100],cqAlphaLevel:[-1,63],denoiseLevel:[0,50],tileColsLog2:[0,6],tileRowsLog2:[0,6],speed:[0,10],subsample:[0,3],sharpness:[0,7],tune:[0,1],smoothing:[0,100],color_space:[1,3],quant_table:[0,8],trellis_loops:[1,10],chroma_subsample:[0,2],chroma_quality:[0,100],level:[0,6],effort:[1,9],epf:[-1,3],decodingSpeedTier:[0,4],photonNoiseIso:[0,10000],sns:[0,100],uv_mode:[0,3],csp_type:[0,3],error_diffusion:[0,100]};
const optionLabels={method:['Encoding effort','جهد الضغط'],sns_strength:['Spatial noise shaping','توزيع التفاصيل'],filter_strength:['Filter strength','قوة الفلتر'],filter_sharpness:['Filter sharpness','حدة الفلتر'],alpha_quality:['Alpha quality','جودة الشفافية'],progressive:['Progressive rendering','عرض تدريجي'],optimize_coding:['Optimize Huffman coding','تحسين ترميز هوفمان'],baseline:['Baseline JPEG','JPEG أساسي'],arithmetic:['Arithmetic coding','ترميز حسابي'],auto_subsample:['Automatic chroma sampling','اختيار الألوان تلقائيًا'],cqAlphaLevel:['Alpha quantizer (−1 = auto)','تكميم الشفافية (−1 تلقائي)'],speed:['Encoding speed (higher = faster)','سرعة الضغط (الأعلى أسرع)'],level:['Optimization level','مستوى التحسين'],effort:['Encoding effort','جهد الضغط'],near_lossless:['Near-lossless quality','جودة شبه بدون فقد'],use_sharp_yuv:['Sharp YUV conversion','تحويل YUV حاد'],lossyPalette:['Lossy palette','لوحة ألوان مع فقد'],lossyModular:['Lossy modular mode','وضع معياري مع فقد'],epf:['Edge preserving filter (−1 = auto)','فلتر الحواف (−1 تلقائي)'],decodingSpeedTier:['Decoding speed tier','مستوى سرعة الفتح'],photonNoiseIso:['Photon noise ISO','ضوضاء فوتونية ISO']};
function renderAdvanced(){
  const f=formats.find(f=>f.id===$('format').value);if(!f)return;
  const omit=new Set(['quality','lossless','exact','cqLevel','show_compressed']);
  $('advancedFields').replaceChildren();let count=0;
  for(const [key,def] of Object.entries(f.options||{})){
    if(omit.has(key))continue;count++;const value=advanced[f.id]?.[key]??def;
    const label=optionLabels[key]?.[language==='ar'?1:0]||key.replace(/_/g,' ').replace(/([a-z])([A-Z])/g,'$1 $2');
    const row=document.createElement('label');row.className=typeof def==='boolean'?'check-row':'field';
    const input=document.createElement('input');input.type=typeof def==='boolean'?'checkbox':'number';input.dataset.advanced=key;input.setAttribute('aria-label',label);
    if(typeof def==='boolean')input.checked=value;else{input.value=value;const [min,max]=optionLimits[key]||[0,100];input.min=min;input.max=max;input.step=key==='error_diffusion'?'0.1':'1';}
    const text=document.createElement('span');text.textContent=label;
    if(typeof def==='boolean')row.append(input,text);else row.append(text,input);$('advancedFields').append(row);
    input.addEventListener('change',()=>{advanced[f.id]??={};if(input.type==='checkbox')advanced[f.id][key]=input.checked;else{input.value=Math.max(Number(input.min),Math.min(Number(input.max),Number(input.value)||0));advanced[f.id][key]=Number(input.value);}changed(true);});
  }
  if(!count){const p=document.createElement('small');p.textContent=t('noAdvanced');$('advancedFields').append(p);}
}
function scheduleAuto(ids,delay=450){if(!autoCompress)return;for(const id of ids)autoPending.add(id);clearTimeout(autoTimer);autoTimer=setTimeout(drainAuto,delay);}
function drainAuto(){if(busy||importing)return;const ids=[...autoPending].filter(id=>items.some(i=>i.id===id));autoPending.clear();if(ids.length)run(ids);}
function changed(custom=true){if(custom)$('preset').value='custom';syncSettings();renderStats();renderQueue();persist();const c=items.find(i=>i.id===current);if(c&&!isPdf(c)&&!isPsd(c)&&!isVideo(c))scheduleAuto([current]);}
function pdfChanged(custom=true){if(custom)$('pdfPreset').value='custom';syncPdf();renderStats();renderQueue();persist();if(isPdf(items.find(i=>i.id===current)))scheduleAuto([current]);}
function renderPresets(){const selectedValue=$('preset').value;for(const o of [...$('preset').options])if(o.value.startsWith('user-'))o.remove();for(const p of userPresets){const o=new Option(p.name,p.id);$('preset').append(o);}$('preset').value=selectedValue;$('deletePreset').hidden=!selectedValue.startsWith('user-');}
function setPreset(id){
  const preset={balanced:{quality:82},quality:{quality:94,subsampling:'444'},small:{quality:60,format:'avif'},lossless:{format:'webp',quality:100,lossless:true},web:{format:'webp',quality:80,resizeEnabled:true,resizeWidth:1920,resizeHeight:1920},
    portfolio:{format:'webp',quality:90,subsampling:'444',resizeEnabled:true,resizeWidth:2560,resizeHeight:2560},
    behance:{format:'jpeg',quality:90,subsampling:'444',resizeEnabled:true,resizeWidth:1400,resizeHeight:''},
    dribbble:{format:'jpeg',quality:90,subsampling:'444',resizeEnabled:true,resizeWidth:1600,resizeHeight:1200},
    instagram:{format:'jpeg',quality:90,subsampling:'444',resizeEnabled:true,resizeWidth:1080,resizeHeight:1350},
    under1mb:{format:'webp',quality:85,targetEnabled:true,targetKB:1000},looksSame:{format:'webp',quality:82,autoQuality:true}}[id];
  const s=preset?{...defaults,...preset,preset:id}:userPresets.find(p=>p.id===id)?.settings;
  if(s){const now=state();applyState({...s,...Object.fromEntries([...pdfIds,...videoIds].map(k=>[k,now[k]])),preset:id});}$('deletePreset').hidden=!id.startsWith('user-');changed(false);
}
function resultIds(){return items.filter(i=>i.result&&i.resultSig===sigOf(i)).map(i=>i.id);}
function scheduleQueue(){if(queueTimer)return;queueTimer=setTimeout(()=>{queueTimer=null;renderQueue();renderStats();},80);}
function meterFill(i){if(i?.status==='processing'&&isVideo(i))return i.progress||0;const r=i?.result;return r&&i.bytes?Math.min(1,r.bytes/i.bytes).toFixed(4):'0';}
function rowMarkup(i,sig){
  const r=i.result,isFresh=r&&i.resultSig===sigOf(i);let status=i.status==='done'&&!isFresh?'changed':i.status||'ready';
  if(status==='done'&&r?.keptOriginal)status='optimized';
  const title=esc(i.error||r?.warnings?.join('\n')||t(status)),larger=r&&r.bytes>i.bytes;
  const badge=status==='processing'?(isVideo(i)?Math.round((i.progress||0)*100)+'%':'<span class="spinner"></span>'):status==='queued'?esc(t('queued')):status==='error'?icon('circle-alert')+esc(t('error')):r?'<span class="q-saved'+(larger?' larger':'')+(status==='changed'?' stale':'')+'">'+(r.savings<0?'+':'−')+Math.abs(r.savings)+'%</span>':'';
  return '<li class="queue-row'+(i.id===current?' current':'')+'" data-id="'+i.id+'" title="'+esc(i.name)+'  '+describe(i)+'">'
   +'<input type="checkbox" data-select="'+i.id+'" '+(selected.has(i.id)?'checked':'')+' aria-label="'+esc(t('file')+' '+i.name)+'" '+(busy?'disabled':'')+'>'
   +(isVideo(i)?'<span class="thumb video-thumb">'+(i.thumbnail?'<img alt="" src="'+esc(i.thumbnail)+'">':icon('play'))+'<time>'+clock(i.seconds)+'</time></span>':isPdf(i)?'<span class="thumb doc-thumb">'+icon('file-text')+'</span>':'<img class="thumb" src="'+esc(i.thumbnail)+'" alt="">')
   +'<div class="file-cell"><strong>'+esc(i.name)+'</strong><div class="q-meta'+(r&&bytes(i.bytes).split(' ')[1]===bytes(r.bytes).split(' ')[1]?' same':'')+'"><span class="q-orig">'+bytes(i.bytes).replace(/ (\S+)$/,'<span class="u"> $1</span>')+'</span><span class="q-out">'+(r?bytes(r.bytes):'')+'</span></div></div>'
   +'<div class="q-side"><span class="status-pill '+status+'" title="'+title+'">'+badge+'</span><div class="row-actions"><button class="icon-button" data-save="'+i.id+'" title="'+esc(t('saveFile'))+'" aria-label="'+esc(t('saveFile'))+'" '+(!isFresh||busy?'disabled':'')+'>'+icon('download')+'</button><button class="icon-button" data-remove="'+i.id+'" title="'+esc(t('removeImage'))+'" aria-label="'+esc(t('removeImage'))+'" >'+icon('x')+'</button></div></div>'
   +'<div class="q-meter byte-meter'+(larger?' larger':'')+'" style="--fill:'+meterFill(i)+'"><span></span></div></li>';
}
function renderQueue(){
  const sig=signature();
  $('shell').classList.toggle('no-items',!items.length);
  $('imageCount').textContent=items.length;$('queueEmpty').hidden=items.length>0;
  $('clearAll').disabled=busy||importing||!items.length;$('compressSelected').disabled=busy||importing||!selected.size;$('compressAll').disabled=busy||importing||!items.length;
  // Keep row and checkbox nodes stable while workers report progress. Replacing
  // the whole list can otherwise swallow a click between pointerdown and up.
  const incoming=document.createElement('ul');incoming.innerHTML=items.map(i=>rowMarkup(i,sig)).join('');
  const body=$('queueBody'),existing=new Map([...body.children].map(row=>[row.dataset.id,row]));
  let entering=0;
  for(const next of [...incoming.children]){
    const row=existing.get(next.dataset.id);
    if(!row){if(!calm()){next.classList.add('enter');next.style.setProperty('--d',Math.min(entering++,8)*33+'ms');next.addEventListener('animationend',()=>next.classList.remove('enter'),{once:true});}body.append(next);continue;}
    existing.delete(next.dataset.id);row.className=next.className+(row.classList.contains('enter')?' enter':'');row.title=next.title;
    const checkbox=row.children[0],nextCheckbox=next.children[0];
    checkbox.checked=nextCheckbox.checked;checkbox.disabled=nextCheckbox.disabled;checkbox.setAttribute('aria-label',nextCheckbox.getAttribute('aria-label'));
    for(let n=1;n<next.children.length;n++)if(row.children[n].outerHTML.replace(' pop','')!==next.children[n].outerHTML){
      // A finished result lands from slightly oversize, once.
      const clone=next.children[n].cloneNode(true),saved=clone.querySelector('.q-saved');
      if(saved&&row.children[n].querySelector('.spinner')&&!calm()){saved.classList.add('pop');saved.addEventListener('animationend',()=>saved.classList.remove('pop'),{once:true});}
      row.children[n].replaceWith(clone);
    }
  }
  for(const row of existing.values())row.remove();
  $('selectAll').checked=items.length>0&&items.every(i=>selected.has(i.id));$('selectAll').indeterminate=selected.size>0&&selected.size<items.length;$('selectAll').disabled=busy;
}
function renderStats(){
  const sig=signature(),i=items.find(i=>i.id===current),r=i?.result,isFresh=i?.result&&i.resultSig===sigOf(i),ready=items.filter(i=>i.result&&i.resultSig===sigOf(i)),larger=!!(r&&r.bytes>i.bytes);
  if(!i){$('pdfView').hidden=true;$('videoView').hidden=true;$('videoSettings').hidden=true;$('imageSettings').hidden=false;$('pdfSettings').hidden=true;$('psdSettings').hidden=true;$('stage').classList.remove('pdf-mode');}
  const saveLabel=t(isPdf(i)?'savePdf':isVideo(i)?'saveVideo':'saveImage');
  $('saveCurrent').querySelector('[data-t]').textContent=saveLabel;
  $('saveCurrent').setAttribute('aria-label',saveLabel);
  $('resultBar').hidden=!i;$('stageHud').hidden=!i||isPdf(i)||isVideo(i);$('currentName').textContent=i?.name||'';$('currentDimensions').textContent=i?describe(i):'';
  // When a result arrives for the image on screen, the new size counts down from the original.
  const outKey=r?r.bytes+':'+r.duration:null,arriving=!!(i&&r&&lastStats.id===i.id&&lastStats.out!==outKey);lastStats={id:i?.id??null,out:outKey};
  $('originalSize').textContent=i?bytes(i.bytes):'—';
  if(arriving){countTo($('outputSize'),i.bytes,r.bytes,v=>bytes(Math.round(v)));countTo($('savedSize'),0,Math.abs(r.savings),v=>Math.round(v)+'% '+t(r.savings<0?'larger':'smaller'));}
  else{cancelAnimationFrame($('outputSize')._raf);cancelAnimationFrame($('savedSize')._raf);$('outputSize').textContent=r?bytes(r.bytes):'—';$('savedSize').textContent=r?Math.abs(r.savings)+'% '+t(r.savings<0?'larger':'smaller'):'—';}$('savedSize').classList.toggle('larger',larger);
  $('similarityValue').textContent=r?.similarity!=null?r.similarity+'%':'—';$('similarityFigure').hidden=!i||isPdf(i)||isVideo(i);
  $('byteMeter').className='byte-meter'+(larger?' larger':'')+(r?'':' empty');$('byteMeter').style.setProperty('--fill',meterFill(i));
  $('saveCurrent').disabled=!isFresh||busy;
  $('previewStatus').textContent=i?(i.status==='processing'?t('processing')+(i.progress!=null?' '+Math.round(i.progress*100)+'%':''):i.status==='error'?t('error'):r?(isFresh?t(r.keptOriginal?'optimized':'done'):t('changed')):''):'';
  $('previewStatus').title=i?.error||r?.warnings?.join('\n')||'';
  for(const id of ['saveFolder','downloadZip','saveBeside'])$(id).disabled=!ready.length||busy;
  if(!busy){
    if(ready.length){const saved=ready.reduce((a,i)=>a+i.bytes-i.result.bytes,0);$('summaryText').innerHTML=esc(ready.length+' '+t(ready.length===1?'oneReady':'allReady'))+(saved>0?(isRtl()?'، ':', ')+'<b>'+esc(bytes(saved))+'</b> '+esc(t('totalSaved')):'');}
    else $('summaryText').textContent=items.length?t('queueTotal')+' '+bytes(items.reduce((a,b)=>a+b.bytes,0)):'';
  }
  $('stage').classList.toggle('has-output',!!r);
  const efficient=isVideo(i)&&isFresh&&!larger&&r.savings<10;
  $('resultNotice').hidden=!larger&&!efficient;
  $('resultNotice').querySelector('span').textContent=efficient?t('efficient'):larger?t(r.extension==='png'?'pngLarger':'outputLarger'):'';
  $('useWebP').hidden=!larger||r.extension==='webp'||isPdf(i)||isVideo(i);
}
function describe(i){return isVideo(i)?i.width+' × '+i.height+' · '+clock(i.seconds):isPdf(i)?i.pages+' '+t(i.pages===1?'page':'pages'):i.width+' × '+i.height+' px';}
function syncPdf(){const s=state(),keep=s.pdfPreset==='keep';$('pdfQualityValue').textContent=s.pdfQuality;$('pdfQuality').style.setProperty('--v',(s.pdfQuality-10)/90*100+'%');
  for(const id of ['pdfQualityField','pdfPpiRow','pdfGrayRow'])$(id).classList.toggle('row-off',keep);for(const id of ['pdfQuality','pdfPpi','pdfGray'])$(id).disabled=keep;}
function showMode(){const it=items.find(i=>i.id===current),pdf=isPdf(it),psd=isPsd(it),vid=isVideo(it);$('imageSettings').hidden=pdf||psd||vid;$('videoSettings').hidden=!vid;$('videoView').hidden=!vid;$('videoTargetRow').hidden=$('videoPreset').value!=='size';$('psdSettings').hidden=!psd;$('pdfSettings').hidden=!pdf;$('pdfView').hidden=!pdf;$('stage').classList.toggle('pdf-mode',pdf||vid);}
function setBusy(value){busy=value;$('settingsScroll').classList.toggle('settings-disabled',value);$('reset').disabled=value;$('compressAll').hidden=value;$('cancelBtn').hidden=!value;$('progressTrack').hidden=!value;for(const id of ['addFiles','addFolder','browse','pasteBtn'])$(id).disabled=value||importing;renderQueue();renderStats();}
// Decode large previews off-screen, then swap, so the compressed side never flashes blank.
// Huge images show a screen-sized copy; full resolution loads once zoom needs more pixels.
const afterUrl=item=>(fullMode?item.result.full:item.result.url)+'?v='+item.result.duration+'-'+item.result.bytes;
async function showAfter(item){
  if(isVideo(item)){$('videoAfter').dataset.start=item.result.start||0;const url=item.result.full+'?v='+item.result.duration+'-'+item.result.bytes;if($('videoAfter').dataset.url!==url){$('videoAfter').dataset.url=url;$('videoAfter').src=url;}$('videoWaiting').hidden=true;return;}
  if(isPdf(item)){const url=item.result.full+'?v='+item.result.duration+'-'+item.result.bytes+'#view=FitH';if($('pdfAfter').dataset.url!==url){$('pdfAfter').dataset.url=url;$('pdfAfter').src=url;}$('pdfWaiting').hidden=true;return;}
  const url=afterUrl(item),image=$('afterImage');if(image.dataset.url===url)return;
  const first=!image.dataset.url,next=new Image();next.src=url;await next.decode().catch(()=>{});
  if(current!==item.id||!item.result||url!==afterUrl(item))return;
  if(first&&!calm()){image.classList.add('arriving');image.src=url;image.dataset.url=url;requestAnimationFrame(()=>requestAnimationFrame(()=>image.classList.remove('arriving')));}
  else{image.src=url;image.dataset.url=url;}
}
function displayScale(item,w,h){const image=$('beforeImage');return Math.min(image.clientWidth/w,image.clientHeight/h)*zoom*devicePixelRatio;}
async function ensureResolution(){
  const i=items.find(i=>i.id===current);if(!i||fullMode)return;
  const r=i.result,needs=displayScale(i,i.width,i.height)>(i.screenScale||1)*1.02||(r&&displayScale(i,r.width,r.height)>(r.screenScale||1)*1.02);if(!needs)return;
  fullMode=true;const token=previewToken,pre=new Image();pre.src=i.originalFull;await pre.decode().catch(()=>{});
  if(token!==previewToken)return;$('beforeImage').src=i.originalFull;if(i.result)showAfter(i);
}
async function choose(id){
  const i=items.find(i=>i.id===id);if(!i)return;$('videoAfter').pause();current=id;const token=++previewToken;fullMode=false;stopZoom();zoom=1;pan={x:0,y:0};applyZoom();delete $('afterImage').dataset.url;renderQueue();renderStats();$('queueBody').querySelector('li.current')?.scrollIntoView({block:'nearest'});
  $('emptyState').hidden=true;showMode();
  if(isPdf(i)){$('imageView').hidden=true;$('stageLoading').hidden=true;if(!i.originalUrl){const r=await api.preview(id);if(r.error){notify(r.error,true);return;}i.originalUrl=r.url;}if(token!==previewToken)return;
    $('pdfBefore').src=i.originalUrl+'#view=FitH';delete $('pdfAfter').dataset.url;$('pdfAfter').src='about:blank';$('pdfWaiting').hidden=false;if(i.result)showAfter(i);renderStats();if(i.result&&!fresh(i)&&i.status!=='error')scheduleAuto([id],0);return;}
  if(isVideo(i)){$('imageView').hidden=true;$('stageLoading').hidden=true;const b=$('videoBefore'),a=$('videoAfter');b.removeAttribute('src');a.removeAttribute('src');delete a.dataset.url;b.load();a.load();$('videoPercent').textContent='';
    if(!i.originalUrl){const r=await api.preview(id);if(r.error){notify(r.error,true);return;}i.originalUrl=r.url||'';i.poster=r.poster;}if(token!==previewToken)return;
    b.poster=a.poster=i.poster||'';if(i.originalUrl){b.src=i.originalUrl;}$('videoWaiting').hidden=false;if(i.result)showAfter(i);renderStats();return;}
  $('imageView').hidden=false;$('stageLoading').hidden=false;
  if(!i.originalUrl){$('stageLoading').hidden=false;const r=await api.preview(id);if(r.error){if(token===previewToken){$('stageLoading').hidden=true;notify(r.error,true);}return;}i.originalUrl=r.url;i.originalFull=r.full;i.screenScale=r.screenScale;}
  if(token!==previewToken)return;$('beforeImage').src=i.originalUrl;
  if(i.result)showAfter(i);
  await $('beforeImage').decode().catch(()=>{});if(token!==previewToken)return;
  $('stageLoading').hidden=true;renderStats();if(i.result&&!fresh(i)&&i.status!=='error')scheduleAuto([id],0);
}
async function importImages(method,files){
  if(busy||importing)return;importing=true;for(const id of ['addFiles','addFolder','browse','pasteBtn'])$(id).disabled=true;renderQueue();notify(t('importing'));
  try{const r=method==='paste'?await api.paste():method==='clipboard'?await readClipboard():method==='drop'?await api.dropFiles():method==='folder'?await api.pickFolder():await api.pickFiles([t('allSupported'),t('stillFiles'),t('videos')]);if(r?.error)notify(r.error==='Wait for compression to finish before adding files.'?t('waitFiles'):r.error,true);else if(!r?.cancelled){if(r.errors?.length)notify(t('failedImport')+': '+r.errors.map(x=>x.name+' — '+(x.error==='Queue limit is 2000 files.'?t('limitFiles'):x.error)).slice(0,3).join('\n'),true);else notify(r.items?.length?t(method==='paste'||method==='clipboard'?'pasted':'importDone')+': '+r.items.length:t('noImages'));}}
  catch(error){notify(error.message,true);}
  finally{importing=false;for(const id of ['addFiles','addFolder','browse','pasteBtn'])$(id).disabled=busy;renderQueue();drainAuto();}
}
async function run(ids){
  if(busy||importing||!ids.length)return;if(!$('format').value)return;
  if(ids.some(id=>isVideo(items.find(i=>i.id===id)))){
    const o=videoOptions();
    if(!$('videoStart').validity.valid||!$('videoEnd').validity.valid||($('videoEnd').value!==''&&o.end<=o.start)){
      $('videoMore').open=true;notify(t('invalidTrim'),true);return;
    }
    if(o.preset==='size'&&(!o.targetMB||!$('videoTarget').reportValidity())){$('videoTarget').focus();return;}
  }
  for(const id of ids)autoPending.delete(id);activeSignature={img:signature(),pdf:signature('pdf'),psd:signature('psd'),video:signature('video')};setBusy(true);$('progressFill').style.setProperty('--p',0);
  try{const r=await api.process(ids,{...options(),pdf:pdfOptions(),psd:psdOptions(),video:videoOptions()});if(r?.error)notify(r.error,true);}catch(e){notify(e.message,true);}finally{setBusy(false);drainAuto();}
}
async function save(kind,ids){
  const ready=ids.filter(id=>fresh(items.find(i=>i.id===id)));if(!ready.length){notify(t('saveUnavailable'),true);return;}
  const sizes=$('sizes').value.split(/[^0-9]+/).map(Number).filter(n=>n>=16);
  const r=await api.save(kind,ready,$('suffix').value,sizes,options());if(r?.error)notify(r.error,true);else if(!r.cancelled)notify(t(kind==='beside'?'besideDone':'savedFiles')+': '+r.count+(r.skipped?'\n'+t('besideSkipped')+': '+r.skipped:'')+'\n'+t('revealHint'),false,()=>api.reveal());
}
async function remove(ids){const r=busy&&ids.length===1?await api.cancelItem(ids[0]):await api.remove(ids);if(r?.error){notify(r.error,true);return;}items=items.filter(i=>!ids.includes(i.id));for(const id of ids){selected.delete(id);autoPending.delete(id);}if(ids.includes(current)){$('videoAfter').pause();current=null;if(items.length)await choose(items[0].id);else{++previewToken;$('emptyState').hidden=false;$('imageView').hidden=true;}}renderQueue();renderStats();}
// Zoom eases toward its target every frame (exponential settle: fast start, long soft landing)
// and keeps the image point under the pointer fixed. Images are promoted only while moving.
let zoomFrame=0,lastFrame=0,settleTimer,zoomTarget=1,anchor={px:0,py:0,ix:0,iy:0};
function setMoving(){$('stage').classList.add('moving');clearTimeout(settleTimer);settleTimer=setTimeout(()=>{$('stage').classList.remove('moving');ensureResolution();},140);}
function stopZoom(){cancelAnimationFrame(zoomFrame);zoomFrame=0;zoomTarget=zoom;}
function anchorAt(at){let px=0,py=0;if(at){const pane=view==='split'?[$('beforePane'),$('afterClip')].find(p=>{const b=p.getBoundingClientRect();return at.clientX>=b.left&&at.clientX<=b.right;})||$('stage'):$('stage'),b=pane.getBoundingClientRect();px=at.clientX-b.left-b.width/2;py=at.clientY-b.top-b.height/2;}anchor={px,py,ix:(px-pan.x)/zoom,iy:(py-pan.y)/zoom};}
function zoomTo(z,at){zoomTarget=Math.max(.05,Math.min(64,z));anchorAt(at);if(calm()){zoom=zoomTarget;pan={x:anchor.px-anchor.ix*zoom,y:anchor.py-anchor.iy*zoom};clampPan();applyZoom();setMoving();return;}if(!zoomFrame){lastFrame=performance.now();zoomFrame=requestAnimationFrame(stepZoom);}}
function stepZoom(now){
  const dt=Math.min(48,now-lastFrame),k=1-Math.exp(-dt/70);lastFrame=now;
  zoom=Math.exp(Math.log(zoom)+Math.log(zoomTarget/zoom)*k);if(Math.abs(Math.log(zoomTarget/zoom))<.002)zoom=zoomTarget;
  pan={x:anchor.px-anchor.ix*zoom,y:anchor.py-anchor.iy*zoom};clampPan();applyZoom();setMoving();
  zoomFrame=zoom===zoomTarget?0:requestAnimationFrame(stepZoom);
}
function applyZoom(){const transform=`translate(${pan.x}px,${pan.y}px) scale(${zoom})`;for(const id of ['beforeImage','afterImage'])$(id).style.transform=transform;$('stage').classList.toggle('zoomed',zoom>1.001);const item=items.find(i=>i.id===current),image=$('beforeImage'),fit=item?Math.min(image.clientWidth/item.width,image.clientHeight/item.height):1;$('zoomFit').textContent=zoom===1?t('fit'):Math.round(zoom*fit*100)+'%';}
function clampPan(){const s=$('stage').getBoundingClientRect(),w=view==='split'?s.width/2:s.width,mx=Math.max(0,w*(zoom-1)/2),my=Math.max(0,s.height*(zoom-1)/2);pan={x:Math.max(-mx,Math.min(mx,pan.x)),y:Math.max(-my,Math.min(my,pan.y))};}
// Zoom around the pointer: keep the image point under it fixed on screen.
function changeZoom(factor,at){zoomTo((zoomFrame?zoomTarget:zoom)*factor,at);}
function fitScale(){const i=items.find(i=>i.id===current),image=$('beforeImage');return i?Math.min(image.clientWidth/i.width,image.clientHeight/i.height):1;}
function updateWipe(){const v=$('wipeRange').value;$('afterClip').style.clipPath=view==='split'?'none':`inset(0 0 0 ${v}%)`;$('wipeLine').style.left=v+'%';$('wipeLine').setAttribute('aria-valuenow',v);}
api.onEvent(async e=>{
  if(e.type==='imported'){if(items.some(i=>i.id===e.item.id))return;items.push(e.item);selected.add(e.item.id);if(autoCompress)autoPending.add(e.item.id);scheduleQueue();if(!current)choose(e.item.id);}
  if(e.type==='import-complete')scheduleAuto([],0);
  if(e.type==='item'){
    if(e.item.error==='Invalid trim'){e.item.error=t('invalidTrim');notify(e.item.error,true);}
    const old=items.find(i=>i.id===e.item.id);if(!old)return;Object.assign(old,e.item);if(e.item.result)old.resultSig=activeSignature[isPdf(old)?'pdf':isPsd(old)?'psd':isVideo(old)?'video':'img'];if(old.status!=='processing')delete old.progress;
    scheduleQueue();if(current===old.id&&old.result)showAfter(old);
  }
  if(e.type==='confirm-close'){const d=$('closeDialog');if(!d.open){d.showModal();$('keepOpen').focus();}return;}
  if(e.type==='item-progress'){const it=items.find(i=>i.id===e.id);if(it&&it.status==='processing'){
    it.progress=e.progress;
    const row=$('queueBody').querySelector('[data-id="'+it.id+'"]');
    const pill=row?.querySelector('.status-pill.processing');
    if(pill){pill.textContent=Math.round(e.progress*100)+'%';row.querySelector('.q-meter').style.setProperty('--fill',e.progress);}
    if(current===it.id){$('videoPercent').textContent=Math.round(e.progress*100)+'%';renderStats();}}}
  if(e.type==='watched'){if(e.error)notify(e.name+' — '+e.error,true);else notify(t('watchedDone')+': '+e.name+'  '+bytes(e.originalBytes)+' → '+bytes(e.bytes),false,()=>api.reveal(e.path));}
  if(e.type==='progress'){$('progressFill').style.setProperty('--p',e.done/e.total);$('summaryText').textContent=t('processing')+' '+e.done+' '+t('of')+' '+e.total;}
  if(e.type==='complete'){setBusy(false);const failed=items.filter(i=>i.status==='error');if(e.cancelled||failed.length)notify(t(e.cancelled?'processingStopped':'processingDone')+(failed.length?': '+failed.length+' '+t('error'):''),failed.length>0);if(current){const i=items.find(i=>i.id===current);if(i?.result?.targetMet===false)notify(t('targetMiss'),true);}}
});
$('addFiles').onclick=$('browse').onclick=()=>importImages('files');$('addFolder').onclick=()=>importImages('folder');
$('langList').innerHTML=LANGS.map(([c,n,e])=>'<button type="button" class="lang-option" role="radio" data-lang="'+c+'" lang="'+c+'"'+(RTL.includes(c)?' dir="rtl"':'')+'>'+esc(n)+(n===e?'':'<small lang="en" dir="ltr">'+esc(e)+'</small>')+'</button>').join('');
// Updates: GitHub is asked only when the user clicks; downloading stays in the browser.
let update=null;
function renderUpdate(){const s=$('updateStatus'),b=$('checkUpdates');s.className='update-status';b.classList.toggle('primary',update?.state==='newer');b.dataset.t=update?.state==='newer'?'downloadUpdate':'checkUpdates';b.textContent=t(b.dataset.t);b.disabled=update?.state==='checking';
  if(!update){s.textContent='';return;}
  if(update.state==='checking')s.textContent=t('checkingUpdates');
  else if(update.state==='newer'){s.textContent=t('updateAvailable').replace('{v}',update.latest);s.classList.add('newer');}
  else if(update.state==='latest')s.textContent=t('upToDate')+' ('+update.current+')';
  else{s.textContent=t('updateFailed');s.classList.add('error');}}
$('checkUpdates').onclick=async()=>{if(update?.state==='newer'){api.openReleases();return;}update={state:'checking'};renderUpdate();const r=await api.checkUpdate();update=r.error?{state:'failed'}:{state:r.newer?'newer':'latest',latest:r.latest,current:r.current};renderUpdate();};
$('keepOpen').onclick=()=>closeDialog($('closeDialog'));$('confirmClose').onclick=()=>api.quit();
$('settingsBtn').onclick=()=>{syncSettingsDialog();$('settingsDialog').showModal();$('settingsPanes').scrollTop=0;markPane('appearance');};$('closeSettings').onclick=()=>closeDialog($('settingsDialog'));
// All settings sit on one scrolling page; the side menu jumps to a section and follows the scroll.
const paneLinks=[...document.querySelectorAll('.settings-nav [data-pane]')],paneSections=[...document.querySelectorAll('#settingsPanes section')];
function markPane(name){for(const x of paneLinks)x.toggleAttribute('aria-current',x.dataset.pane===name);}
for(const b of paneLinks)b.onclick=()=>{const s=paneSections.find(p=>p.dataset.pane===b.dataset.pane),box=$('settingsPanes');box.scrollTo({top:s.offsetTop-box.offsetTop-8,behavior:matchMedia('(prefers-reduced-motion: reduce)').matches||document.documentElement.classList.contains('reduce-motion')?'auto':'smooth'});markPane(b.dataset.pane);};
$('settingsPanes').addEventListener('scroll',()=>{const box=$('settingsPanes'),y=box.scrollTop+box.offsetTop+40;let name=paneSections[0].dataset.pane;if(box.scrollTop+box.clientHeight>=box.scrollHeight-4)name=paneSections.at(-1).dataset.pane;else for(const s of paneSections)if(s.offsetTop<=y)name=s.dataset.pane;markPane(name);},{passive:true});
for(const b of document.querySelectorAll('[data-theme-choice]'))b.onclick=()=>switchLook(()=>{theme=b.dataset.themeChoice;applyLook();persist();});
for(const b of document.querySelectorAll('[data-accent-choice]'))b.onclick=()=>switchLook(()=>{accent=b.dataset.accentChoice;applyLook();persist();});
$('langList').onclick=e=>{const b=e.target.closest('[data-lang]');if(!b||b.dataset.lang===language)return;switchLook(()=>{language=b.dataset.lang;translate();syncSettingsDialog();persist();});};
$('reduceMotion').onchange=()=>{reduceMotion=$('reduceMotion').checked;applyLook();persist();};
$('autoCompress').onchange=()=>{autoCompress=$('autoCompress').checked;persist();if(autoCompress)scheduleAuto(items.filter(i=>!fresh(i)&&i.status!=='error').map(i=>i.id),0);};
$('resetAll').onclick=()=>{if(!confirm(t('resetAllConfirm')))return;switchLook(()=>{theme='system';accent='green';reduceMotion=false;autoCompress=true;applyState(defaults);applyLook();changed(false);notify(t('resetAllDone'));});};
darkQuery.addEventListener('change',()=>{if(theme==='system')switchLook(applyLook);});
$('pasteBtn').onclick=()=>importImages('clipboard');
document.addEventListener('paste',e=>{if(['INPUT','SELECT','TEXTAREA'].includes(document.activeElement?.tagName))return;e.preventDefault();importImages('paste');});
async function readClipboard(){const images=[];for(const item of await navigator.clipboard.read())for(const type of item.types)if(type.startsWith('image/')){images.push({type,bytes:new Uint8Array(await(await item.getType(type)).arrayBuffer())});break;}return api.pasteImages(images);}$('saveBeside').onclick=()=>save('beside',resultIds());

$('reset').onclick=()=>{applyState(defaults);changed(false);};
$('preset').onchange=()=>setPreset($('preset').value);
$('format').onchange=()=>{if(!formats.find(f=>f.id===$('format').value)?.lossless)$('lossless').checked=false;renderAdvanced();changed();};
$('quality').oninput=()=>{$('qualityNumber').value=$('quality').value;syncRange();changed();};$('qualityNumber').oninput=()=>{$('quality').value=Math.max(1,Math.min(100,Number($('qualityNumber').value)||1));syncRange();changed();};$('qualityNumber').onchange=()=>$('qualityNumber').value=$('quality').value;
$('pdfPreset').onchange=()=>{const p=pdfPresets[$('pdfPreset').value];if(p)applyState(p);pdfChanged(false);};
$('pdfQuality').addEventListener('input',()=>pdfChanged());
for(const id of ['pdfPpi','pdfGray'])$(id).addEventListener('change',()=>pdfChanged());
$('pdfStrip').addEventListener('change',()=>pdfChanged(false));
for(const id of ['psdHistory','psdZip','psdPreview'])$(id).addEventListener('change',()=>{renderStats();renderQueue();persist();if(isPsd(items.find(i=>i.id===current)))scheduleAuto([current]);});
for(const id of fieldIds.filter(id=>!['preset','format','quality','suffix','sizes','psdHistory','psdZip','psdPreview',...pdfIds,...videoIds].includes(id)))$(id).addEventListener('change',()=>{
  if(id==='autoQuality'&&$('autoQuality').checked)$('targetEnabled').checked=false;if(id==='targetEnabled'&&$('targetEnabled').checked)$('autoQuality').checked=false;
  if((id==='resizeWidth'||id==='resizeHeight')&&$('aspectLock').checked){const i=items.find(i=>i.id===current);if(i){if(id==='resizeWidth'&&$('resizeWidth').value)$('resizeHeight').value=Math.round(Number($('resizeWidth').value)*i.height/i.width);else if($('resizeHeight').value)$('resizeWidth').value=Math.round(Number($('resizeHeight').value)*i.width/i.height);}}
  changed(id!=='firstFrame');
});
$('suffix').onchange=persist;$('sizes').onchange=persist;
let watching=false;
function syncWatch(path){$('watchLabel').textContent=t(watching?'stopWatching':'watchFolder');$('watchBtn').title=watching?t('watching')+': '+path:t('watchHint');$('watchBtn').classList.toggle('on',watching);}
// Video settings never start an encode by themselves: videos take a while.
$('videoQuality').oninput=syncVideo;
for(const b of document.querySelectorAll('[data-mb]'))b.onclick=()=>{
  const target=$('videoTarget');
  if(!b.dataset.mb){target.focus();target.select();return;}
  target.value=b.dataset.mb;target.dispatchEvent(new Event('change'));
};
for(const id of videoIds)$(id).addEventListener('change',()=>{
  if(id==='videoPreset')videoPreset();
  syncVideo();renderStats();renderQueue();persist();
});
// The original plays muted alongside the compressed one, which has the controls.
{const a=$('videoAfter'),b=$('videoBefore'),sourceTime=()=>a.currentTime+Number(a.dataset.start||0),near=()=>Math.abs(b.currentTime-sourceTime())>0.25;
  a.addEventListener('play',()=>{if(b.src){b.currentTime=sourceTime();b.play().catch(()=>{});}});a.addEventListener('pause',()=>{b.pause();if(b.src&&a.readyState)b.currentTime=sourceTime();});
  a.addEventListener('seeked',()=>{if(b.src&&near())b.currentTime=sourceTime();});a.addEventListener('timeupdate',()=>{if(b.src&&!a.paused&&near())b.currentTime=sourceTime();});}
$('watchBtn').onclick=async()=>{if(watching){await api.watch(null,true);watching=false;syncWatch();return;}const r=await api.watch({...options(),pdf:pdfOptions(),psd:psdOptions(),video:{...videoOptions(),start:0,end:0,rotate:false},filename:$('suffix').value},false);if(r?.error){notify(r.error,true);return;}if(r?.watching){watching=true;syncWatch(r.path);notify(t('watching')+': '+r.path);}};
$('shellMenu').onchange=async()=>{persist();const r=await api.shellMenu($('shellMenu').checked);if(r?.error){notify(r.error,true);$('shellMenu').checked=!$('shellMenu').checked;return;}$('shellMenu').checked=r.enabled;notify(t(r.enabled?'shellOn':'shellOff'));};
$('rotateBtn').onclick=()=>{rotation=(rotation+90)%360;changed();};$('flipBtn').onclick=()=>{flopped=!flopped;changed();};
$('compressAll').onclick=()=>run(items.map(i=>i.id));$('compressSelected').onclick=()=>selected.size?run([...selected]):notify(t('checkSelection'));
$('cancelBtn').onclick=async()=>{clearTimeout(autoTimer);autoPending.clear();$('cancelBtn').disabled=true;await api.cancel();$('cancelBtn').disabled=false;};
$('saveCurrent').onclick=()=>save('single',[current]);$('saveFolder').onclick=()=>save('folder',resultIds());$('downloadZip').onclick=()=>save('zip',resultIds());
$('useWebP').onclick=()=>{$('format').value='webp';$('lossless').checked=false;renderAdvanced();changed();};
$('clearAll').onclick=()=>remove(items.map(i=>i.id));
$('selectAll').onchange=()=>{selected=$('selectAll').checked?new Set(items.map(i=>i.id)):new Set();renderQueue();};
$('queueBody').onclick=e=>{const saveBtn=e.target.closest('[data-save]'),removeBtn=e.target.closest('[data-remove]'),checkbox=e.target.closest('[data-select]');
  if(saveBtn){save('single',[saveBtn.dataset.save]);return;}if(removeBtn){remove([removeBtn.dataset.remove]);return;}
  if(checkbox){if(checkbox.checked)selected.add(checkbox.dataset.select);else selected.delete(checkbox.dataset.select);renderQueue();return;}
  const row=e.target.closest('li[data-id]');if(row)choose(row.dataset.id);
};
$('viewWipe').onclick=()=>{view='wipe';$('stage').classList.remove('split');$('viewWipe').classList.add('active');$('viewSplit').classList.remove('active');updateWipe();syncTabs();};
$('viewSplit').onclick=()=>{view='split';$('stage').classList.add('split');$('viewSplit').classList.add('active');$('viewWipe').classList.remove('active');updateWipe();syncTabs();};
function syncTabs(){const a=document.querySelector('.view-tabs button.active');if(!a||!a.offsetWidth)return;const t=a.parentElement;if(!t.style.getPropertyValue('--tab-w')){t.classList.add('settle');requestAnimationFrame(()=>requestAnimationFrame(()=>t.classList.remove('settle')));}t.style.setProperty('--tab-x',a.offsetLeft+'px');t.style.setProperty('--tab-w',a.offsetWidth+'px');}
new ResizeObserver(syncTabs).observe(document.querySelector('.view-tabs'));
$('wipeRange').oninput=updateWipe;$('zoomIn').onclick=()=>changeZoom(1.4);$('zoomOut').onclick=()=>changeZoom(1/1.4);$('zoomFit').onclick=()=>zoomTo(1);
$('zoomActual').onclick=()=>{if(current)zoomTo(1/fitScale());};
$('imageMover').ondblclick=e=>{if(!current)return;if(Math.abs(zoomTarget-1)>.001)zoomTo(1,e);else zoomTo(1/fitScale(),e);};
let drag; $('imageMover').onpointerdown=e=>{if(zoom<=1.001)return;stopZoom();drag={x:e.clientX-pan.x,y:e.clientY-pan.y};$('imageMover').setPointerCapture(e.pointerId);};$('imageMover').onpointermove=e=>{if(!drag)return;pan={x:e.clientX-drag.x,y:e.clientY-drag.y};clampPan();applyZoom();setMoving();};$('imageMover').onpointerup=()=>drag=null;
let wiping=false;
function wipeAt(e){const rect=$('stage').getBoundingClientRect();$('wipeRange').value=Math.max(0,Math.min(100,(e.clientX-rect.left)/rect.width*100));updateWipe();}
$('wipeLine').onpointerdown=e=>{e.preventDefault();e.stopPropagation();wiping=true;$('wipeLine').setPointerCapture(e.pointerId);wipeAt(e);};
$('wipeLine').onpointermove=e=>{if(wiping)wipeAt(e);};$('wipeLine').onpointerup=()=>wiping=false;$('wipeLine').onpointercancel=()=>wiping=false;
$('wipeLine').onkeydown=e=>{if(['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();$('wipeRange').value=e.key==='Home'?0:e.key==='End'?100:Number($('wipeRange').value)+(e.key==='ArrowLeft'?-2:2);updateWipe();}};
$('fullscreenBtn').onclick=async()=>{try{if(document.fullscreenElement)await document.exitFullscreen();else await document.querySelector('.preview-panel').requestFullscreen();}catch(e){notify(e.message,true);}};
document.addEventListener('fullscreenchange',()=>{document.documentElement.classList.toggle('comparing-fullscreen',!!document.fullscreenElement);$('fullscreenBtn').title=t(document.fullscreenElement?'exitFullscreen':'fullscreen');$('fullscreenBtn').setAttribute('aria-label',$('fullscreenBtn').title);applyZoom();});
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&document.fullscreenElement){e.preventDefault();document.exitFullscreen().catch(error=>notify(error.message,true));}});
// Mouse wheels and precision-touchpad pinches share one curve; small deltas zoom a little.
$('stage').addEventListener('wheel',e=>{if(!current)return;e.preventDefault();changeZoom(Math.max(.5,Math.min(2,Math.exp(-e.deltaY*(e.ctrlKey?.01:.0018)))),e);},{passive:false});
let resizeFrame=0;addEventListener('resize',()=>{if(resizeFrame)return;resizeFrame=requestAnimationFrame(()=>{resizeFrame=0;clampPan();applyZoom();});});
let dragDepth=0;document.addEventListener('dragenter',e=>{e.preventDefault();if([...e.dataTransfer.types].includes('Files')){dragDepth++;$('dropOverlay').hidden=false;}});document.addEventListener('dragover',e=>e.preventDefault());document.addEventListener('dragleave',e=>{e.preventDefault();if(--dragDepth<=0){dragDepth=0;$('dropOverlay').hidden=true;}});document.addEventListener('drop',e=>{e.preventDefault();dragDepth=0;$('dropOverlay').hidden=true;if(e.dataTransfer.files.length)importImages('drop',e.dataTransfer.files);});
$('savePreset').onclick=()=>{$('presetName').value='';$('presetDialog').showModal();$('presetName').focus();};$('cancelPreset').onclick=()=>closeDialog($('presetDialog'));
$('confirmPreset').onclick=()=>{const name=$('presetName').value.trim();if(!name){notify(t('needPresetName'),true);return;}if(userPresets.length>=30){notify(t('limitPreset'),true);return;}const id='user-'+Date.now();userPresets.push({id,name,settings:structuredClone(state())});renderPresets();$('preset').value=id;$('deletePreset').hidden=false;closeDialog($('presetDialog'));persist();notify(t('savePresetDone'));};
$('deletePreset').onclick=()=>{const id=$('preset').value;userPresets=userPresets.filter(p=>p.id!==id);$('preset').value='custom';renderPresets();persist();notify(t('presetRemoved'));};
document.addEventListener('keydown',e=>{
  const tag=document.activeElement?.tagName,editing=['INPUT','SELECT','TEXTAREA'].includes(tag),mod=e.ctrlKey||e.metaKey,key=e.key.toLowerCase();
  if(mod&&e.key===','){e.preventDefault();if(!$('settingsDialog').open)$('settingsBtn').click();return;}
  if(document.querySelector('dialog[open]'))return;
  if(mod&&key==='o'){e.preventDefault();importImages('files');return;}
  if(mod&&e.key==='Enter'){e.preventDefault();run(items.map(i=>i.id));return;}
  if(mod&&key==='s'){e.preventDefault();if(current)save('single',[current]);return;}
  // The divider owns the arrow keys while focused; dialogs and fields keep theirs.
  if(editing||mod||e.altKey||document.querySelector('dialog[open]')||document.activeElement===$('wipeLine'))return;
  if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key)&&items.length){e.preventDefault();const n=items.findIndex(i=>i.id===current);let d=['ArrowRight','ArrowDown'].includes(e.key)?1:-1;if(isRtl()&&['ArrowLeft','ArrowRight'].includes(e.key))d=-d;choose(items[(n+d+items.length)%items.length].id);}
  else if(e.key==='Delete'&&current&&!busy){e.preventDefault();remove([current]);}
  else if(key==='f'&&current&&!document.fullscreenElement){e.preventDefault();$('fullscreenBtn').click();}
});
async function init(){
  const data=await api.bootstrap();if(data.error)throw Error(data.error);$('betaTag').hidden=!data.version.includes('-beta');
  const hevc=$('videoCodec').querySelector('[value=hevc]');hevc.disabled=hevc.hidden=!data.hevc;
  formats=data.formats;language=data.prefs.language||boot.language||'en';theme=data.prefs.theme||'system';accent=data.prefs.accent||'green';reduceMotion=!!data.prefs.reduceMotion;autoCompress=data.prefs.autoCompress!==false;$('versionLabel').textContent=data.version||'';userPresets=data.prefs.presets||[];$('shellMenu').checked=!!data.shellMenu;
  for(const f of formats)$('format').append(new Option(f.name,f.id));renderPresets();const prefs={...defaults,...data.prefs.settings};
  if(!data.hevc)prefs.videoCodec='h264';
  applyState(prefs);
  if(!data.prefs.settings?.videoQuality){
    videoPreset();
    if(Number(data.prefs.settings?.videoHeight))$('videoHeight').value=prefs.videoHeight;
    if(Number(prefs.videoFps))$('videoFps').value=prefs.videoFps;
  }
  applyLook();translate();updateWipe();
}
// Main keeps the window hidden until this first complete paint, so it never flashes.
const shown=()=>document.fonts.ready.then(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>api.ready())));
init().catch(e=>notify(e.message,true)).finally(shown);
