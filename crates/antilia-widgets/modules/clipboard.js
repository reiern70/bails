/* The browser side of the widgets of antilia-widgets, built from widgets/src/clipboard.ts and the modules of @antilia/rendered in widgets/vendor/antilia-rendered-v11.0.0-RC25.tgz by widgets/scripts/build.mjs. Apache-2.0. */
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
return{bailsAdapter};})();const{startClipboard}=(()=>{var COPY="data-antilia-copy";var COPY_ON="data-antilia-copy-on";var COPIED="data-antilia-copied";var HOST_CLASS="data-antilia-host-class";var MARK="antilia-clipboard-copied";var BUFFER="antilia-clipboard-buffer";var STATUS="antilia-clipboard-status";var SHOWN=1500;var COPY_CALL="antilia.clipboard.copy";var MAX_TEXT=64*1024;var shown=new WeakMap();var started=new WeakMap();function windowOf(page){return page.defaultView??window;}
function copyOf(button,selector){const template=button.querySelector(":scope > template");const part=template?.content.querySelector(selector)?.cloneNode(true);return part instanceof Element?part:null;}
function status(button){const page=button.ownerDocument;const found=page.getElementById(STATUS);if(found){return found;}
const made=copyOf(button,'[role="status"]');if(!(made instanceof HTMLElement)||!page.body){return null;}
made.id=STATUS;page.body.append(made);return made;}
function start(root){const button=root instanceof Element&&root.matches(`[${COPY}]`)?root:root.querySelector(`[${COPY}]`);if(button){status(button);}}
function copyThroughBuffer(text,page,button){const before=page.activeElement;const buffer=page.createElement("textarea");buffer.className=BUFFER;buffer.value=text;buffer.readOnly=true;buffer.tabIndex=-1;buffer.setAttribute("aria-hidden","true");page.body.append(buffer);try{buffer.select();if(!page.execCommand("copy")){throw new Error("the browser copies nothing");}}finally{buffer.remove();button?.focus({preventScroll:true});if(page.activeElement!==button&&before instanceof HTMLElement){before.focus({preventScroll:true});}}}
async function write(text,page,button){const clipboard=windowOf(page).navigator.clipboard;if(clipboard&&typeof clipboard.writeText==="function"){try{await clipboard.writeText(text);return;}catch{}}
copyThroughBuffer(text,page,button);}
function showMark(button){const view=windowOf(button.ownerDocument);const before=shown.get(button);if(before){view.clearTimeout(before.timer);before.mark.remove();button.classList.remove(...before.added);}
const mark=copyOf(button,`.${MARK}`);if(!mark){return;}
const classes=(button.getAttribute(HOST_CLASS)??"").split(/\s+/).filter((name)=>name!=="");const added=classes.filter((name)=>!button.classList.contains(name));button.classList.add(...added);button.append(mark);const timer=view.setTimeout(()=>{mark.remove();button.classList.remove(...added);shown.delete(button);},SHOWN);shown.set(button,{mark,added,timer});}
async function copy(button){const text=button.getAttribute(COPY)??"";try{await write(text,button.ownerDocument,button);}catch(problem){console.error("@antilia/rendered: the text could not be copied",problem);return;}
showMark(button);const region=status(button);if(region){region.textContent=button.getAttribute(COPIED)??"";}}
async function copySent(page,sent){const text=typeof sent==="object"&&sent!==null?sent.text:void 0;if(typeof text!=="string"){return;}
if(text.length>MAX_TEXT){console.error(`@antilia/rendered: a text of ${text.length} characters is not copied, more than ${MAX_TEXT}`);return;}
try{await write(text,page);}catch(problem){console.error("@antilia/rendered: the text could not be copied",problem);}}
function onEvent(event){const target=event.target;const button=target instanceof Element?target.closest(`[${COPY}]`):null;if(!button||(button.getAttribute(COPY_ON)??"click")!==event.type){return;}
if(event.type==="dblclick"){windowOf(button.ownerDocument).getSelection()?.removeAllRanges();}
void copy(button);}
function startClipboard(adapter,page=document){const running=started.get(page);if(running){return running;}
page.addEventListener("click",onEvent);page.addEventListener("dblclick",onEvent);const unsubscribe=[adapter.register(COPY_CALL,(sent)=>void copySent(page,sent)),adapter.onNodeAdded(start)];start(page);const stop=()=>{if(started.get(page)===stop){started.delete(page);page.removeEventListener("click",onEvent);page.removeEventListener("dblclick",onEvent);unsubscribe.forEach((each)=>each());}};started.set(page,stop);return stop;}
return{startClipboard};})();startClipboard(bailsAdapter());
