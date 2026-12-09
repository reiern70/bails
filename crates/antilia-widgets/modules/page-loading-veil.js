/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/page-loading-veil.ts by widgets/scripts/build.mjs. Apache-2.0. */
const VEILED='antilia-page-loading';let lifted=false;function lift(){if(lifted){return;}
lifted=true;window.removeEventListener('DOMContentLoaded',lift);window.removeEventListener('load',lift);for(const element of Array.from(document.getElementsByClassName(VEILED))){element.classList.remove(VEILED);}}
if(document.readyState==='complete'){lift();}else{window.addEventListener('DOMContentLoaded',lift);window.addEventListener('load',lift);}
