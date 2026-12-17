// Runs before the first paint: apply the saved theme and language so the window never flashes.
(()=>{const b=window.studio?.boot,h=document.documentElement;if(!b)return;h.dataset.theme=b.theme;h.lang=b.language;h.dir=b.language==='ar'?'rtl':'ltr';h.classList.toggle('rtl',b.language==='ar');h.classList.toggle('mica',!!b.mica);})();
