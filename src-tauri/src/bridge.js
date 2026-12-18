// Runs before the page: gives the interface its window.studio API.
(() => {
  // Only the app window itself; embedded frames such as the PDF previews get nothing.
  if (window.top !== window) return;
  const saved = __BOOT__;
  const dark = matchMedia('(prefers-color-scheme: dark)').matches;
  const boot = { theme: ['dark', 'light', 'amoled'].includes(saved.theme) ? saved.theme : dark ? 'dark' : 'light', themeChoice: saved.theme || 'system', accent: saved.accent, reduceMotion: saved.reduceMotion, language: saved.language, mica: saved.mica };
  const T = () => window.__TAURI__;
  const call = (cmd, args, opts) => T().core.invoke(cmd, args, opts).catch(e => ({ error: String(e?.message || e) }));
  const ar = () => document.documentElement.lang === 'ar';

  // Tauri delivers dropped files with their paths; replay them as DOM drag events for the page.
  let dropped = [];
  const fake = type => { const dt = new DataTransfer(); dt.items.add(new File([''], 'file')); document.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true })); };
  const listen = () => {
    const ev = T().event;
    ev.listen('tauri://drag-enter', () => fake('dragenter'));
    ev.listen('tauri://drag-leave', () => fake('dragleave'));
    ev.listen('tauri://drag-drop', e => { dropped = e.payload?.paths || []; fake('drop'); });
  };

  // Pasted bitmaps are read here; Explorer files are matched by name to the real clipboard paths.
  let pasted = Promise.resolve({ names: [], images: [] });
  window.addEventListener('paste', e => {
    const files = Array.from(e.clipboardData?.files || []);
    pasted = Promise.all(files.filter(f => f.type.startsWith('image/')).map(async f => ({ type: f.type, bytes: new Uint8Array(await f.arrayBuffer()) })))
      .then(images => ({ names: files.map(f => f.name), images }));
  }, true);
  const importImages = async images => {
    const paths = [];
    for (const im of images.slice(0, 20)) {
      const p = await call('stash_paste', im.bytes, { headers: { 'x-type': im.type } });
      if (typeof p === 'string') paths.push(p); else if (p?.error) return p;
    }
    if (!paths.length) return { error: ar() ? 'لا توجد صورة في الحافظة.' : 'The clipboard has no image.' };
    return call('import', { paths });
  };

  window.studio = Object.freeze({
    boot,
    ready: () => call('ready'),
    appearance: theme => call('appearance', { theme }),
    bootstrap: () => call('bootstrap'),
    pickFiles: filters => call('pick_files', { filters }),
    pickFolder: () => call('pick_folder'),
    dropFiles: () => { const paths = dropped; dropped = []; return call('import', { paths }); },
    importPaths: paths => call('import', { paths }),
    paste: async () => {
      const data = await pasted; pasted = Promise.resolve({ names: [], images: [] });
      const files = data.names.length ? await call('paste_files', { names: data.names }) : { none: true };
      return files && !files.none ? files : importImages(data.images);
    },
    pasteImages: images => importImages(images || []),
    preview: id => call('preview', { id }),
    process: (ids, options) => call('process', { ids, options }),
    cancel: () => call('cancel'),
    quit: () => call('quit'),
    cancelItem: id => call('cancel_item', { id }),
    remove: ids => call('remove', { ids }),
    save: (kind, ids, suffix, sizes, options) => call('save', { kind, ids, suffix, sizes, options }),
    watch: (options, stop) => call('watch', { options, stop }),
    shellMenu: enable => call('shell_menu', { enable }),
    preferences: prefs => call('preferences', { prefs }),
    reveal: path => call('reveal', { path }),
    checkUpdate: () => call('check_update'),
    openReleases: () => call('open_releases'),
    onEvent: callback => { let stop = () => {}; T().event.listen('studio-event', e => callback(e.payload)).then(u => { stop = u; }); return () => stop(); },
  });

  // Frameless window: draw the Windows caption buttons and make the toolbars drag the window.
  const glyph = { min: '', max: '', restore: '', close: '' };
  const style = `:root{--caption-w:138px}
.wc{position:fixed;top:0;right:0;direction:ltr;display:flex;align-items:center;justify-content:flex-end;gap:4px;width:var(--caption-w);height:52px;padding-right:12px;box-sizing:border-box;z-index:2147483000;-webkit-app-region:no-drag}
.wc button{all:unset;width:28px;height:28px;border-radius:6px;display:grid;place-items:center;font:10px 'Segoe Fluent Icons','Segoe MDL2 Assets';color:var(--ink-2);transition:background-color var(--t-state) ease,color var(--t-state) ease,transform var(--t-press) ease}
.wc button:hover{background:var(--track-strong);color:var(--ink)}.wc button:active{background:var(--track-strong);transform:scale(.94)}
.wc .x:hover{background:#c42b1c;color:#fff}.wc .x:active{background:#a52819;color:#fff}
.wc button:focus-visible{outline:2px solid var(--ring);outline-offset:1px}`;
  const controls = () => {
    const w = T().window.getCurrentWindow();
    const s = document.createElement('style'); s.textContent = style; document.head.append(s);
    const bar = document.createElement('div'); bar.className = 'wc';
    const btn = (cls, label, text, fn) => { const b = document.createElement('button'); b.className = cls; b.setAttribute('aria-label', label); b.textContent = text; b.onclick = fn; bar.append(b); return b; };
    btn('', 'Minimize', glyph.min, () => w.minimize());
    const max = btn('', 'Maximize', glyph.max, () => w.toggleMaximize());
    btn('x', 'Close', glyph.close, () => w.close());
    document.body.append(bar);
    const sync = async () => { const m = await w.isMaximized(); max.textContent = m ? glyph.restore : glyph.max; max.setAttribute('aria-label', m ? 'Restore' : 'Maximize'); };
    w.onResized(sync); sync();
    const interactive = 'button,input,select,label,a,textarea,[role=button],[contenteditable]';
    document.addEventListener('mousedown', e => {
      if (e.button !== 0 || !e.target.closest?.('.drag') || e.target.closest(interactive)) return;
      if (e.detail === 2) w.toggleMaximize(); else w.startDragging();
    });
  };
  document.addEventListener('DOMContentLoaded', () => { listen(); controls(); }, { once: true });
})();
