/* The browser side of the widgets of antilia-widgets, built from widgets/src/menu.ts and widgets/src/rendered/ by widgets/scripts/build.mjs. Apache-2.0. */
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
return{bailsAdapter};})();const{startMenu}=(()=>{var HOST="data-antilia-menu";var HOVER="data-open-on-hover";var BAR="antilia-menu-list";var INLINE="antilia-menu-inline";var LABEL="antilia-menu-label";var ITEM=':scope > li:not([hidden]) > [role="menuitem"]';var MENU_X="--antilia-menu-x";var MENU_Y="--antilia-menu-y";var MENU_MAX_HEIGHT="--antilia-menu-max-height";var MARGIN=8;var REST=150;var AWAY=400;var GRACE=600;var memories=new WeakMap();var pages=new WeakMap();var started=new WeakMap();function viewOf(node){return node.ownerDocument?.defaultView??window;}
function rootOf(node){return node instanceof Element?node.closest(`[${HOST}]`):null;}
function memoryOf(root){let memory=memories.get(root);if(!memory){memory={popups:new Set(),inPlace:new Map(),roving:null,hovered:new Map(),resting:0,away:0,observer:null};memories.set(root,memory);}
return memory;}
function barOf(root){return root.querySelector(`:scope > .${BAR}`);}
function inline(root){return root.classList.contains(INLINE);}
function horizontal(root){return barOf(root)?.getAttribute("aria-orientation")!=="vertical";}
function itemsOf(list){return list?Array.from(list.querySelectorAll(ITEM)):[];}
function listOf(link){return link.parentElement?.parentElement??null;}
function onBar(link){return listOf(link)?.classList.contains(BAR)===true;}
function submenuOf(root,link){const id=link.getAttribute("aria-controls");const submenu=id?root.ownerDocument.getElementById(id):null;return submenu&&root.contains(submenu)&&submenu.parentElement===link.parentElement?submenu:null;}
function triggerOf(root,list){const id=list?.getAttribute("aria-labelledby");const trigger=id?root.ownerDocument.getElementById(id):null;return trigger&&root.contains(trigger)&&trigger.getAttribute("aria-controls")===list?.id?trigger:null;}
function barItemOf(root,link){let item=link;while(!onBar(item)){const trigger=triggerOf(root,listOf(item));if(!trigger){break;}
item=trigger;}
return item;}
function expanded(link){return link.getAttribute("aria-expanded")==="true";}
function disabled(link){return link.getAttribute("aria-disabled")==="true";}
function itemOf(root,target){const link=target instanceof Element?target.closest('[role="menuitem"]'):null;return link&&rootOf(link)===root?link:null;}
function rtl(element){return viewOf(element).getComputedStyle(element).direction==="rtl";}
function anyOpen(root){return!inline(root)&&itemsOf(barOf(root)).some(expanded);}
function open(root,link,focus=null){const submenu=submenuOf(root,link);if(!submenu||disabled(link)){return;}
const memory=memoryOf(root);if(!inline(root)){for(const other of itemsOf(listOf(link))){if(other!==link){close(root,other);}}}
if(!expanded(link)){link.setAttribute("aria-expanded","true");submenu.hidden=false;memory.hovered.delete(submenu.id);if(inline(root)){memory.inPlace.set(submenu.id,true);}else{memory.popups.add(submenu.id);place(root,submenu);follow(root,true);}}
const items=itemsOf(submenu);const target=focus==="first"?items[0]:focus==="last"?items.at(-1):void 0;target?.focus();}
function close(root,link){const submenu=submenuOf(root,link);if(!submenu||!expanded(link)){return;}
for(const inner of itemsOf(submenu)){close(root,inner);}
const memory=memoryOf(root);link.setAttribute("aria-expanded","false");submenu.hidden=true;memory.popups.delete(submenu.id);if(inline(root)){memory.inPlace.set(submenu.id,false);}else if(memory.popups.size===0){follow(root,false);}}
function closeAll(root){const memory=memoryOf(root);viewOf(root).clearTimeout(memory.resting);viewOf(root).clearTimeout(memory.away);if(inline(root)){return;}
const items=itemsOf(barOf(root));const openItem=items.find(expanded);if(!openItem){return;}
const inside=submenuOf(root,openItem)?.contains(root.ownerDocument.activeElement)===true;for(const link of items){close(root,link);}
if(inside){openItem.focus({preventScroll:true});}}
function place(root,submenu){const link=triggerOf(root,submenu);if(!link){return;}
const style=submenu.style;const view=viewOf(root);const width=root.ownerDocument.documentElement.clientWidth||view.innerWidth;const height=view.innerHeight;style.setProperty(MENU_MAX_HEIGHT,`${Math.max(0, height - 2 * MARGIN)}px`);style.setProperty(MENU_X,"0px");style.setProperty(MENU_Y,"0px");const size={width:submenu.offsetWidth,height:submenu.offsetHeight};const at=link.getBoundingClientRect();const backwards=rtl(link);let x;let y;if(onBar(link)&&horizontal(root)){x=backwards?at.right-size.width:at.left;if(!backwards&&x+size.width>width-MARGIN){x=at.right-size.width;}else if(backwards&&x<MARGIN){x=at.left;}
y=at.bottom;if(y+size.height>height-MARGIN&&at.top-size.height>=MARGIN){y=at.top-size.height;}}else{const after=backwards?at.left-size.width:at.right;const before=backwards?at.right:at.left-size.width;const fits=(left)=>left>=MARGIN&&left+size.width<=width-MARGIN;x=fits(after)||!fits(before)?after:before;y=at.top-(parseFloat(view.getComputedStyle(submenu).paddingTop)||0);}
x=Math.min(Math.max(x,MARGIN),Math.max(MARGIN,width-MARGIN-size.width));y=Math.min(Math.max(y,MARGIN),Math.max(MARGIN,height-MARGIN-size.height));style.setProperty(MENU_X,`${Math.round(x)}px`);style.setProperty(MENU_Y,`${Math.round(y)}px`);const landed=submenu.getBoundingClientRect();const dx=landed.left-Math.round(x);const dy=landed.top-Math.round(y);if(size.width>0&&(Math.abs(dx)>=1||Math.abs(dy)>=1)){style.setProperty(MENU_X,`${Math.round(x - dx)}px`);style.setProperty(MENU_Y,`${Math.round(y - dy)}px`);}}
function placeAll(root){for(const submenu of root.querySelectorAll('[role="menu"]')){if(!submenu.hidden){place(root,submenu);}}}
function follow(root,on){const following=pages.get(root.ownerDocument)?.following;if(on){following?.add(root);}else{following?.delete(root);}}
function replace(page,event){const following=page.following;if(following.size===0){return;}
if(event.target instanceof Element&&event.target.closest(`[${HOST}] [role="menu"]`)){return;}
page.view.cancelAnimationFrame(page.frame);page.frame=page.view.requestAnimationFrame(()=>{for(const root of Array.from(following)){if(root.isConnected){placeAll(root);}else{following.delete(root);}}});}
function moveTo(root,link){if(!link){return;}
if(onBar(link)&&anyOpen(root)){if(submenuOf(root,link)&&!disabled(link)){open(root,link);}else{closeAll(root);}}
link.focus();}
function alongBar(root,link,step){const items=itemsOf(barOf(root));const at=items.indexOf(barItemOf(root,link));const next=items[(at+step+items.length)%items.length];if(!next){return;}
closeAll(root);next.focus();open(root,next,"first");}
function labelOf(link){return(link.querySelector(`.${LABEL}`)?.textContent??link.textContent??"").trim();}
function typed(key,items,at){if([...key].length!==1||key.trim()===""){return void 0;}
const letter=key.toLocaleLowerCase();for(let step=1;step<=items.length;step++){const item=items[(at+step)%items.length];if(item&&labelOf(item).toLocaleLowerCase().startsWith(letter)){return item;}}
return void 0;}
function popupKey(root,link,key){const list=listOf(link);const items=itemsOf(list);const at=items.indexOf(link);const bar=onBar(link);const along=horizontal(root);const across=bar&&along;const after=rtl(link)?"ArrowLeft":"ArrowRight";const before=rtl(link)?"ArrowRight":"ArrowLeft";const submenu=submenuOf(root,link);switch(key){case(across?after:"ArrowDown"):moveTo(root,items[(at+1)%items.length]);return true;case(across?before:"ArrowUp"):moveTo(root,items[(at-1+items.length)%items.length]);return true;case"Home":moveTo(root,items[0]);return true;case"End":moveTo(root,items.at(-1));return true;case(across?"ArrowDown":after):if(submenu){open(root,link,"first");}else if(!bar&&along){alongBar(root,link,1);}
return true;case(across?"ArrowUp":before):{if(across){if(submenu){open(root,link,"last");}
return true;}
const parent=triggerOf(root,list);if(parent&&onBar(parent)&&along){alongBar(root,link,-1);}else if(parent){close(root,parent);parent.focus();}
return true;}
case"Escape":{const parent=bar?submenu&&expanded(link)?link:null:triggerOf(root,list);if(!parent){return false;}
close(root,parent);parent.focus();return true;}
default:{const found=typed(key,items,at);moveTo(root,found);return found!==void 0;}}}
function shownIn(root,list){const shown=[];for(const link of itemsOf(list)){shown.push(link);const submenu=submenuOf(root,link);if(submenu&&!submenu.hidden){shown.push(...shownIn(root,submenu));}}
return shown;}
function inlineKey(root,link,key){const shown=shownIn(root,barOf(root));const at=shown.indexOf(link);const submenu=submenuOf(root,link);const after=rtl(link)?"ArrowLeft":"ArrowRight";const before=rtl(link)?"ArrowRight":"ArrowLeft";switch(key){case"ArrowDown":shown[Math.min(at+1,shown.length-1)]?.focus();return true;case"ArrowUp":shown[Math.max(at-1,0)]?.focus();return true;case"Home":shown[0]?.focus();return true;case"End":shown.at(-1)?.focus();return true;case after:if(submenu&&!expanded(link)){open(root,link);}else if(submenu){itemsOf(submenu)[0]?.focus();}
return true;case before:if(submenu&&expanded(link)){close(root,link);}else if(!onBar(link)){triggerOf(root,listOf(link))?.focus();}
return true;default:{const found=typed(key,shown,at);found?.focus();return found!==void 0;}}}
function rove(root,link){const roving=barItemOf(root,link);for(const item of itemsOf(barOf(root))){item.tabIndex=item===roving?0:-1;}
memoryOf(root).roving=roving.id||null;}
function wait(root,action,delay){const memory=memoryOf(root);viewOf(root).clearTimeout(memory.resting);memory.resting=viewOf(root).setTimeout(action,delay);}
function rest(root,link){if(!link.isConnected){return;}
const bar=onBar(link);if(!bar&&root.contains(root.ownerDocument.activeElement)){link.focus({preventScroll:true});}
const submenu=submenuOf(root,link);if(submenu&&!disabled(link)){if(!expanded(link)){open(root,link);memoryOf(root).hovered.set(submenu.id,Date.now());}}else if(bar){closeAll(root);}else{for(const other of itemsOf(listOf(link))){if(other!==link){close(root,other);}}}}
function set(element,name,value){if(element.getAttribute(name)!==value){element.setAttribute(name,value);}}
function show(link,submenu,open2){set(link,"aria-expanded",String(open2));if(submenu.hidden!==false===open2){submenu.hidden=!open2;}}
function restore(root){if(!root.isConnected){return;}
const memory=memoryOf(root);const found=(id)=>{const submenu=root.ownerDocument.getElementById(id);const link=submenu&&root.contains(submenu)?triggerOf(root,submenu):null;return submenu&&link&&submenuOf(root,link)===submenu?[submenu,link]:null;};if(inline(root)){for(const[id,opened]of memory.inPlace){const parts=found(id);if(parts){show(parts[1],parts[0],opened&&!disabled(parts[1]));}else{memory.inPlace.delete(id);}}}else{let placed=false;for(const id of Array.from(memory.popups)){const parts=found(id);const list=parts&&listOf(parts[1]);if(!parts||!list||disabled(parts[1])||!onBar(parts[1])&&list.hidden){memory.popups.delete(id);continue;}
placed||(placed=parts[0].hidden!==false);show(parts[1],parts[0],true);}
if(memory.popups.size===0){follow(root,false);}else if(placed){placeAll(root);}}
settle(root);memory.observer?.takeRecords();}
function settle(root){const{roving:id}=memoryOf(root);const items=itemsOf(barOf(root));const roving=items.find((item)=>id!==null&&item.id===id)??items.find((item)=>item.getAttribute("tabindex")==="0")??items[0];for(const item of root.querySelectorAll('[role="menuitem"]')){set(item,"tabindex",item===roving?"0":"-1");}}
function start(page,root){const memory=memoryOf(root);if(memory.observer){return;}
page.roots.add(root);settle(root);memory.observer=new page.view.MutationObserver(()=>restore(root));memory.observer.observe(root,{subtree:true,childList:true,attributes:true,attributeFilter:["hidden","aria-expanded","tabindex","aria-disabled"]});}
function stopMenu(page,root){const memory=memories.get(root);if(!memory){return;}
page.view.clearTimeout(memory.resting);page.view.clearTimeout(memory.away);memory.observer?.disconnect();memories.delete(root);page.following.delete(root);page.roots.delete(root);}
function added(page,element){const around=rootOf(element);if(around){start(page,around);}
for(const root of element.querySelectorAll(`[${HOST}]`)){start(page,root);}}
function removing(page,element){const roots=element.hasAttribute(HOST)?[element]:Array.from(element.querySelectorAll(`[${HOST}]`));roots.forEach((root)=>stopMenu(page,root));}
function onClick(event){const root=rootOf(event.target);const link=root&&itemOf(root,event.target);if(!root||!link){return;}
if(disabled(link)){event.preventDefault();return;}
const memory=memoryOf(root);viewOf(root).clearTimeout(memory.resting);const submenu=submenuOf(root,link);if(!submenu){closeAll(root);return;}
event.preventDefault();if(!expanded(link)){open(root,link,event.detail===0&&!inline(root)?"first":null);return;}
const hovered=memory.hovered.get(submenu.id);memory.hovered.delete(submenu.id);if(hovered===void 0||Date.now()-hovered>GRACE){close(root,link);}}
function onKey(event){const root=rootOf(event.target);const link=root&&itemOf(root,event.target);if(!root||!link||event.target!==link||event.defaultPrevented){return;}
if(event.altKey||event.ctrlKey||event.metaKey){return;}
if(event.key==="Tab"){closeAll(root);return;}
if(event.key==="Enter"||event.key===" "){if(event.key===" "||!link.hasAttribute("href")){event.preventDefault();link.click();}
return;}
if(inline(root)?inlineKey(root,link,event.key):popupKey(root,link,event.key)){event.preventDefault();event.stopPropagation();}}
function onFocusIn(event){const root=rootOf(event.target);const link=root&&itemOf(root,event.target);if(root&&link){rove(root,link);}}
function onFocusOut(event){const root=rootOf(event.target);const next=event.relatedTarget;if(root&&next instanceof Node&&!root.contains(next)){closeAll(root);}}
function onPress(page,event){for(const root of Array.from(page.following)){if(!(event.target instanceof Node&&root.contains(event.target))){closeAll(root);}}}
function onOver(event){const root=rootOf(event.target);if(!root||event.pointerType!=="mouse"){return;}
const memory=memoryOf(root);viewOf(root).clearTimeout(memory.away);const link=itemOf(root,event.target);if(!link||inline(root)||event.relatedTarget instanceof Node&&link.contains(event.relatedTarget)){return;}
if(!onBar(link)){wait(root,()=>rest(root,link),REST);return;}
const armed=anyOpen(root);if(armed||root.hasAttribute(HOVER)){wait(root,()=>rest(root,link),armed?0:REST);}else{viewOf(root).clearTimeout(memory.resting);}}
function onOut(event){const root=rootOf(event.target);const next=event.relatedTarget;if(!root||event.pointerType!=="mouse"||next instanceof Node&&root.contains(next)){return;}
const memory=memoryOf(root);const view=viewOf(root);view.clearTimeout(memory.resting);if(root.hasAttribute(HOVER)&&!inline(root)){view.clearTimeout(memory.away);memory.away=view.setTimeout(()=>closeAll(root),AWAY);}}
function startMenu(adapter,document=window.document){const running=started.get(document);if(running){return running;}
const view=document.defaultView??window;const page={view,following:new Set(),frame:0,roots:new Set()};pages.set(document,page);const listening=new AbortController();const options={signal:listening.signal};document.addEventListener("click",onClick,options);document.addEventListener("keydown",onKey,options);document.addEventListener("focusin",onFocusIn,options);document.addEventListener("focusout",onFocusOut,options);document.addEventListener("pointerdown",(event)=>onPress(page,event),{capture:true,signal:listening.signal});document.addEventListener("pointerover",onOver,options);document.addEventListener("pointerout",onOut,options);view.addEventListener("scroll",(event)=>replace(page,event),{capture:true,signal:listening.signal});view.addEventListener("resize",(event)=>replace(page,event),options);const unsubscribe=[adapter.onNodeAdded((element)=>added(page,element)),adapter.onNodeRemoving((element)=>removing(page,element))];for(const root of document.querySelectorAll(`[${HOST}]`)){start(page,root);}
const stop=()=>{if(started.get(document)===stop){started.delete(document);pages.delete(document);listening.abort();view.cancelAnimationFrame(page.frame);Array.from(page.roots).forEach((root)=>stopMenu(page,root));unsubscribe.forEach((each)=>each());}};started.set(document,stop);return stop;}
return{startMenu};})();startMenu(bailsAdapter());
