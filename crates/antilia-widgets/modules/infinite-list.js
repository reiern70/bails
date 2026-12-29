/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/infinite-list.ts by widgets/scripts/build.mjs. Apache-2.0. */
const LIST='[data-antilia-infinite-list]';const ENTRY='article[data-key]';const MORE='a.json-infinite-list-more';const STATUS='[role="status"]';const ACTION='[data-dt-action]';const OWN_CLICK='a[href], button, input, select, textarea, label, summary, [contenteditable]';const SCROLLING='json-infinite-list--scrolling';const HEIGHT_PATTERN=/^\d{1,4}(px|%|vh)$/;const LOADING='json-infinite-list-loading';const MORE_ACTION='_antilia-more';const TOP_CALL='antilia-infinite-list-top';const ADDED_CALL='antilia-infinite-list-added';const FIT_CALL='antilia-infinite-list-fit';const COUNT='data-antilia-count';const ROWS='data-antilia-rows';const FIRST='data-antilia-first';const HAS_MORE='data-antilia-more';const UPWARDS='data-antilia-upwards';const AT_END=24;const TIMER_EVENT='timer';const MOST_SENT=1024;const loading=new Set();const failed=new WeakSet();const short=new Set();const places=new Map();let scanning=false;const observers=new Map();function listOf(element){return element.closest(LIST);}
function entriesOf(list){return Array.from(list.querySelectorAll(ENTRY)).filter((entry)=>listOf(entry)===list);}
function isUpwards(list){return list.hasAttribute(UPWARDS);}
function offsetOf(list,entry){return entry.getBoundingClientRect().top-list.getBoundingClientRect().top;}
function heldBy(list){const entries=entriesOf(list);const keys=[entries[0],entries.at(-1)].map((entry)=>entry?.getAttribute('data-key')??'');return JSON.stringify([list.scrollHeight,entries.length,...keys]);}
function remember(list,atEnd=false){const entry=entriesOf(list).find((each)=>offsetOf(list,each)+each.offsetHeight>0);places.set(list.id,{list,parent:list.parentElement,scroll:list.scrollTop,held:heldBy(list),atEnd:atEnd||list.scrollHeight-list.scrollTop-list.clientHeight<=AT_END,key:entry?.getAttribute('data-key')??null,top:entry?offsetOf(list,entry):0,});}
function note(list){const was=places.get(list.id);if(was?.list===list&&was.parent===list.parentElement&&was.held===heldBy(list)&&was.scroll!==list.scrollTop){remember(list);}}
function restore(list){const was=places.get(list.id);const entry=was&&!was.atEnd?entriesOf(list).find((each)=>each.getAttribute('data-key')===was.key):undefined;if(was&&entry){list.scrollTop+=offsetOf(list,entry)-was.top;}
const toEnd=!was||was.atEnd;if(toEnd){list.scrollTop=list.scrollHeight;}
remember(list,toEnd);}
function still(list,change){if(!isUpwards(list)){change();return;}
note(list);change();restore(list);}
function scrolled(event){if(event.target instanceof HTMLElement&&event.target.matches(`${LIST}[${UPWARDS}]`)){note(event.target);if(places.get(event.target.id)?.parent!==event.target.parentElement){restore(event.target);}}}
function send(list,action,key){if(action.length>MOST_SENT||(key!==null&&key.length>MOST_SENT)){return false;}
const fields={action};if(key!==null){fields.key=key;}
if(action===MORE_ACTION){const entries=entriesOf(list);fields.shown=String(entries.length);const last=entries.at(isUpwards(list)?0:-1)?.getAttribute('data-key')??'';if(last.length<=MOST_SENT){fields.last=last;}}
return window.Bails?.fire(list,'action',fields)??false;}
function more(list,clicked){if(clicked){failed.delete(list);}
if(loading.has(list)||failed.has(list)||!list.hasAttribute('data-bails-on-action')){return;}
loading.add(list);const status=list.querySelector(`:scope > ${STATUS}`);if(status){still(list,()=>{status.textContent=list.getAttribute('data-antilia-loading')??'';status.classList.add(LOADING);status.hidden=false;});}
list.setAttribute('aria-busy','true');if(!send(list,MORE_ACTION,null)){done(list);}}
function done(list){loading.delete(list);list.setAttribute('aria-busy','false');const status=list.querySelector(`:scope > ${STATUS}`);if(status?.classList.contains(LOADING)){still(list,()=>{status.classList.remove(LOADING);status.textContent='';status.hidden=true;});}}
function seen(entries){for(const entry of entries){const list=entry.isIntersecting?listOf(entry.target):null;if(list){more(list,false);}}}
function observer(root){let found=observers.get(root);if(!found){found=new IntersectionObserver(seen,{root,rootMargin:'80px 0px'});observers.set(root,found);}
return found;}
function scan(){scanning=false;for(const list of document.querySelectorAll(`${LIST}[data-antilia-height]`)){const height=list.getAttribute('data-antilia-height')??'';if(HEIGHT_PATTERN.test(height)){list.style.height=height;}}
for(const list of document.querySelectorAll(`${LIST}[${UPWARDS}]`)){list.style.setProperty('overflow-anchor','none');note(list);restore(list);}
if(typeof IntersectionObserver!=='function'){return;}
for(const each of observers.values()){each.disconnect();}
observers.clear();for(const list of document.querySelectorAll(LIST)){const link=list.querySelector(`:scope > ${MORE}`);if(link&&(!isUpwards(list)||document.readyState==='complete')){observer(list.classList.contains(SCROLLING)?list:null).observe(link);}}}
function rescan(){if(!scanning){scanning=true;queueMicrotask(scan);}}
function click(event){if(event.defaultPrevented||event.button!==0||!(event.target instanceof Element)){return;}
const element=event.target.closest(ACTION);const list=element&&listOf(element);if(!element||!list){return;}
const own=event.target.closest(OWN_CLICK);if(own&&own!==element&&element.contains(own)){return;}
const action=element.getAttribute('data-dt-action')??'';if(action===MORE_ACTION){event.preventDefault();more(list,true);return;}
const entry=element.closest(ENTRY);if(!entry||listOf(entry)!==list||!action){return;}
if(send(list,action,entry.getAttribute('data-key'))){event.preventDefault();}}
function keydown(event){if(event.defaultPrevented||!(event.target instanceof Element)){return;}
const entry=event.target.closest(ENTRY);const list=entry&&listOf(entry);if(!entry||!list){return;}
if(event.key==='Enter'&&event.target===entry){const action=entry.getAttribute('data-dt-action');if(action&&send(list,action,entry.getAttribute('data-key'))){event.preventDefault();}}else if(event.key==='PageDown'||event.key==='PageUp'){const entries=entriesOf(list);const at=entries.indexOf(entry);const next=entries[event.key==='PageDown'?at+1:at-1];if(next){event.preventDefault();next.focus();}}}
function top(target){const element=typeof target?.id==='string'?document.getElementById(target.id):null;if(!element?.matches(LIST)){return;}
if(element.classList.contains(SCROLLING)){element.scrollTop=isUpwards(element)?element.scrollHeight:0;if(isUpwards(element)){remember(element,true);}}else if(element.getBoundingClientRect().top<0){element.scrollIntoView();}}
function added(target){const list=typeof target?.id==='string'?document.getElementById(target.id):null;const box=list&&document.getElementById(`${list.id}:entries`);if(!list?.matches(LIST)||!box||box.parentElement!==list){return;}
still(list,()=>insert(list,box));}
function insert(list,box){const status=list.querySelector(`:scope > ${STATUS}`);const shown=entriesOf(list).filter((entry)=>!box.contains(entry));const keys=new Set(shown.map((entry)=>entry.getAttribute('data-key')));const fresh=Array.from(box.querySelectorAll(`:scope > ${ENTRY}`));const count=fresh[0]?.getAttribute('aria-setsize');const before=isUpwards(list)?(shown[0]??box):status;for(const entry of fresh){if(!keys.has(entry.getAttribute('data-key'))){list.insertBefore(entry,before);}}
for(const entry of shown){if(count&&entry.getAttribute('aria-setsize')!==count){entry.setAttribute('aria-setsize',count);}}
const end=box.querySelector(`:scope > ${STATUS}`);if(status&&end){status.className=end.className;status.textContent=end.textContent;status.hidden=end.hidden;}
if(!box.querySelector(`:scope > ${MORE}`)){list.querySelector(`:scope > ${MORE}`)?.remove();}
box.remove();}
function fit(target){const list=typeof target?.id==='string'?document.getElementById(target.id):null;const status=list?.querySelector(`:scope > ${STATUS}`);if(!list?.matches(LIST)||!status?.hasAttribute(COUNT)){return;}
const upwards=isUpwards(list);for(const entry of upwards?[]:entriesOf(list)){if(status.compareDocumentPosition(entry)&Node.DOCUMENT_POSITION_FOLLOWING){list.insertBefore(entry,status);}}
const entries=entriesOf(list);const count=status.getAttribute(COUNT)??'';const first=upwards?Number(count)-entries.length+1:Number(status.getAttribute(FIRST));for(const[index,entry]of entries.entries()){const place=String(first+index);if(entry.getAttribute('aria-posinset')!==place){entry.setAttribute('aria-posinset',place);}
if(entry.getAttribute('aria-setsize')!==count){entry.setAttribute('aria-setsize',count);}}
const link=list.querySelector(`:scope > ${MORE}`);const has=status.hasAttribute(HAS_MORE);if(!has){link?.remove();}
if(target.fill===true&&(has?!link:entries.length<Number(status.getAttribute(ROWS)))){short.add(list);}}
function isTick(call){return(call)?.e===TIMER_EVENT;}
function start(){document.addEventListener('click',click);document.addEventListener('keydown',keydown);document.addEventListener('scroll',scrolled,{capture:true,passive:true});window.addEventListener('load',rescan);const bails=window.Bails;bails?.register(TOP_CALL,top);bails?.register(ADDED_CALL,added);bails?.register(FIT_CALL,fit);bails?.onNodeAdded(rescan);bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_FAILURE??'/ajax/call/failure',(_,call)=>{if(isTick(call)){return;}
for(const list of loading){failed.add(list);}});bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE??'/ajax/call/done',(_,call)=>{if(!isTick(call)){for(const list of Array.from(loading)){done(list);}}
for(const list of Array.from(short)){short.delete(list);if(list.isConnected){more(list,true);}}
rescan();});scan();}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
