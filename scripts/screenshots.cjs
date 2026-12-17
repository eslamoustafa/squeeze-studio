// Captures the README screenshots from the built app: `node scripts/screenshots.cjs` after `npm run build`.
// Writes docs/screenshots/{compare-dark,compare-light,arabic,settings}.png at the window's device scale.
const fs=require('node:fs/promises'),path=require('node:path'),os=require('node:os'),sharp=require('sharp');
const {launch}=require('./tauri-harness.cjs');
const out=path.join(__dirname,'../docs/screenshots');

// Flat illustrated landscapes: they compress realistically and look the same in every run.
function scene({sky,glow,sun,far,near,water,deep,moon}){
 return `<svg xmlns="http://www.w3.org/2000/svg" width="2400" height="1600" viewBox="0 0 2400 1600">
 <defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${sky[0]}"/><stop offset="1" stop-color="${sky[1]}"/></linearGradient>
 <radialGradient id="g" cx="${sun[0]}" cy="${sun[1]}" r="900" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="${glow}" stop-opacity=".85"/><stop offset="1" stop-color="${glow}" stop-opacity="0"/></radialGradient>
 <linearGradient id="w" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${water}"/><stop offset="1" stop-color="${deep}"/></linearGradient></defs>
 <rect width="2400" height="1600" fill="url(#s)"/><rect width="2400" height="1600" fill="url(#g)"/>
 <circle cx="${sun[0]}" cy="${sun[1]}" r="${moon?90:150}" fill="${moon?'#e9eefc':'#fff3dc'}" opacity=".95"/>
 <path d="M0 880 L380 600 L640 820 L980 420 L1300 760 L1560 560 L1900 800 L2160 620 L2400 760 V1120 H0Z" fill="${far}"/>
 <path d="M0 1000 L520 720 L900 940 L1240 700 L1640 980 L2000 760 L2400 900 V1120 H0Z" fill="${near}"/>
 <rect y="1120" width="2400" height="480" fill="url(#w)"/>
 <rect x="${sun[0]-160}" y="1150" width="320" height="10" rx="5" fill="#fff" opacity=".25"/><rect x="${sun[0]-90}" y="1190" width="180" height="8" rx="4" fill="#fff" opacity=".18"/>
 </svg>`;
}
const photos=[
 ['Dawn over the ridge.jpg',{sky:['#f2a97f','#f7c9a0'],glow:'#fff1d6',sun:[1420,520],far:'#a8749e',near:'#6d4c7d',water:'#d48e86',deep:'#4f3b63'}],
 ['Blue hour.png',{sky:['#1d2a52','#5b6fa8'],glow:'#9fb2e8',sun:[1700,520],far:'#33406e',near:'#1c2547',water:'#3d4d80',deep:'#121a33',moon:true}],
 ['Valley noon.jpg',{sky:['#6fb3e6','#cfe9f7'],glow:'#ffffff',sun:[600,380],far:'#6fae8c',near:'#3f8a64',water:'#5aa0b8',deep:'#2c6377'}],
 ['Late summer.jpg',{sky:['#f39a4c','#fbd08a'],glow:'#ffe2a8',sun:[900,480],far:'#c8643c',near:'#8e3f2b',water:'#e0915c',deep:'#6b3022'}],
];

let app,page;
async function settle(){await page.mouse.move(5,890);await page.waitForFunction(()=>document.querySelector('#toast').hidden,null,{timeout:15000});await page.waitForTimeout(1200);}
async function shot(name){await settle();await page.screenshot({path:path.join(out,name+'.png'),animations:'disabled'});console.log('saved',name);}
// Opens Settings and clicks a choice, as a person would.
async function pick(sel){await page.locator('#settingsBtn').click();await page.locator(sel).scrollIntoViewIfNeeded();await page.locator(sel).click();await page.waitForTimeout(400);await page.keyboard.press('Escape');await page.waitForFunction(()=>!document.querySelector('#settingsDialog').open);await page.waitForTimeout(300);}
async function first(){await page.locator('#queueBody li').first().click();await page.waitForFunction(()=>{const r=document.querySelector('li.current .status-pill');return r&&(r.classList.contains('done')||r.classList.contains('optimized'));});await page.locator('#queueBody').evaluate(e=>e.blur());}

(async()=>{
 const work=await fs.mkdtemp(path.join(os.tmpdir(),'squeeze-shots-'));const files=[];
 for(const [name,s] of photos){const f=path.join(work,name),img=sharp(Buffer.from(scene(s)));await(name.endsWith('.png')?img.png():img.jpeg({quality:92})).toFile(f);files.push(f);}
 ({app,page}=await launch(['--no-mica']));// Mica is drawn by Windows, so screenshots can't capture it.
 await page.waitForFunction(()=>document.querySelector('#format').options.length>0);
 await pick('[data-lang=en]');await pick('[data-accent-choice=green]');await pick('[data-theme-choice=dark]');
 await page.locator('#preset').selectOption('balanced');
 await app.evaluate(({dialog},paths)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:paths});},files);
 await page.locator('#addFiles').click();
 await page.waitForFunction(n=>document.querySelectorAll('.status-pill.done,.status-pill.optimized').length===n&&document.querySelector('#cancelBtn').hidden,files.length,{timeout:120000});
 await first();await shot('compare-dark');
 await pick('[data-theme-choice=light]');await first();await shot('compare-light');
 await page.locator('#settingsBtn').click();await page.waitForTimeout(700);await shot('settings');
 await page.keyboard.press('Escape');await page.waitForTimeout(300);
 await pick('[data-theme-choice=dark]');await pick('[data-lang=ar]');await first();await shot('arabic');
 await pick('[data-lang=en]');
 await app.close();await fs.rm(work,{recursive:true,force:true});
})().catch(async e=>{console.error(e);await app?.close();process.exit(1);});
