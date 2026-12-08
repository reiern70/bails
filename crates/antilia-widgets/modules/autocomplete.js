/* The browser side of the widgets of antilia-widgets, built from widgets/src/autocomplete.ts and the modules of @antilia/rendered in widgets/vendor/antilia-rendered-v11.0.0-RC25.tgz by widgets/scripts/build.mjs. Apache-2.0. */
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
return{bailsAdapter};})();const{startAutocompletes}=(()=>{var CALL_NAME=/^[a-z][a-z0-9.-]*$/;var noServer=Object.freeze({name:"none",fire:()=>false,takes:()=>false,onNodeAdded:()=>()=>void 0,onNodeRemoving:()=>()=>void 0,onCall:()=>()=>void 0,register:(name)=>{checkCallName(name);return()=>void 0;},resourceUrl:()=>null,token:()=>null,headers:()=>Object.freeze({})});function checkCallName(name){if(typeof name!=="string"||!CALL_NAME.test(name)){throw new TypeError(`@antilia/rendered: "${String(name)}" is no name of a function an answer calls`);}}
var ACTIVE_CLASS="data-active-class";var MARGIN=8;var GAP=4;var CHIP="antilia-chip";var CHIP_TEXT="antilia-chip-text";var CHIP_REMOVE="antilia-chip-remove";var PAGE=10;function set(element,name,value){if(value===null){if(element.hasAttribute(name)){element.removeAttribute(name);}}else if(element.getAttribute(name)!==value){element.setAttribute(name,value);}}
function style(element,name,value){if(value===null){if(element.style.getPropertyValue(name)!==""){element.style.removeProperty(name);}}else if(element.style.getPropertyValue(name)!==value){element.style.setProperty(name,value);}
if(element.style.length===0&&element.hasAttribute("style")){element.removeAttribute("style");}}
function toggleClasses(element,classes,on){for(const name of classes){if(element.classList.contains(name)!==on){element.classList.toggle(name,on);}}}
function fold(text){return text.normalize("NFD").replace(/\p{M}/gu,"").toLocaleLowerCase();}
function fill(text,value){return text.replace("{0}",()=>value);}
function copied(template,at){const part=template?.content.children[at];return part instanceof HTMLElement?template.ownerDocument.importNode(part,true):null;}
function chipped(chip,label,remove){const text=chip.querySelector(`.${CHIP_TEXT}`);if(text){text.textContent=label;}
const x=chip.querySelector(`.${CHIP_REMOVE}`);if(x){x.setAttribute("aria-label",fill(remove,label));x.setAttribute("title",fill(remove,label));}}
function named(labels,host,elements){if(labels.length===0){return;}
if(labels.every((label)=>label.id!==""&&!label.contains(host))){const ids=labels.map((label)=>label.id).join(" ");for(const element of elements){set(element,"aria-labelledby",ids);set(element,"aria-label",null);}
return;}
const text=labels.map((label)=>ownText(label,host)).filter((text2)=>text2!=="").join(" ");for(const element of elements){if(!element.hasAttribute("aria-labelledby")&&text!==""){set(element,"aria-label",text);}}}
function ownText(label,host){const walker=label.ownerDocument.createTreeWalker(label,NodeFilter.SHOW_TEXT);const texts=[];for(let node=walker.nextNode();node;node=walker.nextNode()){if(!host.contains(node)){texts.push(node.textContent??"");}}
return texts.join("").replace(/\s+/g," ").trim();}
function viewOf(element){return element.ownerDocument.defaultView??globalThis.window;}
function place(field,menu,list){const view=viewOf(field);const button=field.getBoundingClientRect();style(menu,"min-width",`${button.width}px`);style(list,"max-height",null);let box=menu.getBoundingClientRect();const below=view.innerHeight-button.bottom-GAP-MARGIN;const above=button.top-GAP-MARGIN;const up=box.height>below&&above>below;const room=up?above:below;if(box.height>room&&list.clientHeight>0){style(list,"max-height",`${Math.max(list.clientHeight - (box.height - room), 0)}px`);box=menu.getBoundingClientRect();}
const top=up?button.top-GAP-box.height:button.bottom+GAP;const left=Math.max(MARGIN,Math.min(button.left,view.innerWidth-MARGIN-box.width));style(menu,"left",`${left}px`);style(menu,"top",`${top}px`);}
function shown(field,menu,list,open){if(open){if(menu.hidden){menu.hidden=false;}
if(menu.hasAttribute("popover")&&!menu.matches(":popover-open")){menu.showPopover();}
place(field,menu,list);return;}
if(menu.hasAttribute("popover")&&menu.matches(":popover-open")){menu.hidePopover();}
if(!menu.hidden){menu.hidden=true;}
for(const name of["min-width","left","top"]){style(menu,name,null);}
style(list,"max-height",null);}
function marked(host,items2,active){const classes=(host.getAttribute(ACTIVE_CLASS)??"").split(/\s+/).filter((name)=>name!=="");for(const each of items2){toggleClasses(each,classes,each===active);}}
function stepped(count,at,by){if(count===0){return-1;}
if(by==="first"){return 0;}
if(by==="last"){return count-1;}
if(at<0){return by>0?0:count-1;}
return Math.max(0,Math.min(count-1,at+by));}
function changed(field){field.dispatchEvent(new Event("input",{bubbles:true}));field.dispatchEvent(new Event("change",{bubbles:true}));}
var observers=new WeakMap();function settled(host){observers.get(host)?.takeRecords();}
function follow(kind,adapter,page){const sent=new WeakMap();const taken=new WeakSet();const started2=new Set();const view=page.defaultView??window;const hostOf2=(element)=>element?.closest(`[${kind.host}]`)??null;const start=(host)=>{if(!observers.has(host)){const observer=new MutationObserver((records)=>{kind.updated(host,records);kind.restore(host);});observer.observe(host,{subtree:true,childList:true,characterData:true,attributes:true,attributeFilter:kind.watched});observers.set(host,observer);started2.add(host);}
kind.changes(host);kind.restore(host);};const stopWatching=(host)=>{observers.get(host)?.disconnect();observers.delete(host);started2.delete(host);};const pressed=(event)=>{const current=kind.current();if(current&&!(event.target instanceof Node&&current.contains(event.target))){kind.close(current,false);}};page.addEventListener("pointerdown",pressed,true);const moved=()=>{const current=kind.current();if(current&&kind.isOpen(kind.keyOf(current))){kind.place(current);}};for(const type of["scroll","resize"]){view.addEventListener(type,moved,{capture:true,passive:true});}
const changing=(call)=>{if(call.event!=="change"||call.element.ownerDocument!==page){return null;}
return call.element.hasAttribute(kind.host)?call.element:hostOf2(call.element);};const stopCalls=adapter.onCall((call,phase)=>{const host=changing(call);if(!host){return;}
if(phase==="start"){const values2=kind.values(host);if(values2){sent.set(call,values2);kind.changes(host).pending+=1;}
return;}
const kept=sent.get(call);if(!kept){return;}
if(phase==="success"){taken.add(call);return;}
const changes=kind.changes(host);changes.pending=Math.max(0,changes.pending-1);if(taken.has(call)){changes.accepted=kept;}else{changes.refused=true;}
if(changes.pending>0||!changes.refused){return;}
changes.refused=false;kind.refused(host,changes.accepted);});const stopAdded=adapter.onNodeAdded((element)=>{if(element.ownerDocument!==page){return;}
const around=hostOf2(element);if(around){start(around);}
for(const host of element.querySelectorAll(`[${kind.host}]`)){start(host);}});const stopRemoving=adapter.onNodeRemoving((element)=>{if(element.ownerDocument!==page){return;}
const hosts=element.hasAttribute(kind.host)?[element]:Array.from(element.querySelectorAll(`[${kind.host}]`));for(const host of hosts){stopWatching(host);if(kind.current()===host){kind.setCurrent(null);}
queueMicrotask(()=>{const key=kind.keyOf(host);const again=typeof key==="string"?page.getElementById(key):null;if(again?.hasAttribute(kind.host)){if(kind.isOpen(key)){kind.setCurrent(again);}}else{kind.forget(key);}});}});for(const host of page.querySelectorAll(`[${kind.host}]`)){start(host);}
return()=>{page.removeEventListener("pointerdown",pressed,true);for(const type of["scroll","resize"]){view.removeEventListener(type,moved,{capture:true});}
stopCalls();stopAdded();stopRemoving();for(const host of Array.from(started2)){stopWatching(host);}};}
var HOST="data-antilia-autocomplete";var URL_ATTRIBUTE="data-url";var WRITTEN="data-written";var FREE="data-free";var MAX_VALUES="data-max-values";var MIN_LENGTH="data-min-length";var MAX="data-max";var PLACEHOLDER="data-placeholder";var SEARCHING="data-searching";var NO_MATCH="data-no-match";var REMOVE="data-remove";var MULTIPLE="data-multiple";var HIGHLIGHT="data-highlight";var OPEN="antilia-autocomplete-open";var NATIVE="antilia-autocomplete-native";var FIELD="antilia-autocomplete-field";var CHIPS="antilia-autocomplete-chips";var TEXT="antilia-autocomplete-text";var MENU="antilia-autocomplete-menu";var LIST="antilia-autocomplete-list";var STATUS="antilia-autocomplete-status";var SUGGESTIONS="ul[data-suggestions]";var OPTIONS='[role="option"][data-index]';var PART_OPTION=0;var PART_MARK=1;var PART_CHIP=2;var DELAY=200;var SLOW=300;var MAX_TERM=200;var DEFAULT_MAX=20;var MOST=1e3;var WATCHED=["hidden","class","style","title","value","tabindex","disabled","placeholder","aria-hidden","aria-label","aria-labelledby","aria-expanded","aria-selected","aria-activedescendant","data-id","data-index","id",HOST];var pages=new WeakMap();var started=new WeakMap();var drawn=new WeakMap();function stateOf(element){const page=element.ownerDocument;let state=pages.get(page);if(!state){state={memories:new Map(),current:null,adapter:noServer};pages.set(page,state);}
return state;}
function keyOf(host){return host.id||host;}
function hostBy(page,key){if(typeof key!=="string"){return key.isConnected?key:null;}
const host=page.getElementById(key);return host?.hasAttribute(HOST)?host:null;}
function hostOf(element){return element?.closest(`[${HOST}]`)??null;}
function partsOf(host){const input=host.querySelector(`:scope > input.${NATIVE}`);const field=host.querySelector(`:scope > .${FIELD}`);const chips=field?.querySelector(`:scope > .${CHIPS}`)??null;const text=field?.querySelector(`:scope > input.${TEXT}`)??null;const menu=host.querySelector(`:scope > .${MENU}`);const list=menu?.querySelector(`.${LIST}`)??null;if(!input||!field||!chips||!text||!menu||!list){return null;}
return{input,field,chips,text,menu,list,status:menu.querySelector(`:scope > .${STATUS}`),template:host.querySelector(":scope > template")};}
function memoryOf(host){const key=keyOf(host);const{memories}=stateOf(host);let memory=memories.get(key);if(!memory){const parts=partsOf(host);memory={open:false,active:-1,choices:[],term:"",text:parts?.text.value??"",status:"none",sequence:0,timer:void 0,slow:void 0,controller:null,renderedValue:null,rendered:[],accepted:parts?values(parts):[],pending:0,refused:false};memories.set(key,memory);}
return memory;}
function chosen(parts){const choices=[];for(const chip of parts.chips.children){const id=chip.classList.contains(CHIP)?chip.getAttribute("data-id")??"":"";if(id!==""){choices.push({id,label:chip.querySelector(`.${CHIP_TEXT}`)?.textContent??""});}}
return choices;}
function values(parts){return chosen(parts).map((choice)=>JSON.stringify([choice.id,choice.label]));}
function choicesOf(values2){const choices=[];for(const value of values2){const parsed2=JSON.parse(value);if(Array.isArray(parsed2)&&typeof parsed2[0]==="string"&&typeof parsed2[1]==="string"){choices.push({id:parsed2[0],label:parsed2[1]});}}
return choices;}
function same(one,other){return one.length===other.length&&one.every((choice,at)=>choice.id===other[at].id&&choice.label===other[at].label);}
function drawChips(host,parts,choices){if(same(chosen(parts),choices)){return;}
const kept=new Map();for(const chip of parts.chips.children){const id=chip.getAttribute("data-id");if(id!==null&&!kept.has(id)){kept.set(id,chip);}}
const remove=host.getAttribute(REMOVE)??"";const chips=[];for(const choice of choices){const old=kept.get(choice.id);const chip=old&&old.querySelector(`.${CHIP_TEXT}`)?.textContent===choice.label?old:copied(parts.template,PART_CHIP);if(!chip){return;}
if(chip!==old){chip.setAttribute("data-id",choice.id);chipped(chip,choice.label,remove);}
chips.push(chip);}
parts.chips.replaceChildren(...chips);}
function write(host,parts,choices){const value=choices.length===0?"":JSON.stringify(host.hasAttribute(WRITTEN)?choices.map(({id})=>id):choices.map(({id,label})=>({id,label})));if(parts.input.value!==value){parts.input.value=value;}}
function termOf(text){return Array.from(text.replace(/\p{Cc}/gu,"").trim()).slice(0,MAX_TERM).join("");}
function length(text){return Array.from(text).length;}
function minLength(host){const least=host.hasAttribute(WRITTEN)?0:1;const min=Number(host.getAttribute(MIN_LENGTH));return Number.isInteger(min)&&min>least?min:least;}
function full(host,parts){const most=Number(host.getAttribute(MAX_VALUES));return host.hasAttribute(MULTIPLE)&&Number.isInteger(most)&&most>0&&chosen(parts).length>=most;}
function maxOf(host){const max=Number(host.getAttribute(MAX));return Number.isInteger(max)&&max>0?Math.min(max,MOST):DEFAULT_MAX;}
function parsed(data,max){if(!Array.isArray(data)){return null;}
const choices=[];for(const each of data){if(choices.length>=max){break;}
if(typeof each!=="object"||each===null){continue;}
const{id,label}=each;const key=typeof id==="number"&&Number.isFinite(id)?String(id):id;if(typeof key!=="string"||key===""||typeof label!=="string"){continue;}
if(!choices.some((choice)=>choice.id===key)){choices.push({id:key,label});}}
return choices;}
function urlOf(host,term){return stateOf(host).adapter.resourceUrl(host.getAttribute(URL_ATTRIBUTE)??"",{term});}
function folded(text){return Array.from(text,fold).join("");}
function ranges(label,words){if(words.length===0){return[];}
let text="";const starts=[];const ends=[];let at=0;for(const char of label){const piece=fold(char);const end=at+char.length;if(piece===""&&ends.length>0){ends[ends.length-1]=end;}
for(let unit=0;unit<piece.length;unit+=1){starts.push(at);ends.push(end);}
text+=piece;at=end;}
const found2=[];for(const word of words){for(let from=text.indexOf(word);from>=0;from=text.indexOf(word,from+word.length)){found2.push([starts[from],ends[from+word.length-1]]);}}
found2.sort((one,other)=>one[0]-other[0]||one[1]-other[1]);const merged=[];for(const range of found2){const last=merged[merged.length-1];if(last&&range[0]<=last[1]){last[1]=Math.max(last[1],range[1]);}else{merged.push([range[0],range[1]]);}}
return merged;}
function highlighted(page,template,label,words){const nodes=[];let at=0;for(const[start,end]of ranges(label,words)){if(start>at){nodes.push(page.createTextNode(label.slice(at,start)));}
const mark=copied(template,PART_MARK);if(mark){mark.textContent=label.slice(start,end);nodes.push(mark);}else{nodes.push(page.createTextNode(label.slice(start,end)));}
at=end;}
if(at<label.length||nodes.length===0){nodes.push(page.createTextNode(label.slice(at)));}
return nodes;}
function suggestionsOf(parts){const list=parts.template?.content.querySelector(SUGGESTIONS);const texts=new Set();for(const item of list?.children??[]){texts.add(item.textContent??"");}
texts.delete("");return[...texts];}
function found(host,parts,term){const words=folded(term).split(/\s+/).filter((word)=>word!=="");const taken=new Set(chosen(parts).map((choice)=>choice.id));const choices=[];for(const text of suggestionsOf(parts)){const label=folded(text);if(!taken.has(text)&&words.every((word)=>label.includes(word))){choices.push({id:text,label:text});}}
if(host.hasAttribute(FREE)&&term!==""&&!taken.has(term)&&!choices.some((choice)=>choice.id===term)){choices.unshift({id:term,label:term});}
return choices.slice(0,maxOf(host));}
function searchWritten(host,parts,term){const memory=memoryOf(host);if(full(host,parts)){close(host,false);return;}
memory.choices=found(host,parts,term);memory.term=term;memory.active=memory.choices.length>0?0:-1;if(memory.choices.length===0&&term===""){close(host,false);return;}
memory.status=memory.choices.length>0?"none":"empty";opened(host);}
function items(parts){return Array.from(parts.list.querySelectorAll(OPTIONS));}
function drawList(host,parts,memory){const highlight=host.hasAttribute(HIGHLIGHT);const words=highlight?folded(memory.term).split(/\s+/).filter((word)=>word!==""):[];const key=JSON.stringify([words,memory.choices]);const{list}=parts;if(drawn.get(list)===key&&list.childElementCount===memory.choices.length){return;}
const base=list.id.replace(/-list$/,"");const options=[];for(const[at,choice]of memory.choices.entries()){const item=copied(parts.template,PART_OPTION);if(!item){return;}
item.id=`${base}-option-${at}`;item.setAttribute("data-index",String(at));item.setAttribute("data-id",choice.id);item.setAttribute("aria-selected","false");item.append(...highlighted(host.ownerDocument,parts.template,choice.label,words));options.push(item);}
list.replaceChildren(...options);drawn.set(list,key);}
function restore(host){const parts=partsOf(host);if(!parts){return;}
const memory=memoryOf(host);const{input,text,menu,list,status}=parts;if(memory.renderedValue!==input.defaultValue){memory.renderedValue=input.defaultValue;memory.rendered=chosen(parts);if(memory.pending===0){memory.accepted=values(parts);}}
set(input,"tabindex","-1");set(input,"aria-hidden","true");named(Array.from(input.labels??[]),host,[text,list]);const choices=chosen(parts);const hidden=!host.hasAttribute(MULTIPLE)&&choices.length>0;if(text.hidden!==hidden){text.hidden=hidden;}
set(text,"placeholder",choices.length>0?"":host.getAttribute(PLACEHOLDER)??"");if(hidden&&memory.text!==""){memory.text="";}
if(text.value!==memory.text){text.value=memory.text;}
const open=memory.open&&!text.disabled&&!hidden&&host.isConnected;if(!open&&memory.open){memory.open=false;const state=stateOf(host);if(state.current===host){state.current=null;}}
if(host.classList.contains(OPEN)!==open){host.classList.toggle(OPEN,open);}
set(text,"aria-expanded",open?"true":"false");if(open){drawList(host,parts,memory);}
if(status){const says=!open||memory.status==="none"?null:host.getAttribute(memory.status==="searching"?SEARCHING:NO_MATCH)??"";if(says!==null&&status.textContent!==says){status.textContent=says;}
if(status.hidden!==(says===null)){status.hidden=says===null;}}
shown(parts.field,menu,list,open);const options=items(parts);const active=open&&memory.active>=0?options[memory.active]??null:null;marked(host,options,active);for(const item of options){set(item,"aria-selected",item===active?"true":"false");}
set(text,"aria-activedescendant",active?.id||null);settled(host);}
function cancel(memory){clearTimeout(memory.timer);clearTimeout(memory.slow);memory.timer=void 0;memory.slow=void 0;memory.controller?.abort();memory.controller=null;memory.sequence+=1;}
function opened(host){const parts=partsOf(host);if(!parts){return;}
const memory=memoryOf(host);const state=stateOf(host);if(host.ownerDocument.activeElement===parts.text&&!parts.text.disabled&&!parts.text.hidden){if(state.current&&state.current!==host){close(state.current,false);}
memory.open=true;state.current=host;}
restore(host);if(memory.open&&memory.active>=0){items(parts)[memory.active]?.scrollIntoView({block:"nearest"});}}
function close(host,focus){const memory=memoryOf(host);cancel(memory);memory.open=false;memory.active=-1;memory.status="none";const state=stateOf(host);if(state.current===host){state.current=null;}
restore(host);const parts=focus?partsOf(host):null;if(parts){focusField(parts);}}
function focusField(parts){if(parts.text.disabled){return;}
if(!parts.text.hidden){parts.text.focus({preventScroll:true});return;}
const xs=parts.chips.querySelectorAll(`.${CHIP_REMOVE}`);xs[xs.length-1]?.focus({preventScroll:true});}
function search(host,term){const memory=memoryOf(host);const parts=partsOf(host);cancel(memory);if(parts&&!parts.text.disabled&&host.hasAttribute(WRITTEN)){searchWritten(host,parts,term);return;}
const url=urlOf(host,term);if(!parts||parts.text.disabled||url===null){return;}
const key=keyOf(host);const page=host.ownerDocument;const sequence=memory.sequence;const controller=new AbortController();memory.controller=controller;const live=()=>memory.sequence===sequence&&pages.get(page)?.memories.get(key)===memory?hostBy(page,key):null;memory.slow=setTimeout(()=>{memory.slow=void 0;const now=live();if(now){memory.status="searching";opened(now);}},SLOW);fetch(url,{signal:controller.signal,credentials:"same-origin",cache:"no-store",headers:{Accept:"application/json"}}).then((response)=>{const type=response.headers.get("Content-Type")??"";if(!response.ok||!/^application\/json\b/i.test(type)){throw new Error(`the choices were not answered: ${response.status}`);}
return response.json();}).then((data)=>{const now=live();if(!now){return;}
const found2=parsed(data,maxOf(now));if(found2===null){throw new Error("the choices are no list");}
clearTimeout(memory.slow);memory.slow=void 0;memory.controller=null;const nowParts=partsOf(now);const taken=nowParts&&now.hasAttribute(MULTIPLE)?chosen(nowParts).map((choice)=>choice.id):[];memory.choices=found2.filter((choice)=>!taken.includes(choice.id));memory.term=term;memory.active=memory.choices.length>0?0:-1;memory.status=memory.choices.length>0?"none":"empty";opened(now);}).catch(()=>{const now=live();if(!now){return;}
memory.choices=[];close(now,false);});}
function typed(host,parts){const memory=memoryOf(host);memory.text=parts.text.value;const term=termOf(memory.text);if(length(term)<minLength(host)){close(host,false);return;}
if(host.hasAttribute(WRITTEN)){search(host,term);return;}
cancel(memory);const page=host.ownerDocument;memory.timer=setTimeout(()=>{memory.timer=void 0;const now=hostBy(page,keyOf(host));if(now&&pages.get(page)?.memories.get(keyOf(now))===memory){search(now,term);}},DELAY);}
function activate(host,parts,at){memoryOf(host).active=at;restore(host);items(parts)[at]?.scrollIntoView({block:"nearest"});}
function move(host,parts,by){const memory=memoryOf(host);const count=memory.choices.length;if(count>0){activate(host,parts,stepped(count,memory.active,by));}}
function choose(host,parts,at){const choice=memoryOf(host).choices[at];if(choice){take(host,parts,choice);}}
function takeTyped(host,parts){const term=termOf(parts.text.value);if(term!==""){take(host,parts,{id:term,label:term});}}
function take(host,parts,choice){const memory=memoryOf(host);if(parts.text.disabled){return;}
const multiple=host.hasAttribute(MULTIPLE);const before=chosen(parts);const after=multiple?before.some((each)=>each.id===choice.id)||full(host,parts)?before:[...before,choice]:[choice];memory.text="";close(host,false);drawChips(host,parts,after);write(host,parts,after);restore(host);if(!same(before,after)){changed(parts.input);}
focusField(parts);}
function leaveOut(host,parts,id){if(parts.text.disabled){return;}
const before=chosen(parts);const after=before.filter((choice)=>choice.id!==id);if(after.length===before.length){return;}
drawChips(host,parts,after);write(host,parts,after);restore(host);changed(parts.input);focusField(parts);}
function textKey(event,host,parts){const memory=memoryOf(host);const open=memory.open;switch(event.key){case"ArrowDown":if(open){move(host,parts,1);break;}
if(length(termOf(parts.text.value))<minLength(host)){return;}
memory.text=parts.text.value;search(host,termOf(memory.text));break;case"ArrowUp":if(!open){return;}
if(event.altKey){close(host,false);}else{move(host,parts,-1);}
break;case"PageDown":case"PageUp":if(!open){return;}
move(host,parts,event.key==="PageDown"?PAGE:-PAGE);break;case"Enter":if(open&&memory.active>=0){choose(host,parts,memory.active);break;}
if(host.hasAttribute(WRITTEN)&&termOf(parts.text.value)!==""){if(host.hasAttribute(FREE)){takeTyped(host,parts);}
break;}
if(!open){return;}
break;case",":if(!host.hasAttribute(FREE)){return;}
takeTyped(host,parts);break;case"Escape":if(!open){return;}
close(host,false);break;case"Tab":if(open){close(host,false);}
return;case"Backspace":{const last=chosen(parts).at(-1);if(!host.hasAttribute(MULTIPLE)||parts.text.value!==""||!last){return;}
leaveOut(host,parts,last.id);break;}
default:return;}
event.preventDefault();}
function onKeydown(event){if(event.defaultPrevented||event.isComposing){return;}
const target=event.target instanceof Element?event.target:null;const host=hostOf(target);const parts=host&&partsOf(host);if(!host||!parts||!target||parts.text.disabled){return;}
if(target===parts.text){textKey(event,host,parts);return;}
const x=target.classList.contains(CHIP_REMOVE)&&parts.chips.contains(target)?target:null;const id=x?.closest(`.${CHIP}`)?.getAttribute("data-id");if(id&&["Enter"," ","Backspace","Delete"].includes(event.key)){event.preventDefault();leaveOut(host,parts,id);}}
function onTextEvent(event){const target=event.target;const host=target instanceof HTMLInputElement&&target.classList.contains(TEXT)?hostOf(target):null;const parts=host&&partsOf(host);if(!host||!parts||target!==parts.text){return;}
event.stopPropagation();if(event.type==="input"){typed(host,parts);}}
function onClick(event){const target=event.target instanceof Element?event.target:null;const host=hostOf(target);const parts=host&&partsOf(host);if(!host||!parts||!target){return;}
const x=target.closest(`.${CHIP_REMOVE}`);if(x&&parts.chips.contains(x)){event.preventDefault();const id=x.closest(`.${CHIP}`)?.getAttribute("data-id");if(id){leaveOut(host,parts,id);}
return;}
const item=target.closest(OPTIONS);if(item&&parts.list.contains(item)){event.preventDefault();if(memoryOf(host).open){choose(host,parts,Number(item.getAttribute("data-index")));}
return;}
if(parts.field.contains(target)&&target!==parts.text){focusField(parts);}}
function onMouseDown(event){const target=event.target instanceof Element?event.target:null;const host=hostOf(target);const parts=host&&partsOf(host);if(parts&&target&&parts.menu.contains(target)){event.preventDefault();}}
function onPointerMove(event){const target=event.target instanceof Element?event.target:null;const item=target?.closest(OPTIONS);const host=item?hostOf(item):null;const parts=host&&partsOf(host);if(!host||!parts||!item||!parts.list.contains(item)||!memoryOf(host).open){return;}
const at=Number(item.getAttribute("data-index"));if(memoryOf(host).active!==at){memoryOf(host).active=at;restore(host);}}
function onFocusIn(event){const target=event.target;if(target instanceof HTMLInputElement&&target.classList.contains(NATIVE)){const host=hostOf(target);const parts=host&&partsOf(host);if(parts&&target===parts.input){focusField(parts);}
return;}
const current=pages.get(event.currentTarget)?.current;if(current&&!(target instanceof Node&&current.contains(target))){close(current,false);}}
function onReset(event){const form=event.target;if(!(form instanceof HTMLFormElement)){return;}
viewOf(form).setTimeout(()=>{for(const host of form.querySelectorAll(`[${HOST}]`)){const parts=partsOf(host);if(!parts){continue;}
const memory=memoryOf(host);memory.text="";drawChips(host,parts,memory.rendered);close(host,false);}});}
var LISTENERS=[["keydown",onKeydown,false],["input",onTextEvent,true],["change",onTextEvent,true],["click",onClick,false],["mousedown",onMouseDown,false],["pointermove",onPointerMove,false],["focusin",onFocusIn,false],["reset",onReset,false]];function startAutocompletes(adapter,page=document){const running=started.get(page);if(running){return running;}
const state={memories:new Map(),current:null,adapter};pages.set(page,state);for(const[type,listener,capture]of LISTENERS){page.addEventListener(type,listener,capture);}
const unfollow=follow({host:HOST,watched:WATCHED,restore,updated(host,records){const memory=memoryOf(host);const parts=partsOf(host);if(parts&&memory.pending===0&&records.some((record)=>parts.chips.contains(record.target)||record.target===parts.input)){memory.accepted=values(parts);}},keyOf,isOpen:(key)=>state.memories.get(key)?.open??false,forget:(key)=>{const memory=state.memories.get(key);if(memory){cancel(memory);}
state.memories.delete(key);},current:()=>state.current,setCurrent:(host)=>{state.current=host;},close,place:(host)=>{const parts=partsOf(host);if(parts){place(parts.field,parts.menu,parts.list);}},changes:memoryOf,values:(host)=>{const parts=partsOf(host);return parts?values(parts):null;},refused(host,accepted){const parts=partsOf(host);if(!parts){return;}
const choices=choicesOf(accepted);drawChips(host,parts,choices);write(host,parts,choices);restore(host);}},adapter,page);const stop=()=>{if(started.get(page)===stop){started.delete(page);pages.delete(page);for(const[type,listener,capture]of LISTENERS){page.removeEventListener(type,listener,capture);}
unfollow();for(const memory of state.memories.values()){cancel(memory);}}};started.set(page,stop);return stop;}
return{startAutocompletes};})();startAutocompletes(bailsAdapter());
