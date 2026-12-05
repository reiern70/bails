/* Bails' JavaScript client, built from client/src by client/scripts/build.mjs. MIT OR Apache-2.0. */
(()=>{"use strict";
const PROTOCOL_VERSION=1;const AJAX_HEADER='Bails-Ajax';const EVENT_ATTRIBUTE_PREFIX='data-bails-on-';const STATE_FIELD='bails-state';const TOKEN_FIELD='bails-token';const CALLS_META='bails-calls';const WIDGET_ATTRIBUTE='data-bails-widget';const HEAD_ATTRIBUTE='data-bails-head';const PUSH_PATH='/_bails/push';const PUSH_ATTRIBUTE='data-bails-push';const PUSH_EVENT='push';const TOPIC_FIELD='topic';const DATA_FIELD='data';const TOKEN_PARAM='t';const LAST_PARAM='last';class Listeners{#listeners=[];#what;constructor(what){this.#what=what;}
add(listener){if(typeof listener!=='function'){throw new TypeError(`Bails: a listener of ${this.#what} is a function`);}
const own=(value)=>listener(value);this.#listeners.push(own);return()=>{this.#listeners=this.#listeners.filter((other)=>other!==own);};}
notify(value){for(const listener of this.#listeners.slice()){try{listener(value);}catch(error){console.error(`Bails: a listener of ${this.#what} failed`,error);}}}}
const ELEMENT_NODE=1;const HTML_NAMESPACE='http://www.w3.org/1999/xhtml';const BODY_START=/^\s*<body[\s/>]/i;function parse(html,id,document){if(BODY_START.test(html)){const page=document.implementation.createHTMLDocument('');page.documentElement.innerHTML=html;return page.body;}
const template=document.createElement('template');template.innerHTML=html;const elements=Array.from(template.content.children);return elements.find((element)=>element.id===id)??elements[0]??null;}
function morph(target,next,cx){morphNode(target,next,cx);}
function morphNode(from,to,cx){if(from.nodeType!==to.nodeType){replace(from,to,cx);return;}
if(from.nodeType!==ELEMENT_NODE){if(from.nodeValue!==to.nodeValue){from.nodeValue=to.nodeValue;}
return;}
const element=from;const next=to;if(!sameTag(element,next)){replace(element,next,cx);return;}
const version=element.getAttribute(WIDGET_ATTRIBUTE);const nextVersion=next.getAttribute(WIDGET_ATTRIBUTE);if(version!==null||nextVersion!==null){if(version!==nextVersion){replace(element,next,cx);}
return;}
morphElement(element,next,cx);}
function morphElement(from,to,cx){syncAttributes(from,to);const tag=from.namespaceURI===HTML_NAMESPACE?from.localName:'';if(tag==='template'){if(from.innerHTML!==to.innerHTML){from.innerHTML=to.innerHTML;}}else if(tag==='textarea'){morphTextArea(from,to,cx);}else if(tag==='select'){morphSelect(from,to,cx);}else if((from).isContentEditable===true&&from.ownerDocument.activeElement===from){}else{morphChildren(from,to,cx);if(tag==='input'){morphInput(from,cx);}}}
function syncAttributes(from,to){for(const attribute of Array.from(from.attributes)){if(!to.hasAttributeNS(attribute.namespaceURI,attribute.localName)){from.removeAttributeNS(attribute.namespaceURI,attribute.localName);}}
for(const attribute of Array.from(to.attributes)){if(from.getAttributeNS(attribute.namespaceURI,attribute.localName)!==attribute.value){from.setAttributeNS(attribute.namespaceURI,attribute.name,attribute.value);}}}
function morphInput(input,cx){if(input.type==='file'||cx.keeps(input)){return;}
if(input.type==='checkbox'||input.type==='radio'){input.checked=input.defaultChecked;}else if(input.value!==input.defaultValue){input.value=input.defaultValue;}}
function morphTextArea(area,to,cx){const text=to.defaultValue;if(area.defaultValue!==text){area.defaultValue=text;}
if(!cx.keeps(area)&&area.value!==text){area.value=text;}}
function morphSelect(select,to,cx){const kept=cx.keeps(select)?Array.from(select.selectedOptions,(option)=>option.value):null;morphChildren(select,to,cx);for(const option of Array.from(select.options)){option.selected=kept===null?option.defaultSelected:kept.includes(option.value);}
if(kept===null&&!select.multiple&&select.size<=1&&select.selectedIndex<0){const first=Array.from(select.options).find((option)=>!option.disabled);if(first){first.selected=true;}}}
function morphChildren(from,to,cx){const wanted=new Set();for(const child of Array.from(to.children)){if(child.id){wanted.add(child.id);}}
const byId=new Map();for(const child of Array.from(from.children)){if(child.id&&wanted.has(child.id)&&!byId.has(child.id)){byId.set(child.id,child);}}
let cursor=from.firstChild;let next=to.firstChild;while(next){const following=next.nextSibling;while(cursor&&hasId(cursor)&&byId.get((cursor).id)!==cursor){const gone=cursor;cursor=cursor.nextSibling;remove(gone,cx);}
let match=null;if(hasId(next)){const id=(next).id;match=byId.get(id)??null;byId.delete(id);}else if(cursor&&sameKind(cursor,next)){match=cursor;}
if(match===null){from.insertBefore(next,cursor);if(next.nodeType===ELEMENT_NODE){cx.added(next);}}else{if(match===cursor){cursor=cursor.nextSibling;}else{from.insertBefore(match,cursor);}
morphNode(match,next,cx);}
next=following;}
while(cursor){const gone=cursor;cursor=cursor.nextSibling;remove(gone,cx);}}
function hasId(node){return node.nodeType===ELEMENT_NODE&&(node).id!=='';}
function sameKind(old,next){if(old.nodeType!==next.nodeType){return false;}
return old.nodeType!==ELEMENT_NODE||(!hasId(old)&&sameTag(old,next));}
function sameTag(a,b){return a.localName===b.localName&&a.namespaceURI===b.namespaceURI;}
function replace(from,to,cx){if(from.nodeType===ELEMENT_NODE){cx.removing(from);}
from.replaceWith(to);if(to.nodeType===ELEMENT_NODE){cx.added(to);}}
function remove(node,cx){if(node.nodeType===ELEMENT_NODE){cx.removing(node);}
node.remove();}
const BUSY_CLASS='bails-busy';const VEIL_CLASS='bails-veil';const ERROR_CLASS='bails-error';const TOP='2147483647';class Busy{#document;#delay;#timer=undefined;#veil=null;#message=null;constructor(document,delay){this.#document=document;this.#delay=delay;}
start(){this.#hideMessage();this.#document.documentElement.classList.add(BUSY_CLASS);if(this.#timer!==undefined||this.#veil?.isConnected){return;}
const delay=this.#delay();if(delay<=0){this.showVeil();}else if(Number.isFinite(delay)){this.#timer=setTimeout(()=>this.showVeil(),delay);}}
stop(){this.#document.documentElement.classList.remove(BUSY_CLASS);clearTimeout(this.#timer);this.#timer=undefined;this.#veil?.remove();}
end(){this.stop();this.#hideMessage();}
showVeil(){clearTimeout(this.#timer);this.#timer=undefined;if(!this.#veil){const veil=this.#document.createElement('div');veil.className=VEIL_CLASS;veil.setAttribute('aria-hidden','true');Object.assign(veil.style,{position:'fixed',top:'0',right:'0',bottom:'0',left:'0',zIndex:TOP,cursor:'wait',background:'rgba(128, 128, 128, 0.25)'});this.#veil=veil;}
if(!this.#veil.isConnected){this.#parent().append(this.#veil);}}
showMessage(text){if(!this.#message){const message=this.#document.createElement('div');message.className=ERROR_CLASS;message.setAttribute('role','alert');Object.assign(message.style,{position:'fixed',top:'1rem',left:'50%',transform:'translateX(-50%)',maxWidth:'calc(100% - 2rem)',zIndex:TOP,padding:'0.75rem 1rem',borderRadius:'0.375rem',background:'#b3261e',color:'#fff',font:'0.875rem/1.4 system-ui, sans-serif',boxShadow:'0 2px 8px rgba(0, 0, 0, 0.3)',cursor:'pointer'});message.addEventListener('click',()=>this.#hideMessage());this.#message=message;}
this.#message.textContent=text;if(!this.#message.isConnected){this.#parent().append(this.#message);}}
#hideMessage(){this.#message?.remove();}
#parent(){return this.#document.body??this.#document.documentElement;}}
const EVENTS=['click','dblclick','change','input','submit','keydown','keyup','focusin','focusout'];const NOT_TYPED=new Set(['checkbox','radio','file','hidden','submit','button','reset','image','range','color']);class Client{options={veilDelay:300,timeout:60_000,errorText:'The page could not be updated. Please try again.'};added=new Listeners('the elements added');removing=new Listeners('the elements removed');messages=new Listeners('the messages');#functions=new Map();#environment;#document;#busy;#queue=[];#current=null;#controller=null;#leaving=false;#stopped=false;#edits=new WeakMap();#editCount=0;constructor(environment){this.#environment=environment;this.#document=environment.window.document;this.#busy=new Busy(this.#document,()=>this.options.veilDelay);}
listen(){this.#stopped=false;const window=this.#environment.window;const edited=(event)=>{if(isElement(event.target)){this.#edits.set(event.target,++this.#editCount);}};const handle=(event)=>this.#handle(event);const shown=(event)=>{if(event.persisted){this.#leaving=false;this.#busy.stop();}};this.#document.addEventListener('input',edited,true);this.#document.addEventListener('change',edited,true);for(const type of EVENTS){this.#document.addEventListener(type,handle);}
window.addEventListener('pageshow',shown);let loaded=false;const load=()=>{if(!loaded){loaded=true;this.#pageCalls();}};if(this.#document.readyState==='loading'){this.#document.addEventListener('DOMContentLoaded',load,{once:true});}else{queueMicrotask(load);}
return()=>{loaded=true;this.#document.removeEventListener('input',edited,true);this.#document.removeEventListener('change',edited,true);for(const type of EVENTS){this.#document.removeEventListener(type,handle);}
this.#document.removeEventListener('DOMContentLoaded',load);window.removeEventListener('pageshow',shown);this.#halt();};}
api(){return Object.freeze({fire:(element,event,fields)=>this.fire(element,event,fields),register:(name,fn)=>this.register(name,fn),onNodeAdded:(listener)=>this.added.add(listener),onNodeRemoving:(listener)=>this.removing.add(listener),onMessage:(listener)=>this.messages.add(listener),configure:(options)=>this.configure(options)});}
fire(element,event,fields){if(!isElement(element)||typeof event!=='string'||!/^[A-Za-z0-9-]+$/.test(event)){throw new TypeError('Bails: fire an event, named with ASCII letters, digits and -, at an element');}
const sent=fieldsOf(fields);const attribute=EVENT_ATTRIBUTE_PREFIX+event;const source=element.closest(`[${attribute}]`);const url=source?.getAttribute(attribute);if(!source||!url||this.#leaving||this.#stopped){return false;}
this.#enqueue({url,source,event,form:null,control:null,fields:sent});return true;}
register(name,fn){if(typeof name!=='string'||typeof fn!=='function'){throw new TypeError('Bails: register a function under a name');}
this.#functions.set(name,fn);}
configure(options){const{veilDelay,timeout,errorText}=options??{};if(typeof veilDelay==='number'&&!Number.isNaN(veilDelay)){this.options.veilDelay=veilDelay;}
if(typeof timeout==='number'&&timeout>=0){this.options.timeout=timeout;}
if(typeof errorText==='string'){this.options.errorText=errorText;}}
#handle(event){const target=event.target;const attribute=EVENT_ATTRIBUTE_PREFIX+event.type;const source=isElement(target)?target.closest(`[${attribute}]`):null;const url=source?.getAttribute(attribute);if(!source||!url||event.defaultPrevented){return;}
if(event.type==='submit'||(event.type==='click'&&isLinkOrButton(source))){event.preventDefault();}
if(this.#leaving){return;}
this.#enqueue(this.#request(event,source,url));}
#request(event,source,url){const request={url,source,event:event.type,form:null,control:null,fields:[]};if(event.type==='submit'){const form=isForm(event.target)?event.target:source.closest('form');if(form){request.form=form;request.fields=formFields(form,(event).submitter??null);}}else if(event.type==='change'||event.type==='input'){const control=[event.target,source].find(isNamedControl)??null;if(control){request.control=control;request.fields=controlFields(control);}}
return request;}
#enqueue(request){if(request.event==='submit'&&request.form){const same=(other)=>other?.event==='submit'&&other.form===request.form;if(same(this.#current)||this.#queue.some(same)){return;}}
const last=this.#queue[this.#queue.length-1];if(last&&(request.event==='input'||request.event==='change')&&last.event===request.event&&last.source===request.source&&last.control===request.control){this.#queue[this.#queue.length-1]=request;return;}
this.#queue.push(request);this.#busy.start();this.#next();}
#next(){if(this.#current||this.#leaving||this.#stopped){return;}
const request=this.#queue.shift();if(!request){this.#busy.stop();return;}
this.#current=request;void this.#send(request);}
async#send(request){const state=meta(this.#document,STATE_FIELD);const token=meta(this.#document,TOKEN_FIELD);const files=request.fields.some(([,value])=>typeof value!=='string');let body;if(files){const window=this.#document.defaultView;body=window?new window.FormData():new FormData();body.append(STATE_FIELD,state);body.append(TOKEN_FIELD,token);for(const[name,value]of request.fields){body.append(name,value);}}else{body=new URLSearchParams();body.append(STATE_FIELD,state);body.append(TOKEN_FIELD,token);for(const[name,value]of request.fields){body.append(name,value);}}
const since=this.#editCount;const controller=new AbortController();this.#controller=controller;const timeout=this.options.timeout;const timer=timeout>0?setTimeout(()=>controller.abort(),timeout):undefined;controller.signal.addEventListener('abort',()=>clearTimeout(timer),{once:true});let status=0;let answer;try{const response=await this.#environment.fetch(request.url,{method:'POST',headers:files
?{[AJAX_HEADER]:'1',Accept:'application/json'}
:{[AJAX_HEADER]:'1','Content-Type':'application/x-www-form-urlencoded;charset=UTF-8',Accept:'application/json'},body:files?body:body.toString(),credentials:'same-origin',signal:controller.signal});status=response.status;if(status!==200||!isJson(response)){throw new Error(`the answer is ${status}, not JSON`);}
answer=await response.json();}catch(error){if(this.#current===request){this.#fail(status,error);}
return;}finally{clearTimeout(timer);}
if(this.#current!==request){return;}
try{await this.#apply(answer,since,controller.signal);}catch(error){if(this.#current===request){this.#fail(status,error);}
return;}
if(this.#current===request){this.#current=null;this.#controller=null;this.#next();}}
#halt(){this.#stopped=true;this.#queue=[];this.#current=null;const controller=this.#controller;this.#controller=null;controller?.abort();this.#busy.end();}
#fail(status,error){console.error(`Bails: the request failed (${status})`,error);this.#queue=[];this.#current=null;this.#controller=null;this.#busy.stop();const window=this.#environment.window;const event=new window.CustomEvent('bails:error',{detail:{status},cancelable:true});if(this.#document.dispatchEvent(event)){this.#busy.showMessage(this.options.errorText);}}
async#apply(answer,since,signal){if(!isAnswer(answer)){this.#leave();this.#environment.reload();return;}
if(typeof answer.redirect==='string'){this.#leave();this.#environment.assign(answer.redirect);return;}
if(answer.reload===true){this.#leave();this.#environment.reload();return;}
if(typeof answer.state==='string'){setMeta(this.#document,STATE_FIELD,answer.state);}
if(typeof answer.url==='string'){const history=this.#environment.window.history;history.replaceState(history.state,'',answer.url);}
await this.#head(list(answer.head),signal);if(signal.aborted){return;}
const focus=saveFocus(this.#document);for(const update of list(answer.updates)){this.#update(update,since);}
restoreFocus(this.#document,focus);if(typeof answer.focus==='string'){(this.#document.getElementById(answer.focus))?.focus();}
for(const call of list(answer.calls)){this.#call(call);}}
async#head(items,signal){const has=new Set();for(const element of this.#document.querySelectorAll(`[${HEAD_ATTRIBUTE}]`)){has.add(element.getAttribute(HEAD_ATTRIBUTE)??'');}
const loading=[];for(const item of items){const url=item?.url;if(typeof url!=='string'||url===''||has.has(url)){continue;}
const element=headElement(this.#document,item.kind,url);if(!element){continue;}
has.add(url);loading.push(loaded(element,url,signal));(this.#document.head??this.#document.documentElement).append(element);}
if(loading.length===0){return;}
const timeout=this.options.timeout;let timer;const late=new Promise((resolve)=>{signal.addEventListener('abort',()=>{clearTimeout(timer);resolve();},{once:true});if(timeout>0){timer=setTimeout(()=>{console.error('Bails: the scripts and style sheets of the answer did not load in time');resolve();},timeout);}});await Promise.race([Promise.all(loading),late]);clearTimeout(timer);}
#leave(){this.#leaving=true;this.#queue=[];this.#busy.showVeil();}
#update(update,since){if(typeof update?.id!=='string'||typeof update.html!=='string'){return;}
const target=this.#document.getElementById(update.id);const next=target&&parse(update.html,update.id,this.#document);if(!target||!next){return;}
const added=[];morph(target,next,{removing:(element)=>this.removing.notify(element),added:(element)=>added.push(element),keeps:(control)=>this.#keeps(control,since)});for(const element of added){if(element.isConnected){this.added.notify(element);}}}
#keeps(control,since){const typing=control===this.#document.activeElement&&isTyped(control);return typing||(this.#edits.get(control)??0)>since;}
#pageCalls(){const content=meta(this.#document,CALLS_META);if(content===''){return;}
let calls;try{calls=JSON.parse(content);}catch(error){console.error('Bails: the calls of the page are not JSON',error);return;}
for(const call of list(calls)){this.#call(call);}}
#call(call){const name=call?.name;const fn=typeof name==='string'?this.#functions.get(name):undefined;if(!fn){console.error(`Bails: no function is registered as "${String(name)}"`);return;}
try{fn(...list(call.args));}catch(error){console.error(`Bails: the function "${name}" failed`,error);}}}
function fieldsOf(fields){const sent=[];for(const[name,value]of Object.entries(fields??{})){if(name===STATE_FIELD||name===TOKEN_FIELD){throw new TypeError(`Bails: the field ${name} is the client's own`);}
for(const item of Array.isArray(value)?value:[value]){if(item!==null&&item!==undefined){sent.push([name,String(item)]);}}}
return sent;}
function isElement(target){return(target)?.nodeType===1;}
function isForm(target){return isElement(target)&&target.localName==='form';}
function isLinkOrButton(element){const tag=element.localName;if(tag==='a'||tag==='area'||tag==='button'){return true;}
return tag==='input'&&['submit','button','image','reset'].includes((element).type);}
function isNamedControl(target){if(!isElement(target)||!['input','select','textarea'].includes(target.localName)){return false;}
return(target).name!=='';}
function isTyped(control){return(control.localName==='textarea'||(control.localName==='input'&&!NOT_TYPED.has((control).type)));}
function formFields(form,submitter){const fields=[];const window=form.ownerDocument.defaultView;const data=window?new window.FormData(form):new FormData(form);for(const[name,value]of data){if(typeof value==='string'){fields.push([name,value]);}else if(value.name!==''||value.size>0){fields.push([name,value]);}}
const button=submitter;if(button?.name&&!button.disabled){fields.push([button.name,button.value]);}
return fields;}
function controlFields(control){const name=(control).name;if(control.localName==='select'){return Array.from((control).selectedOptions,(option)=>[name,option.value]);}
const input=control;if(control.localName==='input'&&(input.type==='checkbox'||input.type==='radio')){return input.checked?[[name,input.value]]:[];}
return[[name,input.value]];}
function headElement(document,kind,url){let element;if(kind==='script'){const script=document.createElement('script');script.type='module';script.async=false;script.src=url;element=script;}else if(kind==='style'){const link=document.createElement('link');link.rel='stylesheet';link.href=url;element=link;}else{return null;}
element.setAttribute(HEAD_ATTRIBUTE,url);return element;}
function loaded(element,url,signal){return new Promise((resolve)=>{element.addEventListener('load',()=>resolve(),{once:true,signal});element.addEventListener('error',()=>{console.error(`Bails: ${url} did not load`);resolve();},{once:true,signal});});}
function meta(document,name){return document.querySelector(`meta[name="${name}"]`)?.getAttribute('content')??'';}
function setMeta(document,name,content){let element=document.querySelector(`meta[name="${name}"]`);if(!element){element=document.createElement('meta');element.setAttribute('name',name);(document.head??document.documentElement).append(element);}
element.setAttribute('content',content);}
function isJson(response){const type=response.headers.get('Content-Type')??'';return type.split(';')[0].trim().toLowerCase()==='application/json';}
function isAnswer(answer){return typeof answer==='object'&&answer!==null&&(answer).v===PROTOCOL_VERSION;}
function list(value){return Array.isArray(value)?(value):[];}
function saveFocus(document){const element=document.activeElement;if(!element||element===document.body||element===document.documentElement){return null;}
const input=element;let start=null;let end=null;try{start=typeof input.selectionStart==='number'?input.selectionStart:null;end=typeof input.selectionEnd==='number'?input.selectionEnd:null;}catch{}
return{element,start,end};}
function restoreFocus(document,focus){if(!focus){return;}
const element=focus.element.isConnected
?focus.element
:focus.element.id
?document.getElementById(focus.element.id)
:null;if(!element||document.activeElement===element){return;}
(element).focus({preventScroll:true});if(focus.start!==null&&focus.end!==null&&document.activeElement===element){try{(element).setSelectionRange(focus.start,focus.end);}catch{}}}
if(!window.Bails){const client=new Client({window,fetch:(url,init)=>window.fetch(url,init),assign:(url)=>window.location.assign(url),reload:()=>window.location.reload()});client.listen();window.Bails=client.api();}
})();
