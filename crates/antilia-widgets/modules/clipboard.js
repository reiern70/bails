/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/clipboard.ts by widgets/scripts/build.mjs. Apache-2.0. */
const COPY='data-antilia-copy';const ON='data-antilia-copy-on';const COPIED='data-antilia-copied';const HOST_CLASS='data-antilia-host-class';const MARK='antilia-clipboard-copied';const BUFFER='antilia-clipboard-buffer';const STATUS='antilia-clipboard-status';const SHOWN=1500;const shown=new WeakMap();function copyOf(button,selector){const template=button.querySelector(':scope > template');const part=template?.content.querySelector(selector)?.cloneNode(true);return part instanceof Element?part:null;}
function status(button){const found=document.getElementById(STATUS);if(found){return found;}
const made=copyOf(button,'[role="status"]');if(!(made instanceof HTMLElement)||!document.body){return null;}
made.id=STATUS;document.body.append(made);return made;}
function start(root){const button=root instanceof Element&&root.matches(`[${COPY}]`)?root:root.querySelector(`[${COPY}]`);if(button){status(button);}}
function copyThroughBuffer(text,button){const before=document.activeElement;const buffer=document.createElement('textarea');buffer.className=BUFFER;buffer.value=text;buffer.readOnly=true;buffer.tabIndex=-1;buffer.setAttribute('aria-hidden','true');document.body.append(buffer);try{buffer.select();if(!document.execCommand('copy')){throw new Error('the browser copies nothing');}}finally{buffer.remove();button.focus({preventScroll:true});if(document.activeElement!==button&&before instanceof HTMLElement){before.focus({preventScroll:true});}}}
async function write(text,button){const clipboard=navigator.clipboard;if(clipboard&&typeof clipboard.writeText==='function'){try{await clipboard.writeText(text);return;}catch{}}
copyThroughBuffer(text,button);}
function showMark(button){const before=shown.get(button);if(before){window.clearTimeout(before.timer);before.mark.remove();button.classList.remove(...before.added);}
const mark=copyOf(button,`.${MARK}`);if(!mark){return;}
const classes=(button.getAttribute(HOST_CLASS)??'').split(/\s+/).filter((name)=>name!=='');const added=classes.filter((name)=>!button.classList.contains(name));button.classList.add(...added);button.append(mark);const timer=window.setTimeout(()=>{mark.remove();button.classList.remove(...added);shown.delete(button);},SHOWN);shown.set(button,{mark,added,timer});}
async function copy(button){const text=button.getAttribute(COPY)??'';try{await write(text,button);}catch(problem){console.error('antilia-widgets: the text could not be copied',problem);return;}
showMark(button);const region=status(button);if(region){region.textContent=button.getAttribute(COPIED)??'';}}
function onEvent(event){const target=event.target;const button=target instanceof Element?target.closest(`[${COPY}]`):null;if(!button||(button.getAttribute(ON)??'click')!==event.type){return;}
if(event.type==='dblclick'){window.getSelection()?.removeAllRanges();}
void copy(button);}
document.addEventListener('click',onEvent);document.addEventListener('dblclick',onEvent);window.Bails?.onNodeAdded(start);start(document);
