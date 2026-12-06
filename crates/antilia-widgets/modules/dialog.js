/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/dialog.ts by widgets/scripts/build.mjs. Apache-2.0. */
const HOST='data-antilia-dialog';const ESCAPE='data-close-on-escape';const BACKDROP='data-close-on-click';const TRAP='data-trap-focus';const WIDTH='data-width';const CLOSE_LABEL='data-close-label';const CLOSER='data-modal-close';const CLOSE='close';const OVERLAY='modal-dialog-overlay';const DIALOG='modal-dialog';const HEADER='modal-dialog-header';const TITLE='modal-dialog-title';const CROSS='modal-dialog-close';const DRAGGABLE='modal-dialog-draggable';const DRAGGING='modal-dialog-dragging';const FOLDABLE='modal-dialog-foldable';const FOLDED='modal-dialog-folded';const TRAPPING='modal-dialog-trap';const LENGTH=/^\d{1,5}(?:\.\d{1,4})?(?:px|%|rem|em|vw|ch)$/;const FOCUSABLE=['a[href]','area[href]','button','input:not([type="hidden"])','select','textarea','iframe','summary','[tabindex]','[contenteditable]:not([contenteditable="false"])'].join(', ');const FIELD='input, select, textarea, [contenteditable]';const INTERACTIVE='a[href], button, input, select, textarea, label, summary, [contenteditable]';const memories=new Map();const observers=new WeakMap();const taken=new WeakSet();let titles=0;let pressed=null;let drag=null;function keyOf(host){return host.id||host;}
function hostOf(node){return node instanceof Element?node.closest(`[${HOST}]`):null;}
function partsOf(host){const overlay=host.querySelector(`:scope > .${OVERLAY}`);const dialog=overlay?.querySelector(`:scope > .${DIALOG}`);return overlay&&dialog?{overlay,dialog}:null;}
function hostOfDialog(dialog){const host=dialog?.parentElement?.parentElement;return host?.hasAttribute(HOST)&&partsOf(host)?.dialog===dialog?host:null;}
function ownPart(dialog,node,selector){const part=node instanceof Element?node.closest(selector):null;return part&&part.closest(`.${DIALOG}`)===dialog?part:null;}
function headerOf(dialog){const headers=Array.from(dialog.querySelectorAll(`.${HEADER}`));return headers.find((header)=>header.closest(`.${DIALOG}`)===dialog)??null;}
function shown(host){const parts=partsOf(host);return!!parts&&!parts.overlay.hidden;}
function top(){const hosts=Array.from(document.querySelectorAll(`[${HOST}]`)).filter(shown);return hosts.at(-1)??null;}
function focusables(dialog){return Array.from(dialog.querySelectorAll(FOCUSABLE)).filter((element)=>element.tabIndex>=0&&!(element).disabled&&!element.closest('[hidden], [inert]')&&element.closest(`.${DIALOG}`)===dialog&&element.getClientRects().length>0);}
function focusDialog(dialog){if(!dialog.hasAttribute('tabindex')){dialog.setAttribute('tabindex','-1');}
dialog.focus();}
function focusFirst(dialog){const elements=focusables(dialog);const first=elements.find((element)=>element.matches(FIELD))??elements.find((element)=>!element.classList.contains(CROSS))??elements[0];if(first){first.focus();}else{focusDialog(dialog);}}
function lost(host){const active=document.activeElement;return!active||active===document.body||!active.isConnected||host.contains(active);}
function giveBack(memory){const opener=memory.opener?.isConnected
?memory.opener
:memory.openerId
?document.getElementById(memory.openerId)
:null;if(opener instanceof HTMLElement&&opener.getClientRects().length>0&&!opener.closest('[hidden], [inert]')){opener.focus();return;}
const host=top();const parts=host&&partsOf(host);if(parts){focusFirst(parts.dialog);}}
function set(element,name,value){if(value===null){if(element.hasAttribute(name)){element.removeAttribute(name);}}else if(element.getAttribute(name)!==value){element.setAttribute(name,value);}}
function style(element,name,value){if(element.style.getPropertyValue(name)===value){return;}
if(value){element.style.setProperty(name,value);}else{element.style.removeProperty(name);}}
function toggle(element,name,on){if(element.classList.contains(name)!==on){element.classList.toggle(name,on);}}
function mark(){const above=top();for(const host of document.querySelectorAll(`[${HOST}]`)){const parts=partsOf(host);if(parts){toggle(parts.dialog,TRAPPING,host===above&&host.hasAttribute(TRAP));observers.get(host)?.takeRecords();}}}
function restore(host){const memory=memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts){return;}
const{overlay,dialog}=parts;set(overlay,'hidden',memory.closing?'':null);style(dialog,'left',memory.left);style(dialog,'top',memory.top);const width=host.getAttribute(WIDTH)??'';style(dialog,'width',LENGTH.test(width)?width:'');toggle(dialog,DRAGGING,memory.dragging);toggle(dialog,FOLDED,memory.folded===true);if(memory.folded!==null){const header=headerOf(dialog);if(header){set(header,'aria-expanded',String(!memory.folded));}}
const label=host.getAttribute(CLOSE_LABEL);if(label){for(const cross of dialog.querySelectorAll(`.${CROSS}`)){if(cross.closest(`.${DIALOG}`)===dialog&&!cross.hasAttribute('title')){cross.setAttribute('title',label);if(!cross.hasAttribute('aria-label')){cross.setAttribute('aria-label',label);}}}}
if(!dialog.hasAttribute('aria-labelledby')&&!dialog.hasAttribute('aria-label')){const title=Array.from(dialog.querySelectorAll(`.${TITLE}`)).find((element)=>element.closest(`.${DIALOG}`)===dialog);if(title){if(!title.id){memory.titleId||=`antilia-dialog-title-${++titles}`;title.id=memory.titleId;}
dialog.setAttribute('aria-labelledby',title.id);}}
observers.get(host)?.takeRecords();}
function sync(host){const key=keyOf(host);const memory=memories.get(key);const parts=partsOf(host);if(!parts){if(memory){memories.delete(key);if(lost(host)){giveBack(memory);}}
mark();return;}
const opened=host.getAttribute(HOST)??'';if(memory&&memory.opened===opened){restore(host);mark();return;}
const active=document.activeElement;const outside=active instanceof HTMLElement&&active!==document.body&&!host.contains(active);const opener=outside?active:(memory?.opener??null);memories.set(key,{opened,opener,openerId:outside?active.id:(memory?.openerId??''),inside:null,left:'',top:'',folded:null,dragging:false,titleId:memory?.titleId??'',closing:false,back:null,pending:memory?.pending??0,refused:false});restore(host);mark();if(host.hasAttribute(TRAP)&&host===top()){focusFirst(parts.dialog);}}
function requestClose(host){const memory=memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts||memory.closing){return;}
if(!host.hasAttribute(`data-bails-on-${CLOSE}`)||!window.Bails?.fire(host,CLOSE)){return;}
const active=document.activeElement;memory.back=active instanceof HTMLElement&&parts.dialog.contains(active)?active:null;memory.closing=true;memory.pending+=1;endDrag();restore(host);mark();giveBack(memory);}
function taking(_event,call){if(call?.e===CLOSE&&call.element instanceof HTMLElement&&call.element.hasAttribute(HOST)){taken.add(call);}}
function done(_event,call){if(call?.e!==CLOSE||!(call.element instanceof HTMLElement)||!call.element.hasAttribute(HOST)){return;}
const host=call.element;const memory=memories.get(keyOf(host));if(!memory){return;}
memory.pending=Math.max(0,memory.pending-1);if(!taken.has(call)){memory.refused=true;}
if(memory.pending>0||!memory.refused){return;}
memory.refused=false;const parts=partsOf(host);if(!memory.closing||!parts||!host.isConnected){return;}
memory.closing=false;restore(host);mark();if(memory.back?.isConnected&&parts.dialog.contains(memory.back)){memory.back.focus();}else{focusFirst(parts.dialog);}}
function moveBy(host,x,y){const memory=memories.get(keyOf(host));const parts=partsOf(host);if(!memory||!parts){return;}
const{dialog}=parts;const box=dialog.getBoundingClientRect();const header=headerOf(dialog);const kept=header?header.getBoundingClientRect().bottom-box.top:box.height;const view=document.documentElement;const within=(value,most)=>Math.min(Math.max(value,0),Math.max(0,most));const left=within(box.left+x,view.clientWidth-box.width);const top=within(box.top+y,view.clientHeight-kept);const around=dialog.offsetParent?.getBoundingClientRect()??{left:0,top:0};const computed=getComputedStyle(dialog);memory.left=`${left - around.left - (parseFloat(computed.marginLeft) || 0)}px`;memory.top=`${top - around.top - (parseFloat(computed.marginTop) || 0)}px`;restore(host);}
function endDrag(){if(!drag){return;}
const{host}=drag;drag=null;const memory=memories.get(keyOf(host));if(memory){memory.dragging=false;restore(host);}}
function start(host){if(!observers.has(host)){const observer=new MutationObserver(()=>sync(host));observer.observe(host,{subtree:true,childList:true,attributes:true,attributeFilter:['hidden','class','style','title','aria-label','aria-labelledby','aria-expanded','id',HOST,WIDTH]});observers.set(host,observer);}
sync(host);}
function added(element){const around=hostOf(element);if(around){start(around);}
for(const host of element.querySelectorAll(`[${HOST}]`)){start(host);}}
function removing(element){const hosts=element.hasAttribute(HOST)
?[element]
:Array.from(element.querySelectorAll(`[${HOST}]`));for(const host of hosts){observers.get(host)?.disconnect();observers.delete(host);queueMicrotask(()=>{const key=keyOf(host);const memory=memories.get(key);const again=typeof key==='string'?document.getElementById(key):null;if(memory&&!again?.hasAttribute(HOST)){memories.delete(key);if(lost(host)){giveBack(memory);}
mark();}});}}
window.addEventListener('keydown',(event)=>{if(event.defaultPrevented||event.isComposing){return;}
const host=top();const parts=host&&partsOf(host);if(!host||!parts){return;}
const{dialog}=parts;const inside=event.target instanceof Node&&dialog.contains(event.target);if(event.key==='Escape'){if(inside&&host.hasAttribute(ESCAPE)){event.preventDefault();requestClose(host);}
return;}
if(event.key!=='Tab'||!host.hasAttribute(TRAP)||event.altKey||event.ctrlKey||event.metaKey){return;}
const elements=focusables(dialog);if(elements.length===0){event.preventDefault();focusDialog(dialog);return;}
const first=elements[0];const last=elements[elements.length-1];const target=event.target;if(event.shiftKey?!inside||target===first||target===dialog:!inside||target===last){event.preventDefault();(event.shiftKey?last:first).focus();}});document.addEventListener('focusin',(event)=>{const host=top();const parts=host&&partsOf(host);if(!host||!parts){return;}
const memory=memories.get(keyOf(host));const target=event.target;if(target instanceof HTMLElement&&parts.dialog.contains(target)){if(memory){memory.inside=target;}
return;}
if(!host.hasAttribute(TRAP)||!(target instanceof Node)||target===document.body){return;}
if(memory?.inside?.isConnected&&parts.dialog.contains(memory.inside)&&memory.inside.getClientRects().length>0){memory.inside.focus();}else{focusFirst(parts.dialog);}});document.addEventListener('pointerdown',(event)=>{pressed=event.target;},true);document.addEventListener('click',(event)=>{const target=event.target;if(target instanceof HTMLElement&&target.classList.contains(OVERLAY)){const host=target.parentElement;if(host&&host===top()&&host.hasAttribute(BACKDROP)&&pressed===target){requestClose(host);}
return;}
const closer=target instanceof Element?target.closest(`.${CROSS}, [${CLOSER}]`):null;const host=closer&&hostOfDialog(closer.closest(`.${DIALOG}`));if(!closer||!host){return;}
event.preventDefault();requestClose(host);});document.addEventListener('pointerdown',(event)=>{if(event.button!==0||drag){return;}
const dialog=event.target instanceof Element?event.target.closest(`.${DIALOG}`):null;const host=hostOfDialog(dialog);const header=dialog&&ownPart(dialog,event.target,`.${HEADER}`);if(!dialog||!host||!header||!dialog.classList.contains(DRAGGABLE)){return;}
if(event.target instanceof Element&&event.target.closest(INTERACTIVE)){return;}
const memory=memories.get(keyOf(host));if(!memory||memory.closing){return;}
header.setPointerCapture?.(event.pointerId);drag={host,pointer:event.pointerId,x:event.clientX,y:event.clientY};memory.dragging=true;restore(host);});document.addEventListener('pointermove',(event)=>{if(!drag||event.pointerId!==drag.pointer){return;}
const x=event.clientX-drag.x;const y=event.clientY-drag.y;drag.x=event.clientX;drag.y=event.clientY;if(x!==0||y!==0){moveBy(drag.host,x,y);}});for(const type of['pointerup','pointercancel','lostpointercapture']){document.addEventListener(type,(event)=>{if(drag&&(event).pointerId===drag.pointer){endDrag();}});}
document.addEventListener('dblclick',(event)=>{const dialog=event.target instanceof Element?event.target.closest(`.${DIALOG}`):null;const host=hostOfDialog(dialog);if(!dialog||!host||!dialog.classList.contains(FOLDABLE)||!ownPart(dialog,event.target,`.${HEADER}`)){return;}
if(event.target instanceof Element&&event.target.closest(INTERACTIVE)){return;}
const memory=memories.get(keyOf(host));if(!memory||memory.closing){return;}
memory.folded=!(memory.folded??false);restore(host);const active=document.activeElement;const hidden=active instanceof HTMLElement&&dialog.contains(active)&&active.getClientRects().length===0;if(memory.folded&&hidden){focusDialog(dialog);}});const client=window.Bails;if(client){const{Topic}=client.Event;client.Event.subscribe(Topic.AJAX_CALL_SUCCESS,taking);client.Event.subscribe(Topic.AJAX_CALL_DONE,done);client.onNodeAdded(added);client.onNodeRemoving(removing);}
for(const host of document.querySelectorAll(`[${HOST}]`)){start(host);}
