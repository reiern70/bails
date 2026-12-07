/* The browser side of the widgets of antilia-widgets, built from widgets/src/data-table.ts and the modules of @antilia/rendered in widgets/vendor/antilia-rendered-v11.0.0-RC24.tgz by widgets/scripts/build.mjs. Apache-2.0. */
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
return{bailsAdapter};})();const{startDataTable}=(()=>{var TABLE="data-antilia-table";var ACTION="data-dt-action";var UNCHECKED="data-dt-action-unchecked";var INDETERMINATE="data-dt-indeterminate";var MORE="ant-data-table-more";var EVENT="action";var TOP="antilia-table-top";var started=new WeakMap();function tableOf(element){return element.closest(`table[${TABLE}]`);}
function keyOf(element,table){const row=element.closest("tr[data-key]");return row&&tableOf(row)===table?row.getAttribute("data-key"):null;}
function send(page,element,action){const table=tableOf(element);if(!table||!action||!page.adapter.takes(table,EVENT)){return false;}
const key=keyOf(element,table);const fields=key===null?{action}:{action,key};return page.adapter.fire(table,EVENT,fields);}
function disabled(element){return element.getAttribute("aria-disabled")==="true";}
function clicked(page,event){const target=event.target;const element=target instanceof Element?target.closest(`[${ACTION}]`):null;if(!element||element instanceof HTMLInputElement||!tableOf(element)){return;}
if(disabled(element)){event.preventDefault();return;}
if(send(page,element,element.getAttribute(ACTION))){event.preventDefault();}}
function changed(page,event){const input=event.target;if(!(input instanceof HTMLInputElement)||input.type!=="checkbox"||!input.hasAttribute(ACTION)){return;}
const action=input.checked?input.getAttribute(ACTION):input.getAttribute(UNCHECKED)??input.getAttribute(ACTION);send(page,input,action);}
function mark(root){for(const box of root.querySelectorAll(`table[${TABLE}] input[type="checkbox"][${ACTION}]`)){box.indeterminate=box.hasAttribute(INDETERMINATE);}}
function seen(page,entries){for(const entry of entries){const table=tableOf(entry.target);if(!entry.isIntersecting||!table||page.loading.has(table)||!entry.target.isConnected){continue;}
const link=entry.target.querySelector(`[${ACTION}]`);if(link&&send(page,link,link.getAttribute(ACTION))){page.loading.add(table);}}}
function watch(page,root){if(!page.observer){return;}
for(const row of root.querySelectorAll(`table[${TABLE}] tr.${MORE}`)){page.observer.unobserve(row);page.observer.observe(row);}}
function unwatch(page,element){if(!page.observer){return;}
const rows=element.matches(`tr.${MORE}`)?[element]:Array.from(element.querySelectorAll(`tr.${MORE}`));for(const row of rows){page.observer.unobserve(row);}}
function focused(page,event){const target=event.target;const table=target instanceof Element?tableOf(target):null;page.focused=target instanceof Element&&table&&table.id!==""?{element:target,table:table.id,key:keyOf(target,table),action:target.getAttribute(ACTION)}:null;}
function refocus(page){const last=page.focused;if(!last||last.element.isConnected&&!disabled(last.element)){return;}
const active=page.document.activeElement;if(active&&active!==page.document.body&&active!==last.element&&active.isConnected){return;}
const table=page.document.getElementById(last.table);if(!table||tableOf(table)!==table){return;}
let target=null;if(last.action!==null){const like=Array.from(table.querySelectorAll(`[${ACTION}]`)).filter((element)=>element.getAttribute(ACTION)===last.action&&tableOf(element)===table&&!disabled(element));target=like.find((element)=>last.key!==null&&keyOf(element,table)===last.key)??like[0]??null;}
if(!target){target=table;if(!table.hasAttribute("tabindex")){table.tabIndex=-1;}}
target.focus({preventScroll:true});}
function top(page,sent){const id=typeof sent==="object"&&sent!==null?sent.id:void 0;const table=typeof id==="string"?page.document.getElementById(id):null;if(table&&tableOf(table)===table&&table.getBoundingClientRect().top<0){table.scrollIntoView({block:"start"});}}
function updated(page){mark(page.document);refocus(page);watch(page,page.document);}
function startDataTable(adapter,document=window.document){const running=started.get(document);if(running){return running;}
const view=document.defaultView??window;const page={adapter,document,loading:new WeakSet(),observer:null,focused:null,listening:new AbortController()};if(typeof view.IntersectionObserver==="function"){page.observer=new view.IntersectionObserver((entries)=>seen(page,entries));}
const{signal}=page.listening;document.addEventListener("click",(event)=>clicked(page,event),{signal});document.addEventListener("change",(event)=>changed(page,event),{signal});document.addEventListener("focusin",(event)=>focused(page,event),{signal});const unsubscribe=[adapter.register(TOP,(sent)=>top(page,sent)),adapter.onCall((call,phase)=>{if(phase==="done"){const table=tableOf(call.element);if(table){page.loading.delete(table);}
updated(page);}}),adapter.onNodeRemoving((element)=>unwatch(page,element))];mark(document);watch(page,document);const stop=()=>{if(started.get(document)===stop){started.delete(document);page.listening.abort();page.observer?.disconnect();unsubscribe.forEach((each)=>each());}};started.set(document,stop);return stop;}
return{startDataTable};})();startDataTable(bailsAdapter());
