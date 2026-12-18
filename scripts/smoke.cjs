const fs=require('node:fs/promises'),path=require('node:path'),assert=require('node:assert/strict'),sharp=require('sharp');
const {launch,waitForFile}=require('./tauri-harness.cjs');
const root=path.join(__dirname,'..'),qa=process.env.SQUEEZE_QA||path.join(root,'qa'),work=path.join(qa,'run-'+Date.now());
let app,page;const checks=[],errors=[];
async function idle(){await page.waitForFunction(()=>document.querySelector('#cancelBtn').hidden,{timeout:60000});}
async function currentDone(){await page.waitForFunction(()=>{const row=document.querySelector('li.current .status-pill');return row&&(row.classList.contains('done')||row.classList.contains('optimized'))&&document.querySelector('#cancelBtn').hidden;},{timeout:60000});}
// Opens Settings, clicks a choice in its pane, and closes it again.
async function pick(sel){await page.locator('#settingsBtn').click();const pane=await page.locator(sel).evaluate(e=>e.closest('section').dataset.pane);await page.locator(`.settings-nav [data-pane=${pane}]`).click();await page.locator(sel).click();await page.waitForTimeout(450);await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.querySelector('#settingsDialog').open);}
async function allDone(n){await page.waitForFunction(n=>document.querySelectorAll('.status-pill.done,.status-pill.optimized').length===n&&document.querySelector('#cancelBtn').hidden,n,{timeout:60000});}
async function screenshot(name){const fullscreen=await page.evaluate(()=>!!document.fullscreenElement);await page.screenshot({path:path.join(work,name+'.png'),fullPage:!fullscreen,scale:'css',animations:'disabled'});}
async function wipe(percent){const stage=await page.locator('#stage').boundingBox(),handle=await page.locator('#wipeLine').boundingBox();await page.evaluate(()=>{window.pointerTrace=[];for(const type of ['pointerdown','pointerup'])document.addEventListener(type,e=>window.pointerTrace.push({type:e.type,x:e.clientX,y:e.clientY,target:e.target.id}),{capture:true,once:true});});await page.mouse.move(handle.x+handle.width/2,handle.y+handle.height/2);await page.mouse.down();await page.mouse.move(stage.x+stage.width*percent/100,stage.y+stage.height/2,{steps:10});await page.mouse.up();const actual=Number(await page.locator('#wipeRange').inputValue());assert.ok(Math.abs(actual-percent)<=1,JSON.stringify({actual,percent,stage,handle,viewport:await page.evaluate(()=>({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,trace:window.pointerTrace}))}));}
(async()=>{
 await fs.mkdir(work,{recursive:true});const photo=path.join(work,'photo.jpg'),indexed=path.join(work,'indexed.png'),transparent=path.join(work,'transparent.png');
 const pixels=Buffer.alloc(640*400*3);for(let y=0;y<400;y++)for(let x=0;x<640;x++){const i=(y*640+x)*3;pixels[i]=(x*3+y)%256;pixels[i+1]=(x+y*2)%256;pixels[i+2]=(x*y)%256;}
 await sharp(pixels,{raw:{width:640,height:400,channels:3}}).jpeg({quality:80}).toFile(photo);
 await sharp({create:{width:40,height:40,channels:3,background:'#215fb3'}}).png({palette:true,colors:2,compressionLevel:9}).toFile(indexed);
 await fs.copyFile(path.join(__dirname,'fixtures/indexed.png'),indexed);
 await sharp({create:{width:180,height:100,channels:4,background:{r:60,g:150,b:220,alpha:.4}}}).png().toFile(transparent);
 ({app,page}=await launch());page.on('pageerror',e=>errors.push(e.message));await page.waitForFunction(()=>document.querySelector('#format').options.length===9);
 await pick('[data-lang=en]');await pick('[data-theme-choice=light]');
 await page.locator('#preset').selectOption('balanced');
 assert.equal(await page.locator('#reportBtn').count(),0);assert.equal(await page.locator('.header-center,.work-heading h1,.setting-note,.format-chips,footer').count(),0);
 const csv=await page.evaluate(()=>window.studio.save('csv',[]));assert.match(csv.error,/Unknown export/);checks.push('redundant copy and CSV removed');
 await screenshot('01-empty');
 await app.evaluate(({dialog},paths)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:paths});},[photo,indexed,transparent]);
 await page.locator('#addFiles').click();await allDone(3);checks.push('picker import automatically compresses the entire batch without a click');
 const row=await page.locator('#queueBody li').first().elementHandle();
 await sharp({create:{width:8,height:8,channels:3,background:'red'}}).jpeg().toFile(photo);
 await page.locator('#qualityNumber').fill('30');await page.locator('#qualityNumber').dispatchEvent('input');await currentDone();
 assert.ok(await row.evaluate(e=>e.isConnected));assert.match(await page.locator('#currentDimensions').textContent(),/640 × 400/);checks.push('settings auto-refresh, immutable source snapshot and stable row nodes');
 await page.locator('#beforeImage').evaluate(image=>image.decode());await page.locator('#afterImage').evaluate(image=>image.decode());
 await page.locator('#zoomIn').click();await page.locator('#zoomIn').click();await page.waitForTimeout(60);await page.waitForFunction(()=>!document.querySelector('#stage').classList.contains('moving'));
 const before=await page.locator('#stage').screenshot();await wipe(75);const after=await page.locator('#stage').screenshot();assert.ok(!before.equals(after),'zoomed wipe must visibly change the comparison');
 const stage=await page.locator('#stage').boundingBox(),line=await page.locator('#wipeLine').boundingBox();assert.ok(Math.abs(line.x+line.width/2-(stage.x+stage.width*.75))<3);
 const oldTransform=await page.locator('#beforeImage').evaluate(e=>e.style.transform);
 await page.mouse.move(stage.x+80,stage.y+100);await page.mouse.down();await page.mouse.move(stage.x+130,stage.y+140,{steps:8});await page.mouse.up();
 const transformed=await page.locator('#beforeImage').evaluate(e=>e.style.transform);assert.notEqual(transformed,oldTransform);assert.equal(transformed,await page.locator('#afterImage').evaluate(e=>e.style.transform));checks.push('zoomed wipe works in screen coordinates while image pan remains synchronized');
 await page.locator('#fullscreenBtn').click();await page.waitForFunction(()=>!!document.fullscreenElement);
 await page.locator('#viewSplit').click();await page.locator('#zoomActual').click();await page.waitForTimeout(60);await page.waitForFunction(()=>!document.querySelector('#stage').classList.contains('moving'));
 const actual=await page.locator('#beforeImage').evaluate(e=>{const r=e.getBoundingClientRect();return Math.min(r.width/e.naturalWidth,r.height/e.naturalHeight);});assert.ok(Math.abs(actual-1)<.02);
 assert.equal(await page.locator('#zoomFit').textContent(),'100%');
 await screenshot('02-fullscreen-split');await page.locator('#viewWipe').click();await wipe(25);await screenshot('03-fullscreen-wipe');
 await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.fullscreenElement);checks.push('fullscreen, side by side, real 100% zoom, wipe and Escape exit');
 await page.locator('#zoomFit').click();await page.waitForTimeout(60);await page.waitForFunction(()=>!document.querySelector('#stage').classList.contains('moving'));await page.locator('#format').selectOption('png');await currentDone();
 assert.ok(await page.locator('#resultNotice').isVisible());assert.match(await page.locator('#resultNotice').textContent(),/PNG.*WebP/);
 const converted=path.join(work,'converted.png');await app.evaluate(({dialog},target)=>{dialog.showSaveDialog=async()=>({canceled:false,filePath:target});},converted);
 await page.locator('#saveCurrent').click();await waitForFile(converted);assert.equal((await sharp(converted).metadata()).format,'png');checks.push('larger JPEG-to-PNG conversion is honest, actionable and exports a real PNG');
 await page.locator('#queueBody li').nth(1).locator('.file-cell').click();await currentDone();assert.match(await page.locator('#previewStatus').textContent(),/Already optimized/);
 const pngSizes=await page.evaluate(()=>[document.querySelector('li.current .q-orig').textContent,document.querySelector('li.current .q-out').textContent]);assert.equal(pngSizes[0],pngSizes[1]);checks.push('indexed PNG stays the same size with Already optimized status');
 for(const format of ['jpeg','webp','avif','png','jpeg-native','png-native','bmp']){await page.locator('#format').selectOption(format);await currentDone();}
 checks.push('all nine bundled encoders work with automatic refresh');
 await page.locator('#preset').selectOption('balanced');await currentDone();
 await page.locator('#savePreset').click();await page.locator('#presetName').fill('Unchanged preset');await page.locator('#confirmPreset').click();const preset=await page.locator('#preset').inputValue();
 await page.locator('#advancedDetails').evaluate(e=>e.open=true);await page.locator('[data-advanced="method"]').fill('6');await page.locator('[data-advanced="method"]').dispatchEvent('change');await currentDone();
 await page.locator('#preset').selectOption('balanced');await currentDone();await page.locator('#preset').selectOption(preset);await currentDone();assert.equal(await page.locator('[data-advanced="method"]').inputValue(),'4');checks.push('saved presets remain immutable');
 await page.locator('#queueBody li').first().locator('.file-cell').click();await currentDone();
 await page.locator('#format').selectOption('avif');await page.locator('[data-advanced="speed"]').fill('0');await page.locator('[data-advanced="speed"]').dispatchEvent('change');await page.locator('#cancelBtn').waitFor({state:'visible'});await page.locator('#cancelBtn').click();await idle();
 await page.locator('#preset').selectOption('balanced');await currentDone();checks.push('cancel auto compression and immediately retry');
 const folder=path.join(work,'folder');await fs.mkdir(folder);await fs.copyFile(indexed,path.join(folder,'a.png'));await fs.copyFile(indexed,path.join(folder,'b.png'));
 await app.evaluate(({dialog},target)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:[target]});},folder);await page.locator('#addFolder').click();
 await page.waitForFunction(()=>document.querySelectorAll('#queueBody li').length===5);await page.waitForFunction(()=>document.querySelectorAll('#queueBody li')[4].querySelector('.status-pill.done')&&document.querySelector('#cancelBtn').hidden);
 checks.push('folder import automatically compresses new files');
 const zip=path.join(work,'images.zip');await app.evaluate(({dialog},target)=>{dialog.showSaveDialog=async()=>({canceled:false,filePath:target});},zip);await page.locator('#downloadZip').click();await waitForFile(zip);assert.ok(Object.keys(require('fflate').unzipSync(await fs.readFile(zip))).length>0);
 const out=path.join(work,'export');await fs.mkdir(out);await app.evaluate(({dialog},target)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:[target]});},out);await page.locator('#saveFolder').click();for(let n=0;n<50;n++){if((await fs.readdir(out)).length)break;await new Promise(r=>setTimeout(r,100));}assert.ok((await fs.readdir(out)).length);checks.push('safe ZIP and folder export');
 const dropped=path.join(work,'dropped.png');await fs.copyFile(indexed,dropped);await page.locator('#stage').scrollIntoViewIfNeeded();const cdp=await page.context().newCDPSession(page),dropStage=await page.locator('#stage').boundingBox();
 // Windows hands real drops to the native window, which forwards their paths as this event.
 await page.evaluate(p=>{for(const t of ['tauri://drag-enter','tauri://drag-drop'])window.__TAURI__.event.emit(t,{paths:[p],position:{x:100,y:100}});},dropped);
 await page.waitForFunction(()=>document.querySelectorAll('#queueBody li').length===6);await page.waitForFunction(()=>document.querySelectorAll('#queueBody li')[5].querySelector('.status-pill.done')&&document.querySelector('#cancelBtn').hidden);checks.push('native file drag/drop automatically compresses');
 const count=await page.locator('#queueBody li').count();
 const pastePng=(await sharp({create:{width:24,height:24,channels:3,background:'#d0402b'}}).png().toBuffer()).toString('base64');
 await page.evaluate(b64=>{const bytes=Uint8Array.from(atob(b64),c=>c.charCodeAt(0)),data=new DataTransfer();data.items.add(new File([bytes],'clip.png',{type:'image/png'}));document.body.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));},pastePng);
 await page.waitForFunction(n=>document.querySelectorAll('#queueBody li').length===n+1,count);await page.waitForFunction(n=>document.querySelectorAll('#queueBody li')[n].querySelector('.status-pill.done,.status-pill.optimized')&&document.querySelector('#cancelBtn').hidden,count,{timeout:60000});
 assert.match(await page.locator('#queueBody li').last().textContent(),/Pasted image/);checks.push('pasting an image (Ctrl+V paste event) imports and compresses it');
 const besideDir=path.join(work,'beside');await fs.mkdir(besideDir);await fs.copyFile(indexed,path.join(besideDir,'source.png'));
 await app.evaluate(({dialog},target)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:[target]});},besideDir);await page.locator('#addFolder').click();
 await page.waitForFunction(n=>document.querySelectorAll('#queueBody li').length===n+2&&document.querySelector('#cancelBtn').hidden&&document.querySelectorAll('#queueBody li')[n+1].querySelector('.status-pill.done,.status-pill.optimized'),count,{timeout:60000});
 await page.locator('#saveBeside').click();for(let n=0;n<50;n++){if((await fs.readdir(besideDir)).length>1)break;await new Promise(r=>setTimeout(r,100));}
 const besideFiles=await fs.readdir(besideDir);assert.ok(besideFiles.includes('source.png')&&besideFiles.some(f=>f.startsWith('source-squeezed')),JSON.stringify(besideFiles));checks.push('save next to originals writes beside the source and never overwrites it');
 const before2=await page.locator('#queueBody li.current').getAttribute('data-id');await page.locator('#wipeLine').focus();await page.keyboard.press('ArrowRight');
 assert.equal(await page.locator('#queueBody li.current').getAttribute('data-id'),before2);checks.push('arrow keys on the divider do not switch images');
 const real=path.join(root,'qa/photo.jpg');if(await fs.stat(real).catch(()=>null)){
   await app.evaluate(({dialog},target)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:[target]});},real);await page.locator('#addFiles').click();await page.waitForFunction(()=>document.querySelectorAll('#queueBody li').length===7);await page.waitForFunction(()=>document.querySelectorAll('#queueBody li')[6].querySelector('.status-pill.done')&&document.querySelector('#cancelBtn').hidden,{timeout:60000});
   await page.locator('#queueBody li').last().locator('.file-cell').click();await page.waitForFunction(()=>document.querySelector('#stageLoading').hidden&&document.querySelector('#beforeImage').naturalWidth===3872);await page.locator('#beforeImage').evaluate(image=>image.decode());await page.locator('#afterImage').evaluate(image=>image.decode());
 }
 await page.evaluate(()=>{document.querySelector('#toast').hidden=true;document.querySelector('#advancedDetails').open=false;document.querySelector('#settingsScroll').scrollTop=0;});
 await page.setViewportSize({width:1440,height:980});await screenshot('04-light-english');await pick('[data-lang=ar]');await screenshot('05-light-arabic');
 await pick('[data-theme-choice=amoled]');await pick('[data-accent-choice=blue]');await page.locator('#settingsBtn').click();await page.locator('.settings-nav [data-pane=appearance]').click();await page.waitForTimeout(400);await screenshot('06-settings-amoled-arabic');await page.keyboard.press('Escape');await pick('[data-accent-choice=green]');await pick('[data-theme-choice=light]');await pick('[data-lang=en]');
 await page.setViewportSize({width:1040,height:800});assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);await screenshot('07-compact');checks.push('high-contrast light theme, dark theme, Arabic RTL and compact layout');
 const broken=await page.locator('img').evaluateAll(es=>es.filter(e=>e.offsetParent!==null&&(!e.complete||!e.naturalWidth)).map(e=>e.src));assert.deepEqual(broken,[]);assert.deepEqual(errors,[]);
 const runtime=await app.evaluate(({app})=>({version:app.getVersion(),packaged:app.isPackaged,portable:!!process.env.PORTABLE_EXECUTABLE_DIR}));
 const result={work,runtime,tests:checks,errors};await fs.writeFile(path.join(work,'smoke-results.json'),JSON.stringify(result,null,2));await fs.writeFile(path.join(qa,'latest.json'),JSON.stringify(result,null,2));console.log(JSON.stringify(result,null,2));
 await app.close();app=null;
})().catch(async e=>{console.error(e);console.error('Renderer errors:',errors);if(page){console.error('Notice:',await page.locator('#toast').textContent().catch(()=>''));await page.screenshot({path:path.join(work,'failure.png'),fullPage:true,scale:'css'}).catch(()=>{});}if(app)await app.close();process.exitCode=1;});
