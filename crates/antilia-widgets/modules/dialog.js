/* The browser side of the widgets of antilia-widgets, built from widgets/src/dialog.ts and the modules of @antilia/rendered in widgets/vendor/antilia-rendered-v11.0.0-RC30.tgz by widgets/scripts/build.mjs. Apache-2.0. */
const{bailsAdapter}=(()=>{var CALL_NAME=/^[a-z][a-z0-9.-]*$/;var noServer=Object.freeze({name:"none",fire:()=>false,takes:()=>false,onNodeAdded:()=>()=>void 0,onNodeRemoving:()=>()=>void 0,onCall:()=>()=>void 0,register:(name)=>{checkCallName(name);return()=>void 0;},resourceUrl:()=>null,token:()=>null,headers:()=>Object.freeze({})});var EVENT=/^[a-z][a-z0-9-]*$/;function fieldsOf(fields={}){const list=[];for(const[name,value]of Object.entries(fields)){const values=Array.isArray(value)?value:[value];for(const each of values){if(each!==null&&each!==void 0){list.push({name,value:String(each)});}}}
return list;}
function routeOf(element,prefix,event){return EVENT.test(event)?element.closest(`[${prefix}${event}]`):null;}
function checkCallName(name){if(typeof name!=="string"||!CALL_NAME.test(name)){throw new TypeError(`@antilia/rendered: "${String(name)}" is no name of a function an answer calls`);}}
function sameOrigin(url,document2){if(url===null||url.trim()===""){return null;}
try{const resolved=new URL(url,document2.baseURI);const page=new URL(document2.URL);return(resolved.protocol==="http:"||resolved.protocol==="https:")&&resolved.origin===page.origin?url:null;}catch{return null;}}
function withQuery(url,fields={}){const pairs=fieldsOf(fields).map(({name,value})=>`${encodeURIComponent(name)}=${encodeURIComponent(value)}`);if(pairs.length===0){return url;}
const hash=url.indexOf("#");const path=hash<0?url:url.slice(0,hash);const fragment=hash<0?"":url.slice(hash);const joint=!path.includes("?")?"?":path.endsWith("?")||path.endsWith("&")?"":"&";return`${path}${joint}${pairs.join("&")}${fragment}`;}
function fieldsFrom(sent){const pairs=Array.isArray(sent)?sent.flatMap((each)=>{const{name,value}=each??{};return typeof name==="string"?[[name,value]]:[];}):typeof sent==="object"&&sent!==null?Object.entries(sent):[];const fields={};for(const[name,value]of pairs){const values=(Array.isArray(value)?value:[value]).filter((each)=>["string","number","boolean"].includes(typeof each));for(const each of values){const before=fields[name];fields[name]=before===void 0?each:[...Array.isArray(before)?before:[before],each];}}
for(const value of Object.values(fields)){if(Array.isArray(value)){Object.freeze(value);}}
return Object.freeze(fields);}
var calls=new WeakMap();function callOf(kept,read){if(typeof kept!=="object"||kept===null){return null;}
let call=calls.get(kept);if(!call){const made=read(kept);if(!made){return null;}
call=Object.freeze({element:made.element,event:made.event,fields:made.fields});calls.set(kept,call);}
return call;}
var BAILS_EVENT_PREFIX="data-bails-on-";var BAILS_TOKEN="bails-token";var BAILS_TOKEN_HEADER="Bails-Token";var BAILS_STATE="bails-state";var BAILS_STATE_PARAM="s";var CALL_TOPICS=[["start","AJAX_CALL_INIT","/ajax/call/init"],["success","AJAX_CALL_SUCCESS","/ajax/call/success"],["done","AJAX_CALL_DONE","/ajax/call/done"]];var registered=new WeakMap();function pageClient(){return window.Bails;}
function meta(name){return document.querySelector(`meta[name="${name}"]`)?.getAttribute("content")||null;}
function readCall(kept){const{element,e,ep}=kept;return element instanceof Element&&typeof e==="string"?{element,event:e,fields:fieldsFrom(ep)}:null;}
function bailsAdapter(client=pageClient){return{name:"bails",fire(element,event,fields){const bails=client();return!!bails&&routeOf(element,BAILS_EVENT_PREFIX,event)!==null&&bails.fire(element,event,fields);},takes(element,event){return!!client()&&routeOf(element,BAILS_EVENT_PREFIX,event)===element;},onNodeAdded(listener){return client()?.onNodeAdded(listener)??(()=>void 0);},onNodeRemoving(listener){return client()?.onNodeRemoving?.(listener)??(()=>void 0);},onCall(listener){const events=client()?.Event;if(!events?.subscribe){return()=>void 0;}
const stops=CALL_TOPICS.map(([phase,key,topic])=>events.subscribe(events.Topic?.[key]??topic,(_event,kept)=>{const call=callOf(kept,readCall);if(call){listener(call,phase);}}));return()=>stops.forEach((stop)=>stop());},register(name,fn){checkCallName(name);const bails=client();if(!bails?.register){return()=>void 0;}
const names=registered.get(bails)??new Set();registered.set(bails,names);if(names.has(name)){throw new Error(`@antilia/rendered: a function is registered as "${name}" already`);}
names.add(name);let live=true;bails.register(name,(args)=>{if(live){fn(args);}});return()=>{if(live){live=false;names.delete(name);}};},resourceUrl(url,fields={}){const own=sameOrigin(url,document);const state=meta(BAILS_STATE);return own===null?null:withQuery(own,state===null?fields:{...fields,[BAILS_STATE_PARAM]:state});},token(){return meta(BAILS_TOKEN);},headers(){const token=meta(BAILS_TOKEN);const headers=token===null?{}:{[BAILS_TOKEN_HEADER]:token};return Object.freeze(headers);}};}
return{bailsAdapter};})();const{startDialogs}=(()=>{var MODIFIED_ATTRIBUTE="data-modified";var FIELDS="input, textarea, select";function regionOf(node,part){for(let at=node;at;at=at.parentElement){const said=at.getAttribute(MODIFIED_ATTRIBUTE);if(said==="false"||said==="auto"){return said;}
if(at===part){return null;}}
return null;}
function changed(field){const name=field.tagName;if(name==="INPUT"){const input=field;if(input.type==="checkbox"||input.type==="radio"){return input.checked!==input.defaultChecked;}
const valued=!["button","submit","reset","image","hidden","file"].includes(input.type);return valued&&input.value!==input.defaultValue;}
if(name==="TEXTAREA"){const area=field;return area.value!==area.defaultValue;}
if(name==="SELECT"){const options=Array.from(field.options);if(!field.multiple&&!options.some((option)=>option.defaultSelected)){return field.selectedIndex>0;}
return options.some((option)=>option.selected!==option.defaultSelected);}
return false;}
function modifiedIn(part){const marks=[part,...Array.from(part.querySelectorAll(`[${MODIFIED_ATTRIBUTE}]`))];if(marks.some((mark2)=>["","true"].includes(mark2.getAttribute(MODIFIED_ATTRIBUTE)??"false")&&regionOf(mark2===part?null:mark2.parentElement,part)!=="false")){return true;}
const fields=Array.from(part.querySelectorAll(FIELDS));return fields.some((field)=>regionOf(field,part)!=="false"&&changed(field));}
var HOST="data-antilia-dialog";var ESCAPE="data-close-on-escape";var BACKDROP="data-close-on-click";var TRAP="data-trap-focus";var WIDTH="data-width";var CLOSE_LABEL="data-close-label";var ON_REQUEST="data-close-on-request";var CLOSER="data-modal-close";var CLOSE="close";var CLOSING="closing";var OVERLAY="modal-dialog-overlay";var DIALOG="modal-dialog";var HEADER="modal-dialog-header";var TITLE="modal-dialog-title";var CROSS="modal-dialog-close";var DRAGGABLE="modal-dialog-draggable";var DRAGGING="modal-dialog-dragging";var FOLDABLE="modal-dialog-foldable";var FOLDED="modal-dialog-folded";var TRAPPING="modal-dialog-trap";var LENGTH=/^\d{1,5}(?:\.\d{1,4})?(?:px|%|rem|em|vw|ch)$/;var FOCUSABLE=["a[href]","area[href]","button",'input:not([type="hidden"])',"select","textarea","iframe","summary","[tabindex]",'[contenteditable]:not([contenteditable="false"])'].join(", ");var FIELD="input, select, textarea, [contenteditable]";var INTERACTIVE="a[href], button, input, select, textarea, label, summary, [contenteditable]";var observers=new WeakMap();var started=new WeakMap();function keyOf(host){return host.id||host;}
function hostOf(node){return node instanceof Element?node.closest(`[${HOST}]`):null;}
function partsOf(host){const overlay=host.querySelector(`:scope > .${OVERLAY}`);const dialog=overlay?.querySelector(`:scope > .${DIALOG}`);return overlay&&dialog?{overlay,dialog}:null;}
function hostOfDialog(dialog){const host=dialog?.parentElement?.parentElement;return host?.hasAttribute(HOST)&&partsOf(host)?.dialog===dialog?host:null;}
function ownPart(dialog,node,selector){const part=node instanceof Element?node.closest(selector):null;return part&&part.closest(`.${DIALOG}`)===dialog?part:null;}
function headerOf(dialog){const headers=Array.from(dialog.querySelectorAll(`.${HEADER}`));return headers.find((header)=>header.closest(`.${DIALOG}`)===dialog)??null;}
function shown(host){const parts=partsOf(host);return!!parts&&!parts.overlay.hidden;}
function opened(page){const order=(host)=>page.memories.get(keyOf(host))?.order??0;return Array.from(page.document.querySelectorAll(`[${HOST}]`)).filter((host)=>shown(host)&&page.memories.has(keyOf(host))).sort((one,other)=>order(one)-order(other));}
function top(page){return opened(page).at(-1)??null;}
function popover(overlay){return overlay.hasAttribute("popover")&&typeof overlay.showPopover==="function";}
function raise(page){let above=false;for(const host of opened(page)){const{overlay}=partsOf(host);if(!popover(overlay)){continue;}
const open=overlay.matches(":popover-open");if(open&&above){overlay.hidePopover();}
if(!open||above){overlay.showPopover();above=true;}}
for(const host of page.document.querySelectorAll(`[${HOST}]`)){const overlay=partsOf(host)?.overlay;if(overlay&&overlay.hidden&&popover(overlay)&&overlay.matches(":popover-open")){overlay.hidePopover();}}}
function focusables(dialog){return Array.from(dialog.querySelectorAll(FOCUSABLE)).filter((element)=>element.tabIndex>=0&&!element.disabled&&!element.closest("[hidden], [inert]")&&element.closest(`.${DIALOG}`)===dialog&&element.getClientRects().length>0);}
function focusDialog(dialog){if(!dialog.hasAttribute("tabindex")){dialog.setAttribute("tabindex","-1");}
dialog.focus();}
function focusFirst(dialog){const elements=focusables(dialog);const first=elements.find((element)=>element.matches(FIELD))??elements.find((element)=>!element.classList.contains(CROSS))??elements[0];if(first){first.focus();}else{focusDialog(dialog);}}
function lost(host){const active=host.ownerDocument.activeElement;return!active||active===host.ownerDocument.body||!active.isConnected||host.contains(active);}
function giveBack(page,memory){const opener=memory.opener?.isConnected?memory.opener:memory.openerId?page.document.getElementById(memory.openerId):null;if(opener instanceof HTMLElement&&opener.getClientRects().length>0&&!opener.closest("[hidden], [inert]")){opener.focus();return;}
const host=top(page);const parts=host&&partsOf(host);if(parts){focusFirst(parts.dialog);}}
function set(element,name,value){if(value===null){if(element.hasAttribute(name)){element.removeAttribute(name);}}else if(element.getAttribute(name)!==value){element.setAttribute(name,value);}}
function style(element,name,value){if(element.style.getPropertyValue(name)===value){return;}
if(value){element.style.setProperty(name,value);}else{element.style.removeProperty(name);}}
function toggle(element,name,on){if(element.classList.contains(name)!==on){element.classList.toggle(name,on);}}
function mark(page){raise(page);const above=top(page);for(const host of page.document.querySelectorAll(`[${HOST}]`)){const parts=partsOf(host);if(parts){toggle(parts.dialog,TRAPPING,host===above&&host.hasAttribute(TRAP));observers.get(host)?.takeRecords();}}}
function restore(page,host){const memory=page.memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts){return;}
const{overlay,dialog}=parts;set(overlay,"hidden",memory.closing?"":null);style(dialog,"left",memory.left);style(dialog,"top",memory.top);const width=host.getAttribute(WIDTH)??"";style(dialog,"width",LENGTH.test(width)?width:"");toggle(dialog,DRAGGING,memory.dragging);toggle(dialog,FOLDED,memory.folded===true);if(memory.folded!==null){const header=headerOf(dialog);if(header){set(header,"aria-expanded",String(!memory.folded));}}
const label=host.getAttribute(CLOSE_LABEL);if(label){for(const cross of dialog.querySelectorAll(`.${CROSS}`)){if(cross.closest(`.${DIALOG}`)===dialog&&!cross.hasAttribute("title")){cross.setAttribute("title",label);if(!cross.hasAttribute("aria-label")){cross.setAttribute("aria-label",label);}}}}
const name=dialog.getAttribute("aria-label");if(!dialog.hasAttribute("aria-labelledby")&&(name===null||memory.name!==""&&name===memory.name)){const title=Array.from(dialog.querySelectorAll(`.${TITLE}`)).find((element)=>element.closest(`.${DIALOG}`)===dialog);memory.name=title&&!title.id?(title.textContent??"").replace(/\s+/g," ").trim():"";set(dialog,"aria-label",memory.name||null);if(title?.id){dialog.setAttribute("aria-labelledby",title.id);}}
observers.get(host)?.takeRecords();}
function sync(page,host){const key=keyOf(host);const memory=page.memories.get(key);const parts=partsOf(host);if(!parts){if(memory){page.memories.delete(key);if(lost(host)){giveBack(page,memory);}}
mark(page);return;}
const opened2=host.getAttribute(HOST)??"";if(memory&&memory.opened===opened2){restore(page,host);mark(page);return;}
const active=page.document.activeElement;const outside=active instanceof HTMLElement&&active!==page.document.body&&!host.contains(active);const opener=outside?active:memory?.opener??null;page.memories.set(key,{opened:opened2,opener,openerId:outside?active.id:memory?.openerId??"",inside:null,left:"",top:"",folded:null,dragging:false,name:memory?.name??"",closing:false,back:null,pending:memory?.pending??0,order:++page.openings});restore(page,host);mark(page);if(host.hasAttribute(TRAP)&&host===top(page)){focusFirst(parts.dialog);}}
function requestClose(page,host){const memory=page.memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts||memory.closing){return;}
if(host.hasAttribute(ON_REQUEST)){if(page.adapter.takes(host,CLOSING)){page.adapter.fire(host,CLOSING,{modified:modifiedIn(parts.dialog)});}
return;}
if(!page.adapter.takes(host,CLOSE)||!page.adapter.fire(host,CLOSE)){return;}
const active=page.document.activeElement;memory.back=active instanceof HTMLElement&&parts.dialog.contains(active)?active:null;memory.closing=true;memory.pending+=1;endDrag(page);restore(page,host);mark(page);giveBack(page,memory);}
function closing(call){return call.event===CLOSE&&call.element instanceof HTMLElement&&call.element.hasAttribute(HOST)?call.element:null;}
function onCall(page,call,phase){const host=closing(call);if(host&&phase==="done"){done(page,host);}}
function done(page,closed){const key=keyOf(closed);const memory=page.memories.get(key);if(!memory){return;}
memory.pending=Math.max(0,memory.pending-1);const host=closed.isConnected?closed:typeof key==="string"?page.document.getElementById(key):null;const parts=host&&partsOf(host);if(memory.pending>0||!memory.closing||!parts||host.getAttribute(HOST)!==memory.opened){return;}
memory.closing=false;restore(page,host);mark(page);if(memory.back?.isConnected&&parts.dialog.contains(memory.back)){memory.back.focus();}else{focusFirst(parts.dialog);}}
function moveBy(page,host,x,y){const memory=page.memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts){return;}
const{dialog}=parts;const box=dialog.getBoundingClientRect();const header=headerOf(dialog);const kept=header?header.getBoundingClientRect().bottom-box.top:box.height;const view=page.document.documentElement;const within=(value,most)=>Math.min(Math.max(value,0),Math.max(0,most));const left=within(box.left+x,view.clientWidth-box.width);const top2=within(box.top+y,view.clientHeight-kept);const around=dialog.offsetParent?.getBoundingClientRect()??{left:0,top:0};const computed=page.view.getComputedStyle(dialog);memory.left=`${left - around.left - (parseFloat(computed.marginLeft) || 0)}px`;memory.top=`${top2 - around.top - (parseFloat(computed.marginTop) || 0)}px`;restore(page,host);}
function endDrag(page){if(!page.drag){return;}
const{host}=page.drag;page.drag=null;const memory=page.memories.get(keyOf(host));if(memory){memory.dragging=false;restore(page,host);}}
function start(page,host){if(!observers.has(host)){const observer=new page.view.MutationObserver(()=>sync(page,host));observer.observe(host,{subtree:true,childList:true,characterData:true,attributes:true,attributeFilter:["hidden","class","style","title","aria-label","aria-labelledby","aria-expanded","id",HOST,WIDTH]});observers.set(host,observer);}
sync(page,host);}
function stopWatching(host){observers.get(host)?.disconnect();observers.delete(host);}
function added(page,element){const around=hostOf(element);if(around){start(page,around);}
for(const host of element.querySelectorAll(`[${HOST}]`)){start(page,host);}}
function removing(page,element){const hosts=element.hasAttribute(HOST)?[element]:Array.from(element.querySelectorAll(`[${HOST}]`));for(const host of hosts){stopWatching(host);page.view.queueMicrotask(()=>{const key=keyOf(host);const memory=page.memories.get(key);const again=typeof key==="string"?page.document.getElementById(key):null;if(memory&&!again?.hasAttribute(HOST)){page.memories.delete(key);if(lost(host)){giveBack(page,memory);}
mark(page);}});}}
function onKey(page,event){if(event.defaultPrevented||event.isComposing){return;}
const host=top(page);const parts=host&&partsOf(host);if(!host||!parts){return;}
const{dialog}=parts;const inside=event.target instanceof Node&&dialog.contains(event.target);if(event.key==="Escape"){if(inside&&host.hasAttribute(ESCAPE)){event.preventDefault();requestClose(page,host);}
return;}
if(event.key!=="Tab"||!host.hasAttribute(TRAP)||event.altKey||event.ctrlKey||event.metaKey){return;}
const elements=focusables(dialog);if(elements.length===0){event.preventDefault();focusDialog(dialog);return;}
const first=elements[0];const last=elements[elements.length-1];const target=event.target;if(event.shiftKey?!inside||target===first||target===dialog:!inside||target===last){event.preventDefault();(event.shiftKey?last:first).focus();}}
function onFocusIn(page,event){const host=top(page);const parts=host&&partsOf(host);if(!host||!parts){return;}
const memory=page.memories.get(keyOf(host));const target=event.target;if(target instanceof HTMLElement&&parts.dialog.contains(target)){if(memory){memory.inside=target;}
return;}
if(!host.hasAttribute(TRAP)||!(target instanceof Node)||target===page.document.body){return;}
if(memory?.inside?.isConnected&&parts.dialog.contains(memory.inside)&&memory.inside.getClientRects().length>0){memory.inside.focus();}else{focusFirst(parts.dialog);}}
function onClick(page,event){const target=event.target;if(target instanceof HTMLElement&&target.classList.contains(OVERLAY)){const host2=target.parentElement;if(host2&&host2===top(page)&&host2.hasAttribute(BACKDROP)&&page.pressed===target){requestClose(page,host2);}
return;}
const closer=target instanceof Element?target.closest(`.${CROSS}, [${CLOSER}]`):null;const host=closer&&hostOfDialog(closer.closest(`.${DIALOG}`));if(!closer||!host){return;}
event.preventDefault();requestClose(page,host);}
function onPointerDown(page,event){if(event.button!==0||page.drag){return;}
const dialog=event.target instanceof Element?event.target.closest(`.${DIALOG}`):null;const host=hostOfDialog(dialog);const header=dialog&&ownPart(dialog,event.target,`.${HEADER}`);if(!dialog||!host||!header||!dialog.classList.contains(DRAGGABLE)){return;}
if(event.target instanceof Element&&event.target.closest(INTERACTIVE)){return;}
const memory=page.memories.get(keyOf(host));if(!memory||memory.closing){return;}
header.setPointerCapture?.(event.pointerId);page.drag={host,pointer:event.pointerId,x:event.clientX,y:event.clientY};memory.dragging=true;restore(page,host);}
function onPointerMove(page,event){const drag=page.drag;if(!drag||event.pointerId!==drag.pointer){return;}
const x=event.clientX-drag.x;const y=event.clientY-drag.y;drag.x=event.clientX;drag.y=event.clientY;if(x!==0||y!==0){moveBy(page,drag.host,x,y);}}
function onDoubleClick(page,event){const dialog=event.target instanceof Element?event.target.closest(`.${DIALOG}`):null;const host=hostOfDialog(dialog);if(!dialog||!host||!dialog.classList.contains(FOLDABLE)||!ownPart(dialog,event.target,`.${HEADER}`)){return;}
if(event.target instanceof Element&&event.target.closest(INTERACTIVE)){return;}
const memory=page.memories.get(keyOf(host));if(!memory||memory.closing){return;}
memory.folded=!(memory.folded??false);restore(page,host);const active=page.document.activeElement;const hidden=active instanceof HTMLElement&&dialog.contains(active)&&active.getClientRects().length===0;if(memory.folded&&hidden){focusDialog(dialog);}}
function startDialogs(adapter,document=window.document){const running=started.get(document);if(running){return running;}
const view=document.defaultView??window;const page={adapter,document,view,memories:new Map(),pressed:null,drag:null,openings:0};const listening=new AbortController();const options={signal:listening.signal};view.addEventListener("keydown",(event)=>onKey(page,event),options);document.addEventListener("focusin",(event)=>onFocusIn(page,event),options);document.addEventListener("pointerdown",(event)=>{page.pressed=event.target;},{capture:true,signal:listening.signal});document.addEventListener("click",(event)=>onClick(page,event),options);document.addEventListener("pointerdown",(event)=>onPointerDown(page,event),options);document.addEventListener("pointermove",(event)=>onPointerMove(page,event),options);for(const type of["pointerup","pointercancel","lostpointercapture"]){document.addEventListener(type,(event)=>{if(page.drag&&event.pointerId===page.drag.pointer){endDrag(page);}},options);}
document.addEventListener("dblclick",(event)=>onDoubleClick(page,event),options);const unsubscribe=[adapter.onCall((call,phase)=>onCall(page,call,phase)),adapter.onNodeAdded((element)=>added(page,element)),adapter.onNodeRemoving((element)=>removing(page,element))];for(const host of document.querySelectorAll(`[${HOST}]`)){start(page,host);}
const stop=()=>{if(started.get(document)===stop){started.delete(document);listening.abort();unsubscribe.forEach((each)=>each());for(const host of document.querySelectorAll(`[${HOST}]`)){stopWatching(host);}
page.drag=null;page.memories.clear();}};started.set(document,stop);return stop;}
return{startDialogs};})();startDialogs(bailsAdapter());
