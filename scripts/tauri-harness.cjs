// Launches the Rust build with WebView2 debugging on, and answers file dialogs through SQUEEZE_TEST_DIALOG.
const {chromium}=require('playwright-core');const fs=require('node:fs');const os=require('node:os');const path=require('node:path');const {spawn,execFileSync}=require('node:child_process');
const exe=process.env.SQUEEZE_EXE||path.join(__dirname,'../src-tauri/target/release/squeeze-studio.exe');
async function waitForFile(file){for(let n=0;n<100;n++){try{if(fs.statSync(file).size>0)return;}catch{}await new Promise(r=>setTimeout(r,100));}throw Error('File export timed out: '+file);}
// Own WebView2 profile: a copy of the app the user has open would otherwise swallow the debugging port.
async function launch(args=[]){
 const dialog=path.join(os.tmpdir(),'squeeze-dialog-'+Date.now()+'.json');fs.writeFileSync(dialog,'{}');
 const port=19240,started=Date.now();
 const child=spawn(exe,args,{env:{...process.env,SQUEEZE_TEST_DIALOG:dialog,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+port,WEBVIEW2_USER_DATA_FOLDER:path.join(os.tmpdir(),'squeeze-test-webview')},stdio:'ignore'});
 for(let n=0;n<100;n++){try{await fetch('http://127.0.0.1:'+port+'/json/version');break;}catch{await new Promise(r=>setTimeout(r,200));}}
 const browser=await chromium.connectOverCDP('http://127.0.0.1:'+port);
 let page;for(let n=0;n<50&&!page;n++){page=browser.contexts().flatMap(c=>c.pages()).find(p=>p.url().includes('tauri.localhost'));if(!page)await new Promise(r=>setTimeout(r,200));}
 await page.waitForFunction(()=>window.studio&&document.readyState==='complete');
 const version=(await page.evaluate(()=>window.studio.bootstrap())).version;
 const app={launchMs:Date.now()-started,
  // Runs the dialog setup function against stand-ins, then hands the answer to the app.
  evaluate:async(fn,arg)=>{const fake={dialog:{},app:{getVersion:()=>version,isPackaged:true}};const out=fn(fake,arg);
   if(fake.dialog.showOpenDialog){const r=await fake.dialog.showOpenDialog();fs.writeFileSync(dialog,JSON.stringify({open:r.canceled?null:r.filePaths}));}
   if(fake.dialog.showSaveDialog){const r=await fake.dialog.showSaveDialog();fs.writeFileSync(dialog,JSON.stringify({save:r.canceled?null:r.filePath}));}
   return out;},
  close:async()=>{await browser.close().catch(()=>{});try{execFileSync('taskkill',['/PID',String(child.pid)]);}catch{}await new Promise(r=>setTimeout(r,800));fs.rmSync(dialog,{force:true});}};
 return {app,page};
}
module.exports={launch,waitForFile};
