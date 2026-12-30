/* Bails' JavaScript client, built from client/src by client/scripts/build.mjs. Apache-2.0. */
(()=>{"use strict";
const PROTOCOL_VERSION=1;const AJAX_HEADER='Bails-Ajax';const SOCKET_HEADER='Bails-Socket';const EVENT_ATTRIBUTE_PREFIX='data-bails-on-';const STATE_FIELD='bails-state';const TOKEN_FIELD='bails-token';const STATE_PARAM='s';const RESOURCE_PARAM='r';const EVENT_PARAM='e';const LINK_KEY_SEPARATOR='~';const LIMITS_PARAM='bails-limits';function linkEventUrl(href){const at=href.indexOf('?');if(at<0){return null;}
let url=href.slice(0,at);let first=true;let events=0;for(const pair of href.slice(at+1).split('&')){const equals=pair.indexOf('=');const name=equals<0?pair:pair.slice(0,equals);let kept=pair;if(name===STATE_PARAM){continue;}
if(name===EVENT_PARAM){const key=pair.indexOf(LINK_KEY_SEPARATOR);if(key<0){return null;}
kept=pair.slice(0,key);events+=1;}
url+=(first?'?':'&')+kept;first=false;}
return events===1?url:null;}
const CALL_LISTENERS_ATTRIBUTE='data-bails-call-listeners';const AJAX_ATTRIBUTE='data-bails-ajax';const CHILD_FIELD='bails-child';const KEY_FIELD='bails-key';const MODIFIERS_FIELD='bails-modifiers';const LISTENS_ATTRIBUTE='data-bails-listens';const TIMER_EVENT='timer';const TIMER_ATTRIBUTE='data-bails-timer';const TIMER_TOKEN=/^(?:(timer-\d+):)?(\d+)$/;const CLIENT_INFO_EVENT='client-info';const ClientInfoField={timeZone:'time-zone',utcOffset:'utc-offset',language:'language',screenWidth:'screen-width',screenHeight:'screen-height',windowWidth:'window-width',windowHeight:'window-height',pixelRatio:'pixel-ratio',dark:'dark',reducedMotion:'reduced-motion',touch:'touch',};const CLIENT_INFO_LANGUAGES=8;const SHORTEST_TIMER_INTERVAL=100;const PARAM_VALUE_LIMIT=4096;const DYNAMIC_PARAMS_LIMIT=32;function isReservedParam(name){return name.startsWith('bails-')||['e','s','k','r','t','c'].includes(name)||name.includes(LINK_KEY_SEPARATOR);}
const VEILS_LIMIT=16;const UPLOAD_PROGRESS_ATTRIBUTE='data-bails-upload-progress';const CALLS_META='bails-calls';const PAGE_META='bails-page';const AWAY_META='bails-away';const FORK_META='bails-fork';const FORK_FIELD='bails-fork';const VEIL_META='bails-veil';const TAB_STATE_META='bails-tab-state';const TAB_FIELD='bails-tab';const FOCUS_FIELD='bails-focus';const FOCUS_ID_LIMIT=1024;const BESIDE_FIELD='bails-beside';const LEAVING_FIELD='bails-leaving';const LEAVING_ID_FIELD='bails-leaving-id';const LEAVING_COOKIE='bails-leaving';const LEAVING_COOKIE_AGE=10;const LEAVING_COOKIE_IDS=16;const LEAVING_LIMIT=60_000;const SENT_TWICE_ATTRIBUTE='data-bails-sent-twice';const SENT_TWICE_FIELD='bails-sent-twice';const PAGE_SUBMIT_ATTRIBUTE='data-bails-page-submit';const POPUP_ATTRIBUTE='data-bails-popup';const POPUP_CLOSED_ATTRIBUTE='data-bails-popup-closed';const POPUP_CLOSE_ATTRIBUTE='data-bails-popup-close';const EDITOR_ATTRIBUTE='data-bails-editor';const SAVE_EVENT='save';const CANCEL_EVENT='cancel';const WIDGET_ATTRIBUTE='data-bails-widget';const WIDGET_KEPT_EVENT='bails:widget-kept';const REPLACE_ATTRIBUTE='data-bails-replace';const REPLACE_META='bails-replace';const HEAD_ATTRIBUTE='data-bails-head';const LABEL_CLASSES=['bails-required','bails-invalid','bails-disabled'];const ERROR_PATH='/_bails/error';const ERROR_PAGE_HEADER='bails-error-page';const DOWNLOAD_PATH='/_bails/download';const DOWNLOAD_COOKIE_PREFIX='bails-download-';const DOWNLOADED_EVENT='downloaded';const DOWNLOAD_FAILED_EVENT='download-failed';const STATUS_FIELD='status';const TEXT_FIELD='text';const FAILURE_TEXT_LIMIT=1024;const PUSH_PATH='/_bails/push';const PLACEHOLDER_ATTRIBUTE='data-bails-placeholder';const PUSH_ATTRIBUTE='data-bails-push';const CONNECTED_ATTRIBUTE='data-bails-connected';const PUSH_EVENT='push';const TOPIC_FIELD='topic';const DATA_FIELD='data';const WAITING_PUSHES_LIMIT=64;const TOKEN_PARAM='t';const LAST_PARAM='last';const MARK_PARAM='mark';const MARK_META='bails-push-mark';const EXPIRY_META='bails-session-expiry';const WARNING_META='bails-session-warning';const SESSION_PATH='/_bails/session';const MAX_PUSH_TOKENS=64;const SOCKET_META='bails-socket';const COOKIE_PATH='/_bails/cookie';const COOKIE_FIELD='c';const BASE_META='bails-base';const MAX_BASE_LENGTH=256;function basePath(content){if(content===''){return'';}
if(content.length>MAX_BASE_LENGTH||!/^(?:\/[A-Za-z0-9_-]+)+$/.test(content)){return null;}
return content==='/_bails'||content.startsWith('/_bails/')?null:content;}
function basePathOf(document){return basePath(document.querySelector(`meta[name="${BASE_META}"]`)?.getAttribute('content')??'');}
const Topic=Object.freeze({AJAX_CALL_INIT:'/ajax/call/init',AJAX_CALL_QUEUED:'/ajax/call/queued',AJAX_CALL_DROPPED:'/ajax/call/dropped',AJAX_CALL_BEFORE:'/ajax/call/before',AJAX_CALL_PRECONDITION:'/ajax/call/precondition',AJAX_CALL_BEFORE_SEND:'/ajax/call/beforeSend',AJAX_CALL_AFTER:'/ajax/call/after',AJAX_CALL_PROGRESS:'/ajax/call/progress',AJAX_CALL_SUCCESS:'/ajax/call/success',AJAX_CALL_FAILURE:'/ajax/call/failure',AJAX_CALL_COMPLETE:'/ajax/call/complete',AJAX_CALL_DONE:'/ajax/call/done',LAZY_SUCCESS:'/lazy/success',DOM_NODE_ADDED:'/dom/node/added',DOM_NODE_REMOVING:'/dom/node/removing',WEBSOCKET_OPEN:'/websocket/open',WEBSOCKET_MESSAGE:'/websocket/message',WEBSOCKET_CLOSED:'/websocket/closed',WEBSOCKET_ERROR:'/websocket/error',PUSH_OPEN:'/push/open',PUSH_MESSAGE:'/push/message',PUSH_CLOSED:'/push/closed',DOWNLOAD_BEFORE:'/download/before',DOWNLOAD_SUCCESS:'/download/success',DOWNLOAD_FAILURE:'/download/failure',TAB_DUPLICATE:'/tab/duplicate'});const ALL_TOPICS='*';class Topics{#subscribers=new Map();subscribe(topic,subscriber){if(typeof topic!=='string'||topic===''||typeof subscriber!=='function'){throw new TypeError('Bails: subscribe a function to a topic');}
const own={subscriber};this.#subscribers.set(topic,[...(this.#subscribers.get(topic)??[]),own]);return()=>this.#remove(topic,(other)=>other===own);}
unsubscribe(topic,subscriber){if(topic===undefined||topic===null){this.#subscribers.clear();}else if(subscriber===undefined||subscriber===null){this.#subscribers.delete(topic);}else{this.#remove(topic,(other)=>other.subscriber===subscriber);}}
publish(topic,...args){const event=Object.freeze({type:topic});let passed=true;const subscriptions=[...(this.#subscribers.get(topic)??[]),...(this.#subscribers.get(ALL_TOPICS)??[])];for(const{subscriber}of subscriptions){try{if((subscriber)(event,...args)===false){passed=false;}}catch(error){console.error(`Bails: a subscriber of ${topic} failed`,error);}}
return passed;}
#remove(topic,removed){const kept=(this.#subscribers.get(topic)??[]).filter((other)=>!removed(other));if(kept.length>0){this.#subscribers.set(topic,kept);}else{this.#subscribers.delete(topic);}}}
const POLICY='bails';const policies=new WeakMap();function factoryOf(document){return(document.defaultView)?.trustedTypes;}
function policyOf(document){const factory=factoryOf(document);if(!factory){return null;}
let policy=policies.get(factory);if(policy===undefined){try{policy=factory.createPolicy(POLICY,{createHTML:(html)=>html,createScript:(script)=>script,createScriptURL:(url)=>{if(!isWebUrl(document,url)){throw new TypeError(`Bails: the script ${url} is not of the web`);}
return url;}});}catch{policy=null;}
policies.set(factory,policy);}
return policy;}
function isWebUrl(document,url){try{const protocol=new URL(url,document.baseURI).protocol;return protocol==='https:'||protocol==='http:';}catch{return false;}}
function trustedHtml(document,html){return(policyOf(document)?.createHTML(html)??html);}
function trustedScriptUrl(document,url){return(policyOf(document)?.createScriptURL(url)??url);}
function trustedData(document,data){return(policyOf(document)?.createScript(data)??data);}
function trustedAttribute(element,attribute){const{value}=attribute;const document=element.ownerDocument;const type=factoryOf(document)?.getAttributeType(element.localName,attribute.localName,element.namespaceURI,attribute.namespaceURI);switch(type){case'TrustedHTML':return trustedHtml(document,value);case'TrustedScript':return(policyOf(document)?.createScript(value)??value);case'TrustedScriptURL':try{return trustedScriptUrl(document,value);}catch(error){console.error(error);return null;}
default:return value;}}
const ELEMENT_NODE=1;const HTML_NAMESPACE='http://www.w3.org/1999/xhtml';const OPENABLE='details, dialog';const written=new WeakMap();const BODY_START=/^\s*<body[\s/>]/i;function parse(html,id,document,parent=null){if(BODY_START.test(html)){return parsePage(html,document).body;}
const template=document.createElement('template');let root=template.content;if(parent===null||parent.namespaceURI===HTML_NAMESPACE){template.innerHTML=trustedHtml(document,html);}else{const context=template.content.ownerDocument.importNode(parent,false);context.innerHTML=trustedHtml(document,html);root=context;}
const elements=Array.from(root.children);return elements.find((element)=>element.id===id)??elements[0]??null;}
function parsePage(html,document){const page=document.implementation.createHTMLDocument('');page.documentElement.innerHTML=trustedHtml(document,html);return page;}
function replaces(next,byDefault){const value=next.getAttribute(REPLACE_ATTRIBUTE);return value==='1'||(value!=='0'&&byDefault);}
function morph(target,next,cx,whole=false){if(whole){replace(target,next,cx);}else{morphNode(target,next,cx,false);}}
function remember(root){const elements=Array.from(root.querySelectorAll(OPENABLE));if(root instanceof Element&&isOpenable(root)){elements.push(root);}
for(const element of elements){if(!written.has(element)){written.set(element,element.hasAttribute('open'));}}}
function isOpenable(element){return element.namespaceURI===HTML_NAMESPACE&&(element.localName==='details'||element.localName==='dialog');}
function morphOpen(element,next){const open=next.hasAttribute('open');const before=written.get(element);written.set(element,open);if(before===open||element.hasAttribute('open')===open){return;}
if(element.localName==='dialog'){const dialog=element;if(open){dialog.show();}else{dialog.close();}}else if(open){element.setAttribute('open','');}else{element.removeAttribute('open');}}
function morphNode(from,to,cx,byPlace){if(from.nodeType!==to.nodeType){replace(from,to,cx);return;}
if(from.nodeType!==ELEMENT_NODE){if(from.nodeValue!==to.nodeValue){from.nodeValue=to.nodeValue;}
return;}
const element=from;const next=to;if(!sameTag(element,next)||next.getAttribute(REPLACE_ATTRIBUTE)==='1'){replace(element,next,cx);return;}
const version=element.getAttribute(WIDGET_ATTRIBUTE);const nextVersion=next.getAttribute(WIDGET_ATTRIBUTE);if(version!==null||nextVersion!==null){if(version!==nextVersion){replace(element,next,cx);}else{element.dispatchEvent(new CustomEvent(WIDGET_KEPT_EVENT,{detail:next,bubbles:true}));}
return;}
morphElement(element,next,cx,byPlace);}
function morphElement(from,to,cx,byPlace){if(isControl(from)&&from.getAttribute('name')!==to.getAttribute('name')){if(byPlace){cx.renamed(from);}
cx={...cx,keeps:()=>false};}
const openable=isOpenable(from);syncAttributes(from,to,openable);if(openable){morphOpen(from,to);}
const tag=from.namespaceURI===HTML_NAMESPACE?from.localName:'';if(tag==='template'){if(from.innerHTML!==to.innerHTML){(from).content.replaceChildren((to).content);}}else if(tag==='textarea'){morphTextArea(from,to,cx);}else if(tag==='select'){morphSelect(from,to,cx);}else if((from).isContentEditable===true&&from.ownerDocument.activeElement===from){}else{morphChildren(from,to,cx);if(tag==='input'){morphInput(from,cx);}}}
function syncAttributes(from,to,openable){for(const attribute of Array.from(from.attributes)){const keeps=isNonce(attribute)||holdsFocus(from,attribute)||(openable&&isOpen(attribute));if(!keeps&&!to.hasAttributeNS(attribute.namespaceURI,attribute.localName)){from.removeAttributeNS(attribute.namespaceURI,attribute.localName);}}
for(const attribute of Array.from(to.attributes)){if(!isNonce(attribute)&&!(openable&&isOpen(attribute))&&from.getAttributeNS(attribute.namespaceURI,attribute.localName)!==attribute.value){const value=trustedAttribute(from,attribute);if(value===null){continue;}
if(attribute.namespaceURI===null){from.setAttribute(attribute.name,value);}else{from.setAttributeNS(attribute.namespaceURI,attribute.name,value);}}}}
function isOpen(attribute){return attribute.namespaceURI===null&&attribute.localName==='open';}
function holdsFocus(element,attribute){return attribute.name==='tabindex'&&attribute.value==='-1'&&element.ownerDocument.activeElement===element;}
function isNonce(attribute){return attribute.namespaceURI===null&&attribute.localName==='nonce';}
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
if(match===null){from.insertBefore(next,cursor);if(next.nodeType===ELEMENT_NODE){remember(next);cx.added(next);}}else{if(match===cursor){cursor=cursor.nextSibling;}else{move(from,match,cursor);}
morphNode(match,next,cx,!hasId(next));}
next=following;}
while(cursor){const gone=cursor;cursor=cursor.nextSibling;remove(gone,cx);}}
function isControl(element){return element.namespaceURI===HTML_NAMESPACE&&['input','select','textarea'].includes(element.localName);}
function move(parent,node,child){const mover=parent;if(typeof mover.moveBefore==='function'){try{mover.moveBefore(node,child);return;}catch{}}
parent.insertBefore(node,child);}
function hasId(node){return node.nodeType===ELEMENT_NODE&&(node).id!=='';}
function sameKind(old,next){if(old.nodeType!==next.nodeType){return false;}
return old.nodeType!==ELEMENT_NODE||(!hasId(old)&&sameTag(old,next));}
function sameTag(a,b){return a.localName===b.localName&&a.namespaceURI===b.namespaceURI;}
function replace(from,to,cx){if(from.nodeType===ELEMENT_NODE){cx.removing(from);}
from.replaceWith(to);if(to.nodeType===ELEMENT_NODE){remember(to);cx.added(to);}}
function remove(node,cx){if(node.nodeType===ELEMENT_NODE){cx.removing(node);}
node.remove();}
const VEILS='.bails-veil, .bails-local-veil';function veiled(target){return target instanceof Element&&target.closest(VEILS)!==null;}
function keepFocus(event){if(veiled(event.target)){event.preventDefault();}}
class CaughtClicks{#document;#pressed=null;#caught=null;constructor(document){this.#document=document;}
start(){const down=(event)=>this.#down(event);const up=(event)=>this.#up(event);this.#document.addEventListener('pointerdown',down,true);this.#document.addEventListener('pointerup',up,true);this.#document.addEventListener('mousedown',keepFocus,true);return()=>{this.#document.removeEventListener('pointerdown',down,true);this.#document.removeEventListener('pointerup',up,true);this.#document.removeEventListener('mousedown',keepFocus,true);this.#pressed=null;this.#caught=null;};}
lowered(){if(this.#caught){queueMicrotask(()=>this.#giveBack());}}
#down(event){if(event.button!==0){return;}
if(veiled(event.target)){this.#pressed=null;return;}
this.#caught=null;this.#pressed=event.target instanceof Element?event.target:null;}
#up(event){const pressed=this.#pressed;this.#pressed=null;if(event.button===0&&pressed&&veiled(event.target)){this.#caught=pressed;}}
#giveBack(){const target=this.#caught;if(!target||this.#covered(target)){return;}
this.#caught=null;const shown=typeof target.checkVisibility!=='function'||target.checkVisibility();if(!target.isConnected||!shown||target.closest(':disabled')!==null){return;}
const window=this.#document.defaultView;if(window&&target instanceof window.HTMLElement){target.click();}else{target.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,composed:true}));}}
#covered(target){const box=target.getBoundingClientRect();const top=typeof this.#document.elementFromPoint==='function'
?this.#document.elementFromPoint(box.left+box.width/2,box.top+box.height/2)
:null;return veiled(top);}}
const BUSY_CLASS='bails-busy';const VEIL_CLASS='bails-veil';const ERROR_CLASS='bails-error';const LOCAL_CLASS='bails-local-veil';const TOP='2147483647';class Busy{#document;#delay;#timer=undefined;#veil=null;#message=null;#held=false;#wanted=false;#lowered;constructor(document,delay,lowered=()=>{}){this.#document=document;this.#delay=delay;this.#lowered=lowered;}
start(veil=true){this.#hideMessage();this.#document.documentElement.classList.add(BUSY_CLASS);this.#wanted||=veil;if(!veil||this.#held||this.#timer!==undefined||this.#veil?.isConnected){return;}
const delay=this.#delay();if(delay<=0){this.showVeil();}else if(Number.isFinite(delay)){this.#timer=setTimeout(()=>this.showVeil(),delay);}}
stop(){this.#document.documentElement.classList.remove(BUSY_CLASS);this.#wanted=false;clearTimeout(this.#timer);this.#timer=undefined;this.#lower();}
end(){this.#held=false;this.stop();this.#hideMessage();}
hold(){this.#held=true;clearTimeout(this.#timer);this.#timer=undefined;this.#lower();}
unwanted(){this.#wanted=false;clearTimeout(this.#timer);this.#timer=undefined;this.#lower();}
release(){if(!this.#held){return;}
this.#held=false;if(this.#wanted){this.start();}}
showVeil(){clearTimeout(this.#timer);this.#timer=undefined;if(!this.#veil){const veil=this.#document.createElement('div');veil.className=VEIL_CLASS;veil.setAttribute('aria-hidden','true');Object.assign(veil.style,{position:'fixed',top:'0',right:'0',bottom:'0',left:'0',zIndex:TOP,display:'flex',alignItems:'center',justifyContent:'center',cursor:'wait',background:'rgba(128, 128, 128, 0.25)'});veil.append(spinnerOf(this.#document,`${VEIL_CLASS}-spinner`));this.#veil=veil;}
if(!this.#veil.isConnected){this.#parent().append(this.#veil);}}
showMessage(text){if(!this.#message){const message=this.#document.createElement('div');message.className=ERROR_CLASS;message.setAttribute('role','alert');Object.assign(message.style,{position:'fixed',top:'1rem',left:'50%',transform:'translateX(-50%)',maxWidth:'calc(100% - 2rem)',zIndex:TOP,padding:'0.75rem 1rem',borderRadius:'0.375rem',background:'#b3261e',color:'#fff',font:'0.875rem/1.4 system-ui, sans-serif',boxShadow:'0 2px 8px rgba(0, 0, 0, 0.3)',cursor:'pointer'});message.addEventListener('click',()=>this.#hideMessage());this.#message=message;}
this.#message.textContent=text;if(!this.#message.isConnected){this.#parent().append(this.#message);}}
veiled(){return this.#veil?.isConnected===true;}
#lower(){if(this.#veil?.isConnected){this.#veil.remove();this.#lowered();}}
#hideMessage(){this.#message?.remove();}
#parent(){return this.#document.body??this.#document.documentElement;}}
class Indicators{#document;#shown=new Map();#busy=new Map();constructor(document){this.#document=document;}
show(id,source){this.#shown.set(id,(this.#shown.get(id)??0)+1);this.#document.getElementById(id)?.removeAttribute('hidden');this.#busy.set(source,(this.#busy.get(source)??0)+1);source.setAttribute('aria-busy','true');}
hide(id,source){const shown=(this.#shown.get(id)??1)-1;if(shown>0){this.#shown.set(id,shown);}else{this.#shown.delete(id);this.#document.getElementById(id)?.setAttribute('hidden','');}
const busy=(this.#busy.get(source)??1)-1;if(busy>0){this.#busy.set(source,busy);}else{this.#busy.delete(source);source.removeAttribute('aria-busy');}}
end(){for(const id of this.#shown.keys()){this.#document.getElementById(id)?.setAttribute('hidden','');}
for(const source of this.#busy.keys()){source.removeAttribute('aria-busy');}
this.#shown.clear();this.#busy.clear();}}
class LocalVeils{#document;#delay;#shown=new Map();#held=false;#lowered;constructor(document,delay,lowered=()=>{}){this.#document=document;this.#delay=delay;this.#lowered=lowered;}
regionOf(source){const marked=source.closest('[data-bails-veil]');const id=marked?.getAttribute('data-bails-veil');return id?this.#document.getElementById(id):(marked??null);}
show(region){const key=region.id||region;let local=this.#shown.get(key);if(!local){local={calls:0,region,veil:null,timer:undefined,frame:undefined};this.#shown.set(key,local);this.#start(key,local);}
local.calls+=1;return key;}
hide(key){const local=this.#shown.get(key);if(local&&--local.calls<=0){this.#remove(local);this.#shown.delete(key);}}
covers(element){for(const local of this.#shown.values()){if(local.veil?.isConnected&&local.region.contains(element)){return true;}}
return false;}
hold(){this.#held=true;this.#shown.forEach((local)=>this.#remove(local));}
release(){if(this.#held){this.#held=false;this.#shown.forEach((local,key)=>this.#start(key,local));}}
end(){this.#held=false;this.#shown.forEach((local)=>this.#remove(local));this.#shown.clear();}
#start(key,local){const delay=this.#delay();if(this.#held||!Number.isFinite(delay)){return;}
if(delay<=0){this.#cover(key,local);}else{local.timer=setTimeout(()=>this.#cover(key,local),delay);}}
#remove(local){clearTimeout(local.timer);local.timer=undefined;if(local.frame!==undefined){this.#document.defaultView?.cancelAnimationFrame?.(local.frame);local.frame=undefined;}
const veil=local.veil;local.veil=null;if(veil?.isConnected){veil.remove();this.#lowered();}}
#cover(key,local){local.timer=undefined;const veil=this.#document.createElement('div');veil.className=LOCAL_CLASS;veil.setAttribute('aria-hidden','true');Object.assign(veil.style,{position:'fixed',zIndex:TOP,display:'flex',alignItems:'center',justifyContent:'center',overflow:'hidden',cursor:'wait',background:'rgba(128, 128, 128, 0.25)'});veil.append(spinnerOf(this.#document,`${LOCAL_CLASS}-spinner`));local.veil=veil;(this.#document.body??this.#document.documentElement).append(veil);this.#follow(key,local);}
#follow(key,local){const veil=local.veil;if(!veil){return;}
if(!local.region.isConnected&&typeof key==='string'){local.region=this.#document.getElementById(key)??local.region;}
const box=local.region.getBoundingClientRect();Object.assign(veil.style,{top:`${box.top}px`,left:`${box.left}px`,width:`${box.width}px`,height:`${box.height}px`});local.frame=this.#document.defaultView?.requestAnimationFrame?.(()=>this.#follow(key,local));}}
function spinnerOf(document,name){const spinner=document.createElement('div');spinner.className=name;Object.assign(spinner.style,{width:'2rem',height:'2rem',flex:'none',boxSizing:'border-box',borderRadius:'50%',border:'0.25rem solid rgba(128, 128, 128, 0.4)',borderTopColor:'#555'});spinner.animate?.([{transform:'rotate(0)'},{transform:'rotate(360deg)'}],{duration:800,iterations:Infinity});return spinner;}
const TYPED=new Set(['text','search','url','tel','email','password','number']);function veilDrops(event,covered){const space=event.key===' '||event.key==='Spacebar';if(!space&&event.key!=='Enter'){return false;}
const target=event.target;if(target?.nodeType!==1||!covered(target)){return false;}
if(target.localName==='textarea'||target.isContentEditable){return false;}
return!(space&&target.localName==='input'&&TYPED.has((target).type));}
const FIRST_WAIT=1_000;const LONGEST_WAIT=30_000;class PushConnection{#open;#openSocket;#receive;#failed;#tell;#source=null;#socket=null;#greeted=false;#opened=false;#events=false;#socketUrl='';#refused=false;#pending=null;#sent=0;#tokens=[];#mark='';#base='';#last='';#failures=0;#timer=undefined;#leave=false;#ended=false;constructor(open,receive,openSocket,failed,tell){this.#open=open;this.#receive=receive;this.#openSocket=openSocket??null;this.#failed=failed??null;this.#tell=tell??(()=>undefined);}
update(tokens,socket='',mark='',base=''){const same=tokens.length===this.#tokens.length&&tokens.every((token,i)=>token===this.#tokens[i]);if(same&&(this.#source!==null||this.#socket!==null||this.#timer!==undefined||this.#ended)){return;}
this.close();this.#tokens=tokens;this.#mark=mark;this.#base=base;this.#socketUrl=this.#openSocket&&!this.#refused?socket:'';this.#ended=false;this.#failures=0;if(tokens.length>MAX_PUSH_TOKENS){console.error(`Bails: the page subscribes to more than ${MAX_PUSH_TOKENS} topics, so it gets no pushes`);this.#ended=true;}else if(tokens.length>0){this.#connect();}}
close(){const source=this.#source;const opened=source!==null&&this.#opened;this.#source=null;this.#opened=false;source?.close();const socket=this.#socket;const greeted=socket!==null&&this.#greeted;this.#socket=null;this.#greeted=false;this.#events=false;socket?.close();this.#fail(new Error('the socket closed'));clearTimeout(this.#timer);this.#timer=undefined;if(opened){this.#tell(Topic.PUSH_CLOSED);}
if(greeted){this.#tell(Topic.WEBSOCKET_CLOSED);}}
left(){if(!this.#leave||this.#ended||this.#tokens.length===0){return null;}
this.#leave=false;return`${this.#base}${PUSH_PATH}?${new URLSearchParams([[TOKEN_PARAM, this.#tokens[0]]])}`;}
again(){if(this.#ended&&this.#timer===undefined){this.#ended=false;this.#failures=Math.ceil(Math.log2(LONGEST_WAIT/FIRST_WAIT));this.#retry(false);}}
get socketOpen(){return this.#socket!==null&&this.#greeted;}
get events(){return this.#socket!==null&&this.#greeted&&this.#events&&this.#pending===null;}
send(url,body,signal){const socket=this.#socket;if(!socket||!this.events){return Promise.reject(new Error('the socket takes no events'));}
const re=++this.#sent;return new Promise((resolve,reject)=>{const pending={re,resolve,reject};this.#pending=pending;signal.addEventListener('abort',()=>{if(this.#pending===pending){this.#pending=null;reject(new DOMException('aborted','AbortError'));}},{once:true});try{socket.send(JSON.stringify({event:re,url,body}));}catch(error){this.#pending=null;reject(error);}});}
#connect(){const query=new URLSearchParams();for(const token of cutTokens(this.#tokens)){query.append(TOKEN_PARAM,token);}
if(this.#mark!==''){query.append(MARK_PARAM,this.#mark);}
if(this.#last!==''){query.append(LAST_PARAM,this.#last);}
if(this.#socketUrl!==''){this.#connectSocket(`${this.#socketUrl}?${query}`);return;}
const url=`${this.#base}${PUSH_PATH}?${query}`;let source;try{source=this.#open(url);}catch(error){console.error('Bails: the connection for pushes could not be opened',error);this.#retry();return;}
this.#source=source;let opened=false;source.addEventListener('open',()=>{if(this.#source===source){opened=true;this.#opened=true;this.#failures=0;this.#tell(Topic.PUSH_OPEN);}});source.addEventListener('leave',()=>{if(this.#source===source){this.#leave=true;}});source.addEventListener('message',(event)=>{if(this.#source===source){if(typeof event.lastEventId==='string'&&event.lastEventId!==''){this.#last=event.lastEventId;}
this.#message(event.data);}});source.addEventListener('error',()=>{if(this.#source===source){const first=!opened&&this.#failures===0;this.close();this.#retry(!opened);if(first){this.#failed?.(url);}}});}
#connectSocket(url){let socket;try{socket=this.#openSocket(url);}catch(error){console.error('Bails: the socket could not be opened',error);this.#fallBack();return;}
this.#socket=socket;socket.addEventListener('message',(event)=>{if(this.#socket===socket){this.#frame(event.data);}});socket.addEventListener('error',()=>{if(this.#socket===socket){this.#tell(Topic.WEBSOCKET_ERROR);}});socket.addEventListener('close',()=>{if(this.#socket===socket){this.#lost();}});}
#frame(data){let frame;try{frame=JSON.parse(String(data));}catch(error){console.error('Bails: the socket sent what is not JSON',error);return;}
if(typeof frame!=='object'||frame===null){return;}
if(!this.#greeted){if(frame.v!==PROTOCOL_VERSION){console.error('Bails: the socket is not of this version of the protocol, so the page keeps to server-sent events');this.#fallBack();return;}
this.#greeted=true;this.#failures=0;this.#events=frame.events===true;this.#leave=frame.leave===true;this.#tell(Topic.WEBSOCKET_OPEN);}else if('push'in frame){if(typeof frame.id==='string'&&frame.id!==''){this.#last=frame.id;}
this.#pushed(frame.push,true);}else if(typeof frame.re==='number'){const pending=this.#pending;if(pending?.re===frame.re){this.#pending=null;pending.resolve(frame);}}else if(frame.events===false){this.#events=false;}}
#lost(){const greeted=this.#greeted;this.close();if(greeted){this.#retry(false);}else{this.#fallBack();}}
#fallBack(){this.close();this.#refused=true;this.#socketUrl='';this.#connect();}
#fail(error){const pending=this.#pending;this.#pending=null;pending?.reject(error);}
#message(data){let push;try{push=JSON.parse(String(data));}catch(error){console.error('Bails: the server pushed what is not JSON',error);return;}
this.#pushed(push,false);}
#pushed(push,socket){if(typeof push!=='object'||push===null||(push).v!==PROTOCOL_VERSION){console.error('Bails: the server pushed what is not of this version of the protocol, so the page gets no more');this.#end();return;}
if((push).end===true){this.#end();}
this.#receive(push,socket);}
#end(){this.close();this.#ended=true;}
#retry(failed=true){const wait=Math.min(LONGEST_WAIT,FIRST_WAIT*2**this.#failures);if(failed){this.#failures++;}
const delay=wait/2+Math.random()*(wait/2);this.#timer=setTimeout(()=>{this.#timer=undefined;this.#connect();},delay);}}
function cutTokens(tokens){const pages=new Map();for(const token of tokens){const[start,end]=[token.indexOf('~'),token.lastIndexOf('~')];const page=token.slice(start,end);const same=pages.get(page);if(same){same.push(token.slice(0,start)+token.slice(end));}else{pages.set(page,[token]);}}
return[...pages.values()].flat();}
const SELECTOR_ATTRIBUTE='data-bails-selects';const GROUP_ATTRIBUTE='data-bails-check-group';const GROUP_NAME_ATTRIBUTE='data-bails-check-name';class Selectors{#document;#edited;constructor(document,edited){this.#document=document;this.#edited=edited;}
start(){const change=(event)=>this.#changed(event);const reset=()=>void setTimeout(()=>this.sync(),0);const document=this.#document;document.addEventListener('input',change,true);document.addEventListener('change',change,true);document.addEventListener('reset',reset);return()=>{document.removeEventListener('input',change,true);document.removeEventListener('change',change,true);document.removeEventListener('reset',reset);};}
sync(){const selectors=this.#document.querySelectorAll(`input[${SELECTOR_ATTRIBUTE}]`);if(selectors.length===0){return;}
for(const selector of selectors){const boxes=this.#boxesOf(selector);const checked=boxes.filter((box)=>box.checked).length;selector.disabled=boxes.length===0;selector.checked=boxes.length>0&&checked===boxes.length;selector.indeterminate=checked>0&&checked<boxes.length;}}
#boxesOf(selector){const path=selector.getAttribute(SELECTOR_ATTRIBUTE);const group=Array.from(this.#document.querySelectorAll(`[${GROUP_ATTRIBUTE}]`)).find((element)=>element.getAttribute(GROUP_ATTRIBUTE)===path);const name=group?.getAttribute(GROUP_NAME_ATTRIBUTE);return Array.from(group?.querySelectorAll('input[type="checkbox"]')??[]).filter((box)=>box.name===name&&!box.matches(':disabled'));}
#changed(event){const target=event.target;if(!target.matches?.(`input[${SELECTOR_ATTRIBUTE}]`)){this.sync();return;}
event.stopImmediatePropagation();if(event.type!=='change'){return;}
const selector=target;const changed=this.#boxesOf(selector).filter((box)=>box.checked!==selector.checked);for(const box of changed){box.checked=selector.checked;this.#edited(box);}
for(const type of changed.length>0?['input','change']:[]){changed[0].dispatchEvent(new Event(type,{bubbles:true}));}
this.sync();}}
const COOKIE_POLL=100;const COOKIE_WAIT=65_000;const FRAME_LINGER=1_000;const DEFAULT_FILE_NAME='download';function isDownloadUrl(url,base=''){return typeof url==='string'&&base!==null&&url.startsWith(`${base}${DOWNLOAD_PATH}?`);}
async function fetchDownload(environment,download,signal){const url=download.url;const base=basePathOf(environment.window.document);if(base===null){throw new Error(`the page's ${BASE_META} is not a base path, so no download is fetched`);}
if(!isDownloadUrl(url,base)){throw new Error(`the download's URL, ${JSON.stringify(url)}, is not under ${base}${DOWNLOAD_PATH}`);}
const mode=download.mode??'blob';if(mode==='blob'){return fetchBlob(environment,url,signal);}
const key=download.key;if(typeof key!=='string'||!/^[0-9a-f]{16}$/.test(key)){throw new Error(`the download in mode ${String(mode)} has no key for its cookie`);}
const document=environment.window.document;switch(mode){case'frame':{const frame=document.createElement('iframe');frame.hidden=true;frame.style.display='none';frame.tabIndex=-1;frame.setAttribute('aria-hidden','true');frame.src=url;document.body.append(frame);let outcome;try{outcome=await cookieOutcome(document,key,signal);return outcome;}finally{if(outcome?.ok){setTimeout(()=>frame.remove(),FRAME_LINGER);}else{frame.remove();}}}
case'new-window':{const opened=environment.open?environment.open(url):openWindow(environment.window,url);if(!opened){return{ok:false,status:0,text:'the browser opened no window'};}
const outcome=await cookieOutcome(document,key,signal);if(!outcome.ok){opened.close();}
return outcome;}
case'same-window':environment.assign(url);return cookieOutcome(document,key,signal);default:throw new Error(`no download goes in mode ${String(mode)}`);}}
async function fetchBlob(environment,url,signal){const response=await environment.fetch(url,{credentials:'same-origin',redirect:'error',signal});if(response.status<200||response.status>299){return{ok:false,status:response.status,text:failureText(await response.text())};}
const blob=await response.blob();signal.throwIfAborted();const name=fileNameOf(response.headers.get('Content-Disposition'));if(environment.save){environment.save(blob,name);}else{saveBlob(environment.window,blob,name);}
return{ok:true,status:response.status,text:''};}
function saveBlob(window,blob,name){const url=window.URL.createObjectURL(blob);const link=window.document.createElement('a');link.href=url;link.download=name;link.rel='noopener';link.hidden=true;window.document.body.append(link);try{link.click();}finally{link.remove();window.setTimeout(()=>window.URL.revokeObjectURL(url),0);}}
function openWindow(window,url){const opened=window.open('about:blank','_blank');if(!opened){return null;}
opened.opener=null;opened.location.href=url;return opened;}
async function cookieOutcome(document,key,signal){signal.throwIfAborted();const waiting=new AbortController();const giveUp=()=>waiting.abort();signal.addEventListener('abort',giveUp,{once:true});const timer=setTimeout(giveUp,COOKIE_WAIT);try{return outcomeOf(await cookieOf(document,key,waiting.signal));}catch(error){if(signal.aborted){throw error;}
return{ok:false,status:0,text:'no answer came in time'};}finally{clearTimeout(timer);signal.removeEventListener('abort',giveUp);}}
function cookieOf(document,key,signal){return new Promise((resolve,reject)=>{const stop=()=>{clearInterval(timer);signal.removeEventListener('abort',aborted);};const aborted=()=>{stop();reject(signal.reason??new DOMException('aborted','AbortError'));};const timer=setInterval(()=>{const value=takeCookie(document,DOWNLOAD_COOKIE_PREFIX+key);if(value!==null){stop();resolve(value);}},COOKIE_POLL);if(signal.aborted){aborted();}else{signal.addEventListener('abort',aborted,{once:true});}});}
function takeCookie(document,name){for(const pair of document.cookie.split(';')){const at=pair.indexOf('=');if(at>0&&pair.slice(0,at).trim()===name){const secure=document.location?.protocol==='https:'?'; Secure':'';document.cookie=`${name}=; Path=/; Max-Age=0; SameSite=Strict${secure}`;return pair.slice(at+1).trim();}}
return null;}
function outcomeOf(value){const at=value.indexOf(':');const code=at<0?value:value.slice(0,at);const status=/^[0-9]{1,3}$/.test(code)?Number(code):0;if(at<0&&status>=200&&status<=299){return{ok:true,status,text:''};}
let text=at<0?'':value.slice(at+1);try{text=decodeURIComponent(text);}catch{}
return{ok:false,status,text:failureText(text)};}
function failureText(text){let kept='';let bytes=0;for(const c of text){const point=c.codePointAt(0)??0;if(point<0x20||(point>=0x7f&&point<=0x9f)){continue;}
const size=point<0x80?1:point<0x800?2:point<0x10000?3:4;if(bytes+size>FAILURE_TEXT_LIMIT){break;}
bytes+=size;kept+=c;}
return kept.trim();}
function fileNameOf(disposition){const params=new Map();for(const param of(disposition??'').split(';').slice(1)){const at=param.indexOf('=');if(at>0){params.set(param.slice(0,at).trim().toLowerCase(),param.slice(at+1).trim());}}
let name='';const encoded=params.get('filename*');if(encoded&&encoded.toLowerCase().startsWith("utf-8''")){try{name=decodeURIComponent(encoded.slice("utf-8''".length));}catch{name='';}}
if(name===''){name=(params.get('filename')??'').replace(/^"|"$/g,'');}
name=name.replace(/[\u0000-\u001f\u007f]/g,'').replace(/[/\\]/g,'_').replace(/^[.\s]+|[.\s]+$/g,'');return name===''?DEFAULT_FILE_NAME:name;}
const TAB_KEY='bails-tab';const TABS_CHANNEL='bails-tabs';const TABS_KEY='bails-tabs';const TAB_CHECK_WAIT=150;const TAB_PAGES=64;const ID=/^[A-Za-z0-9_-]{1,64}$/;class TabGuard{#environment;#page;#fresh;#verdict;#doc;#line=null;#timer=null;#checking=false;#said=null;constructor(environment,page,fresh,verdict){this.#environment=environment;this.#page=page;this.#fresh=fresh;this.#verdict=verdict;this.#doc=environment.random();}
start(){this.#enter();this.#line=this.#environment.open((data)=>this.#receive(data));if(this.#fresh){this.#claim();this.#say('own');}else{this.#wait();}
this.#post({t:'hello',page:this.#page});}
pause(){this.#stopTimer();this.#checking=false;this.#line?.close();this.#line=null;}
resume(){if(this.#said==='duplicate'){return;}
this.#said=null;this.#fresh=false;this.#enter();this.#line?.close();this.#line=this.#environment.open((data)=>this.#receive(data));this.#wait();this.#post({t:'hello',page:this.#page});}
#wait(){this.#stopTimer();this.#checking=true;this.#timer=setTimeout(()=>{this.#timer=null;this.#checking=false;if(this.#said===null){this.#claim();this.#say('own');}},TAB_CHECK_WAIT);}
stop(){this.pause();this.#said='duplicate';}
#receive(data){if(!isMessage(data)||data.doc===this.#doc){return;}
if(data.t==='hello'){this.#answer(data);}else if(data.to===this.#doc){this.#answered(data);}}
#answer(hello){const record=this.#read();if(record.doc!==this.#doc){return;}
const sameTab=hello.tab===record.id;const owned=hello.page!==undefined&&record.pages.includes(hello.page);const samePage=this.#checking&&hello.page===this.#page;if(!sameTab&&!owned&&!samePage){return;}
if(this.#checking&&(sameTab||samePage)&&!older(this.#environment.born,this.#doc,hello)){this.#lost(sameTab,hello.page===this.#page);return;}
this.#post(owned||samePage?{t:'here',to:hello.doc,page:hello.page}:{t:'here',to:hello.doc});}
#answered(here){this.#lost(here.tab===this.#read().id,here.page===this.#page);}
#lost(sameTab,samePage){const record=this.#read();if(sameTab){this.#write({id:this.#environment.random(),pages:this.#fresh?[this.#page]:[],doc:this.#doc});}
if(this.#fresh||!samePage){return;}
if(!sameTab){this.#write({...record,pages:record.pages.filter((page)=>page!==this.#page)});}
this.#stopTimer();this.#checking=false;this.#say('duplicate');}
#claim(){const record=this.#read();const pages=record.pages.filter((page)=>page!==this.#page);pages.push(this.#page);this.#write({...record,pages:pages.slice(-TAB_PAGES)});}
#enter(){this.#write({...this.#read(),doc:this.#doc});}
#say(verdict){if(this.#said===verdict||this.#said==='duplicate'){return;}
this.#said=verdict;this.#verdict(verdict);}
#post(message){try{this.#line?.post({v:1,tab:this.#read().id,doc:this.#doc,born:this.#environment.born,...message});}catch(error){console.error('Bails: the other tabs could not be told',error);}}
#read(){return readRecord(this.#environment);}
#write(record){writeRecord(this.#environment,record);}
#stopTimer(){if(this.#timer!==null){clearTimeout(this.#timer);this.#timer=null;}}}
function tabId(environment){return readRecord(environment).id;}
function readRecord(environment){let record=null;try{record=parseRecord(environment.storage.getItem(TAB_KEY));}catch{}
if(!record){record={id:environment.random(),pages:[]};writeRecord(environment,record);}
return record;}
function writeRecord(environment,record){try{environment.storage.setItem(TAB_KEY,JSON.stringify(record));}catch(error){console.error('Bails: the tab could not keep its pages',error);}}
function older(born,doc,message){return born<message.born||(born===message.born&&doc<message.doc);}
function isMessage(data){if(typeof data!=='object'||data===null){return false;}
const message=data;return(message.v===1&&(message.t==='hello'||message.t==='here')&&typeof message.tab==='string'&&ID.test(message.tab)&&typeof message.doc==='string'&&ID.test(message.doc)&&typeof message.born==='number'&&Number.isFinite(message.born)&&(message.page===undefined||(typeof message.page==='string'&&ID.test(message.page)))&&(message.to===undefined||(typeof message.to==='string'&&ID.test(message.to))));}
function parseRecord(text){if(text===null){return null;}
const value=JSON.parse(text);if(typeof value!=='object'||value===null||typeof value.id!=='string'||!ID.test(value.id)||!Array.isArray(value.pages)){return null;}
return{id:value.id,pages:value.pages.filter((page)=>typeof page==='string'&&ID.test(page)).slice(-TAB_PAGES),doc:typeof value.doc==='string'&&ID.test(value.doc)?value.doc:undefined};}
function randomId(crypto){const bytes=crypto.getRandomValues(new Uint8Array(16));let binary='';for(const byte of bytes){binary+=String.fromCharCode(byte);}
return btoa(binary).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');}
function openLine(window,receive){if(typeof window.BroadcastChannel==='function'){const channel=new window.BroadcastChannel(`${TABS_CHANNEL} ${window.location.origin}`);channel.onmessage=(event)=>receive(event.data);return{post:(message)=>channel.postMessage(message),close:()=>channel.close()};}
let local;try{local=window.localStorage;}catch{return null;}
const heard=(event)=>{if(event.storageArea!==local||event.key!==TABS_KEY||event.newValue===null){return;}
try{receive(JSON.parse(event.newValue));}catch{}};window.addEventListener('storage',heard);return{post:(message)=>{local.setItem(TABS_KEY,JSON.stringify({...message,n:randomId(window.crypto)}));local.removeItem(TABS_KEY);},close:()=>window.removeEventListener('storage',heard)};}
function tabEnvironment(window,open){try{if(window.parent!==window){return null;}
const storage=window.sessionStorage;if(!storage){return null;}
return{storage,open:open??((receive)=>openLine(window,receive)),born:window.performance.timeOrigin,random:()=>randomId(window.crypto)};}catch{return null;}}
const WARNING_CLASS='bails-session-warning';const COUNT_CLASS='bails-session-count';const KEEP_CLASS='bails-session-keep';const WARNING_TOP='2147483647';const MAX_WARNING_TEXT=500;function readWarning(content){if(content===null||content===''){return null;}
let told;try{told=JSON.parse(content);}catch{return null;}
if(told===null||typeof told!=='object'){return null;}
const{seconds,title,message,keep}=told;if(typeof seconds!=='number'||!Number.isInteger(seconds)||seconds<1){return null;}
const text=(value)=>(typeof value==='string'?value.slice(0,MAX_WARNING_TEXT):'');return{seconds,title:text(title),message:text(message),keep:text(keep)};}
function warningClock(seconds){const left=Math.max(0,Math.floor(seconds));return`${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;}
class SessionWarning{#document;#dialog=null;#count=null;#status=null;#button=null;#timer=null;#focused=null;#end=0;#told=-1;constructor(document){this.#document=document;}
get shown(){return this.#dialog!==null;}
show(texts,seconds,keep){if(this.#dialog!==null){this.#start(seconds);return;}
const document=this.#document;const dialog=document.createElement('dialog');dialog.className=WARNING_CLASS;dialog.setAttribute('role','alertdialog');dialog.setAttribute('aria-modal','true');const id=`${WARNING_CLASS}-${Math.random().toString(36).slice(2)}`;const title=document.createElement('h2');title.id=`${id}-title`;title.textContent=texts.title;const message=document.createElement('p');message.id=`${id}-message`;message.textContent=texts.message;dialog.setAttribute('aria-labelledby',title.id);dialog.setAttribute('aria-describedby',message.id);const count=document.createElement('p');count.className=COUNT_CLASS;count.setAttribute('role','timer');count.setAttribute('aria-hidden','true');const status=document.createElement('p');status.setAttribute('role','status');status.setAttribute('aria-live','polite');hideFromEye(status);const button=document.createElement('button');button.type='button';button.className=KEEP_CLASS;button.textContent=texts.keep;button.addEventListener('click',()=>{button.disabled=true;keep();});dialog.append(title,message,count,status,button);dialog.addEventListener('cancel',(event)=>event.preventDefault());dialog.addEventListener('keydown',(event)=>{if(event.key==='Tab'){event.preventDefault();button.focus();}});lookOfWarning(dialog,count,button);this.#focused=document.activeElement;document.body.append(dialog);if(typeof dialog.showModal==='function'){try{dialog.showModal();}catch{dialog.setAttribute('open','');}}else{dialog.setAttribute('open','');}
this.#dialog=dialog;this.#count=count;this.#status=status;this.#button=button;button.focus();this.#start(seconds);}
failed(){if(this.#button!==null){this.#button.disabled=false;this.#button.focus();}}
hide(){if(this.#timer!==null){clearInterval(this.#timer);this.#timer=null;}
const dialog=this.#dialog;if(dialog===null){return;}
this.#dialog=null;this.#count=null;this.#status=null;this.#button=null;this.#told=-1;if(typeof dialog.close==='function'&&dialog.open){try{dialog.close();}catch{}}
dialog.remove();const focused=this.#focused;this.#focused=null;if(focused instanceof HTMLElement&&focused.isConnected){focused.focus();}}
#start(seconds){this.#end=Date.now()+seconds*1_000;this.#tick();if(this.#timer===null){this.#timer=setInterval(()=>this.#tick(),1_000);}}
#tick(){const left=Math.max(0,Math.ceil((this.#end-Date.now())/1_000));if(this.#count!==null){this.#count.textContent=warningClock(left);}
const tell=this.#told<0||(left%30===0&&left!==this.#told)||(left===10&&this.#told!==10);if(tell&&this.#status!==null){this.#status.textContent=warningClock(left);this.#told=left;}
if(left===0&&this.#timer!==null){clearInterval(this.#timer);this.#timer=null;}}}
function lookOfWarning(dialog,count,button){const style=dialog.style;style.setProperty('color-scheme','light dark');style.setProperty('background','Canvas');style.setProperty('color','CanvasText');style.setProperty('border','1px solid GrayText');style.setProperty('border-radius','8px');style.setProperty('padding','1.5em');style.setProperty('max-width','28em');style.setProperty('font','16px/1.4 system-ui, sans-serif');style.setProperty('z-index',WARNING_TOP);style.setProperty('box-shadow','0 8px 32px rgba(0, 0, 0, 0.35)');count.style.setProperty('font-size','2em');count.style.setProperty('font-variant-numeric','tabular-nums');count.style.setProperty('margin','0.5em 0');button.style.setProperty('font','inherit');button.style.setProperty('padding','0.5em 1.2em');button.style.setProperty('cursor','pointer');}
function hideFromEye(element){const style=element.style;style.setProperty('position','absolute');style.setProperty('width','1px');style.setProperty('height','1px');style.setProperty('overflow','hidden');style.setProperty('clip','rect(0 0 0 0)');style.setProperty('white-space','nowrap');style.setProperty('margin','-1px');}
const EXPIRY_MARGIN=2_000;const RETRY_WAIT=60_000;const LONGEST_TIMER=2_147_483_647;class SessionWatch{#window;#ask;#go;#warning;#timer=null;#asking=null;#url='';#texts=null;#holds=0;constructor(window,ask,go){this.#window=window;this.#ask=ask;this.#go=go;this.#warning=new SessionWarning(window.document);}
arm(url,seconds,texts=null){this.stop();this.#url=url;this.#texts=texts;this.#wait(seconds);}
stop(){this.#clear();this.#warning.hide();}
hold(){this.#holds++;if(this.#warning.shown){void this.#keep();}
let held=true;return()=>{if(held){held=false;this.#holds--;}};}
get held(){return this.#holds>0;}
#clear(){if(this.#timer!==null){clearTimeout(this.#timer);this.#timer=null;}
this.#asking?.abort();this.#asking=null;}
#wait(seconds){const texts=this.#texts;if(texts===null){this.#after(seconds*1_000+EXPIRY_MARGIN,()=>this.#check());return;}
if(seconds>texts.seconds){this.#warning.hide();this.#after((seconds-texts.seconds)*1_000,()=>this.#check());return;}
if(this.#holds>0){void this.#keep();return;}
this.#warning.show(texts,seconds,()=>void this.#keep());this.#after(seconds*1_000+EXPIRY_MARGIN,()=>this.#check());}
#after(wait,then){this.#timer=setTimeout(()=>{this.#timer=null;then();},Math.min(wait,LONGEST_TIMER));}
async#check(keep=false){this.#clear();const asking=new AbortController();this.#asking=asking;let answer;let refused=false;try{const init={credentials:'same-origin',cache:'no-store',signal:asking.signal};if(keep){init.method='POST';}
const response=await this.#ask(this.#url,init);refused=response.status===403||response.status===404;answer=response.ok?await response.json():null;}catch{answer=null;}
if(this.#asking!==asking){return;}
this.#asking=null;if(refused){this.#warning.hide();return;}
const told=answer!==null&&typeof answer==='object'?(answer):{};if(typeof told.redirect==='string'){const target=ownPage(this.#window,told.redirect);if(target===null){console.error(`Bails: the session ended, but "${told.redirect}" is not a page of the site, so the page stays`);}else{this.#warning.hide();this.#go(target);}
return;}
if(typeof told.left==='number'&&Number.isInteger(told.left)&&told.left>=0){this.#wait(told.left);return;}
if(keep){this.#warning.failed();}
this.#after(RETRY_WAIT,()=>this.#check(keep&&this.#holds>0));}
#keep(){return this.#check(true);}}
function ownPage(window,url){if(!url.startsWith('/')||url.startsWith('//')||url.startsWith('/\\')){return null;}
try{const target=new URL(url,window.location.href);return target.origin===window.location.origin?url:null;}catch{return null;}}
const LAZY_ATTRIBUTE='data-bails-lazy';const LAZY_FAILURE_ATTRIBUTE='data-bails-lazy-failure';const LAZY_RETRY_ATTRIBUTE='data-bails-lazy-retry';const LAZY_SPINNER_ATTRIBUTE='data-bails-lazy-spinner';const LAZY_DELAY_ATTRIBUTE='data-bails-lazy-delay';const LAZY_WAIT_ATTRIBUTE='data-bails-lazy-wait';const LAZY_READY_RESOURCE='bails-lazy-ready';const LAZY_READY_FIELD='bails-lazy';const LAZY_READY_PANELS=100;const LAZY_READY_URL=4_000;const SHORTEST_LAZY_WAIT=100;const CONTENT_LOADED_EVENT='content-loaded';const LAZY_FIELD='bails-lazy';const LAZY_VEIL_DELAY=300;const LAZY_TRIES=3;class LazyPanels{#host;#loads=new Map();#waiting=new Set();#since=0;#timer;#asking=null;#stops=0;constructor(host){this.#host=host;}
scan(){for(const[element,load]of this.#loads){if(!element.isConnected||(element instanceof element.ownerDocument.defaultView.HTMLElement&&!element.dataset.bailsLazyStyled)){load.controller.abort();this.#loads.delete(element);}}
for(const element of this.#host.document.querySelectorAll(`[${LAZY_ATTRIBUTE}]`)){if(this.#loads.has(element)){continue;}
if(waitOf(element)===null){this.#waiting.delete(element);this.#start(element);continue;}
if(this.#waiting.size===0){this.#since=Date.now();}
this.#waiting.add(element);styleLazy(element);}
for(const element of this.#waiting){if(!element.isConnected||!element.hasAttribute(LAZY_ATTRIBUTE)){this.#waiting.delete(element);}}
this.arm();}
arm(){clearTimeout(this.#timer);this.#timer=undefined;if(this.#waiting.size===0){this.#asking?.abort();this.#asking=null;return;}
if(this.#asking!==null||this.#host.document.hidden){return;}
const interval=Math.min(...[...this.#waiting].map((element)=>waitOf(element)??SHORTEST_LAZY_WAIT));this.#timer=setTimeout(()=>void this.#ask(),Math.max(0,this.#since+interval-Date.now()));}
stop(){this.#stops+=1;for(const load of this.#loads.values()){load.controller.abort();}
this.#loads.clear();this.#waiting.clear();this.arm();}
loading(element){return this.#loads.has(element);}
async#ask(){this.#timer=undefined;const host=this.#host;const[url,asked]=this.#question();if(url===null){this.arm();return;}
const asking=new AbortController();this.#asking=asking;const timeout=host.timeout();const timer=timeout>0?setTimeout(()=>asking.abort(),timeout):undefined;let ready;let failure;try{const response=await host.fetch(url,{method:'GET',headers:{[AJAX_HEADER]:'1',Accept:'application/json'},credentials:'same-origin',signal:asking.signal});if(response.status!==200||!(response.headers.get('Content-Type')??'').startsWith('application/json')){throw new Error(`the answer is ${response.status}, not JSON`);}
ready=((await response.json()))?.ready;if(!Array.isArray(ready)){throw new Error('the answer names no panels');}}catch(error){failure=error;}
clearTimeout(timer);if(this.#asking!==asking){return;}
this.#asking=null;this.#since=Date.now();if(failure!==undefined){console.error('Bails: the page could not ask whether its lazy panels are ready',failure);}
for(const[element,path]of asked){if(!this.#waiting.has(element)||!element.isConnected||waitOf(element)===null){continue;}
if(failure!==undefined){this.#refuse(element);}else if((ready).includes(path)){this.#waiting.delete(element);this.#start(element);}}
this.arm();}
#question(){const host=this.#host;const asked=new Map();let question=null;for(const element of[...this.#waiting]){const own=contentUrl(host.document,element.getAttribute(LAZY_ATTRIBUTE)??'',host.state());const url=own===null?null:new URL(own);const resource=url?.searchParams.get(RESOURCE_PARAM)??'';const path=resource.slice(0,Math.max(0,resource.lastIndexOf('.')));if(url===null||resource===''){console.error('Bails: a lazy panel names no URL of the page for its content');this.#refuse(element);continue;}
if(question===null){question=url;question.searchParams.set(RESOURCE_PARAM,`${path}.${LAZY_READY_RESOURCE}`);}else{if(asked.size===LAZY_READY_PANELS||question.href.length>LAZY_READY_URL){break;}
question.searchParams.append(LAZY_READY_FIELD,path);}
asked.set(element,path);}
for(const element of asked.keys()){this.#waiting.delete(element);this.#waiting.add(element);}
return[question?.href??null,asked];}
#refuse(element){this.#waiting.delete(element);const load={controller:new AbortController(),content:null};this.#loads.set(element,load);this.#fail(element,load);}
#start(element){const load={controller:new AbortController(),content:null};this.#loads.set(element,load);styleLazy(element);void this.#load(element,load,0);}
async#load(element,load,tries){const host=this.#host;const signal=load.controller.signal;const state=host.state();const url=contentUrl(host.document,element.getAttribute(LAZY_ATTRIBUTE)??'',state);if(url===null){console.error('Bails: a lazy panel names no URL of the page for its content');this.#fail(element,load);return;}
const since=host.edits();const timeout=host.timeout();const timer=timeout>0?setTimeout(()=>load.controller.abort(),timeout):undefined;let answer;try{const response=await host.fetch(url,{method:'GET',headers:{[AJAX_HEADER]:'1',Accept:'application/json'},credentials:'same-origin',signal});if(response.status!==200||!(response.headers.get('Content-Type')??'').startsWith('application/json')){throw new Error(`the answer is ${response.status}, not JSON`);}
answer=(await response.json());}catch(error){clearTimeout(timer);if(this.#loads.get(element)===load&&element.isConnected){console.error('Bails: a lazy panel could not load its content',error);this.#fail(element,load);}
return;}
clearTimeout(timer);if(this.#loads.get(element)!==load||!element.isConnected){return;}
if(host.state()!==state&&tries+1<LAZY_TRIES){await this.#load(element,load,tries+1);return;}
const id=element.id;const stops=this.#stops;try{await host.apply(answer,since,signal);}finally{if(this.#loads.get(element)===load){this.#loads.delete(element);}}
if(this.#stops!==stops){return;}
this.scan();const shown=id===''?null:host.document.getElementById(id);if(shown&&!shown.hasAttribute(LAZY_ATTRIBUTE)){host.loaded(shown);}}
#fail(element,load){const document=this.#host.document;load.content=[...element.childNodes];element.replaceChildren(...load.content.filter((node)=>node instanceof Element&&node.matches(`input[name="${LAZY_FIELD}"]`)));element.setAttribute('aria-busy','false');const message=document.createElement('span');message.className='bails-lazy-failure';message.setAttribute('role','alert');message.textContent=element.getAttribute(LAZY_FAILURE_ATTRIBUTE)||'The content could not be loaded.';const retry=document.createElement('button');retry.type='button';retry.className='bails-lazy-retry';retry.textContent=element.getAttribute(LAZY_RETRY_ATTRIBUTE)||'Try again';Object.assign(retry.style,{marginInlineStart:'0.5em'});retry.addEventListener('click',()=>{if(this.#loads.get(element)!==load){return;}
element.replaceChildren(...(load.content??[]));element.setAttribute('aria-busy','true');this.#loads.delete(element);this.#start(element);});element.append(message,retry);}}
function contentUrl(document,url,state){if(url===''){return null;}
let parsed;try{parsed=new URL(url,document.baseURI);}catch{return null;}
if(parsed.origin!==document.location?.origin){return null;}
if(state!==''){parsed.searchParams.set(STATE_PARAM,state.split('~')[0]);}
return parsed.href;}
function waitOf(element){const value=element.getAttribute(LAZY_WAIT_ATTRIBUTE);return value!==null&&/^\d{1,10}$/.test(value)
?Math.min(Math.max(Number(value),SHORTEST_LAZY_WAIT),2_147_483_647)
:null;}
function delayOf(element){const value=element.getAttribute(LAZY_DELAY_ATTRIBUTE);return value!==null&&/^\d{1,6}$/.test(value)?Number(value):LAZY_VEIL_DELAY;}
function styleLazy(element){if(!(element instanceof element.ownerDocument.defaultView.HTMLElement)||element.dataset.bailsLazyStyled){return;}
element.dataset.bailsLazyStyled='1';const window=element.ownerDocument.defaultView;if(window.getComputedStyle?.(element).position==='static'){element.style.position='relative';}
Object.assign(element.style,{minHeight:'3rem'});const still=window.matchMedia?.('(prefers-reduced-motion: reduce)').matches??false;const veil=element.querySelector(':scope > .bails-lazy-veil');if(veil){Object.assign(veil.style,{position:'absolute',inset:'0',display:'flex',alignItems:'center',justifyContent:'center',background:'rgba(128, 128, 128, 0.15)',cursor:'wait',zIndex:'1'});const delay=delayOf(element);if(delay>0){veil.style.visibility='hidden';window.setTimeout(()=>{veil.style.visibility='';},delay);}}
const status=element.querySelector(':scope > .bails-lazy-status');if(status){Object.assign(status.style,{position:'absolute',width:'1px',height:'1px',overflow:'hidden',clipPath:'inset(50%)',whiteSpace:'nowrap'});}
const spinner=veil?.querySelector('.bails-lazy-spinner');if(!spinner){return;}
switch(element.getAttribute(LAZY_SPINNER_ATTRIBUTE)){case'dots':Object.assign(spinner.style,{display:'flex',gap:'0.4rem'});[...spinner.children].forEach((dot,index)=>{Object.assign((dot).style,{width:'0.6rem',height:'0.6rem',borderRadius:'50%',background:'#555'});if(!still){dot.animate?.([{opacity:1},{opacity:0.2},{opacity:1}],{duration:900,delay:index*150,iterations:Infinity});}});break;case'bar':Object.assign(spinner.style,{width:'6rem',height:'0.3rem',borderRadius:'0.15rem',background:'#555',transformOrigin:'left'});if(!still){spinner.animate?.([{transform:'scaleX(0.1)'},{transform:'scaleX(1)'},{transform:'scaleX(0.1)'}],{duration:1200,iterations:Infinity});}
break;default:Object.assign(spinner.style,{width:'2rem',height:'2rem',boxSizing:'border-box',borderRadius:'50%',border:'0.25rem solid rgba(128, 128, 128, 0.4)',borderTopColor:'#555'});if(!still){spinner.animate?.([{transform:'rotate(0)'},{transform:'rotate(360deg)'}],{duration:800,iterations:Infinity});}}}
const TRIES=[0,250,1_000,3_000];const KEPT=['type','media','crossorigin','data-bails-head'];class LostScripts{#document;#nonce;#tries=new Set();#waiting=new Map();constructor(document,nonce){this.#document=document;this.#nonce=nonce;}
start(signal){const failed=(event)=>{const script=event.target;if(script instanceof Element&&this.#lost(script)){const tries=this.#again(script,signal);this.#waiting.set(script,tries);void tries.then(()=>this.#waiting.delete(script));}};this.#document.addEventListener('error',failed,{capture:true,signal});}
again(script){return this.#waiting.get(script);}
settled(){return this.#waiting.size>0?Promise.all(this.#waiting.values()).then(()=>undefined):null;}
#lost(element){if(!element.matches('script[src][data-bails-head]')||this.#tries.has(element)||this.#waiting.has(element)){return false;}
const script=element;const url=parsedUrl(script.src);if(url===null||url.origin!==this.#document.defaultView?.location.origin||(script.nonce??'')!==this.#nonce){return false;}
url.hash='';const entries=this.#document.defaultView.performance?.getEntriesByName?.(url.href,'resource')??[];return((entries.at(-1))?.responseStatus??0)<400;}
async#again(lost,signal){const integrity=lost.getAttribute('integrity')??mappedIntegrity(this.#document,lost.src);let last=lost;for(const[tried,wait]of TRIES.entries()){if(wait>0){await new Promise((resolve)=>setTimeout(resolve,wait));}
if(signal.aborted||!last.isConnected){return;}
const next=this.#document.createElement('script');for(const name of KEPT){const value=lost.getAttribute(name);if(value!==null){next.setAttribute(name,value);}}
if(integrity!==''){next.setAttribute('integrity',integrity);}
if(this.#nonce!==''){next.nonce=this.#nonce;}
const url=new URL(lost.src);if(tried>0){url.hash=`bails-${tried}`;}
next.async=false;next.src=trustedScriptUrl(this.#document,url.href);this.#tries.add(next);const loaded=new Promise((resolve)=>{next.addEventListener('load',()=>resolve(true),{once:true,signal});next.addEventListener('error',()=>resolve(false),{once:true,signal});signal.addEventListener('abort',()=>resolve(false),{once:true});});last.replaceWith(next);const found=await loaded;this.#tries.delete(next);if(found){return;}
last=next;}
if(!signal.aborted){console.error(`Bails: ${lost.getAttribute('src')} did not load`);}}}
function parsedUrl(url){try{return new URL(url);}catch{return null;}}
function mappedIntegrity(document,url){try{const map=JSON.parse(document.querySelector('script[type=importmap]')?.textContent??'{}');for(const[key,value]of Object.entries(map.integrity??{})){if(typeof value==='string'&&new URL(key,document.baseURI).href===url){return value;}}}catch{}
return'';}
const FOCUSABLE='a[href], button, input, select, textarea, summary, [tabindex], [contenteditable]';function removeElements(document,ids,removing,refocus){const leaving=[];for(const id of ids){const element=typeof id==='string'&&id!==''?document.getElementById(id):null;if(element&&element!==document.body&&element!==document.documentElement&&!leaving.includes(element)){leaving.push(element);}}
const focused=document.activeElement;const holders=leaving.filter((element)=>element.contains(focused));const outermost=holders.find((element)=>holders.every((other)=>element.contains(other)));const around=outermost&&refocus?aroundOf(outermost):null;for(const element of leaving){if(element.isConnected){removing(element);element.remove();}}
if(around&&(document.activeElement===null||document.activeElement===document.body)){focusAround(document,around);}}
function aroundOf(element){const siblings=[];for(let next=element.nextElementSibling;next;next=next.nextElementSibling){siblings.push(next);}
for(let previous=element.previousElementSibling;previous;previous=previous.previousElementSibling){siblings.push(previous);}
return{siblings,parent:element.parentElement};}
function focusAround(document,around){for(const sibling of around.siblings){if(sibling.isConnected&&[sibling,...sibling.querySelectorAll(FOCUSABLE)].some((element)=>focuses(document,element))){return;}}
for(let parent=around.parent;parent?.isConnected&&parent!==document.body;parent=parent.parentElement){if(focuses(document,parent)){return;}}
const parent=around.parent;if(parent?.isConnected&&parent!==document.body){parent.setAttribute('tabindex','-1');focuses(document,parent);}}
function focuses(document,element){if(!element.matches(FOCUSABLE)){return false;}
(element).focus({preventScroll:true});return document.activeElement===element;}
const REFUSED_KEY='bails-push-refused';const REFUSED_WAIT=60_000;const EVENTS=['click','dblclick','change','input','submit','reset','keydown','keyup','focusin','focusout','mousedown','mouseup','mouseover','mouseout','contextmenu','copy','cut','paste'];const TARGET_EVENTS=['focus','blur','mouseenter','mouseleave'];const PASSIVE_EVENTS=['wheel','mousewheel','touchstart','touchmove'];const KEY_EVENTS=['keydown','keypress','keyup'];const LINK_EVENTS=['pointerdown','focusin','click'];function keyFields(event){const{key,ctrlKey,shiftKey,altKey,metaKey}=event;if(!KEY_EVENTS.includes(event.type)||typeof key!=='string'){return[];}
const held=Object.entries({ctrl:ctrlKey,shift:shiftKey,alt:altKey,meta:metaKey});const names=held.filter(([,down])=>down).map(([name])=>name);return[{name:KEY_FIELD,value:key},{name:MODIFIERS_FIELD,value:names.join(' ')}];}
const MOMENTS=Object.freeze({init:Topic.AJAX_CALL_INIT,queued:Topic.AJAX_CALL_QUEUED,dropped:Topic.AJAX_CALL_DROPPED,before:Topic.AJAX_CALL_BEFORE,precondition:Topic.AJAX_CALL_PRECONDITION,beforeSend:Topic.AJAX_CALL_BEFORE_SEND,after:Topic.AJAX_CALL_AFTER,progress:Topic.AJAX_CALL_PROGRESS,success:Topic.AJAX_CALL_SUCCESS,failure:Topic.AJAX_CALL_FAILURE,complete:Topic.AJAX_CALL_COMPLETE,done:Topic.AJAX_CALL_DONE});const CALL_LISTENER_NAME=/^[A-Za-z0-9._-]+$/;const NOT_TYPED=new Set(['checkbox','radio','file','hidden','submit','button','reset','image','range','color']);class Client{options={veilDelay:300,timeout:60_000,errorText:'The page could not be updated. Please try again.',websocket:true};topics=new Topics();#functions=new Map();#callListeners=new Map();#popups=new Map();#popupTimer;#parameters=new Map();#environment;#document;#busy;#caught;#lost;#indicators;#localVeils;#lazy;#selectors;#queue=[];#current=null;#controller=null;#life=new AbortController();#leaving=false;#stopped=false;#timers=new Map();#listened=new Map();#informed=new Set();#held=new Map();#edits=new WeakMap();#closing=new WeakSet();#renamedWarned=new Set();#editCount=0;#leavingBytes=0;#push;#probe=null;#nonce;#tabs=null;#checking=false;#afterCheck=[];#duplicated=false;#wrongBase=false;#session;#veilConfigured=false;constructor(environment){this.#environment=environment;this.#nonce=environment.nonce??'';this.#document=environment.window.document;this.#caught=new CaughtClicks(this.#document);this.#lost=new LostScripts(this.#document,this.#nonce);this.#busy=new Busy(this.#document,()=>this.#veilDelay(),()=>this.#caught.lowered());this.#indicators=new Indicators(this.#document);this.#localVeils=new LocalVeils(this.#document,()=>this.#veilDelay(),()=>this.#caught.lowered());this.#lazy=new LazyPanels({document:this.#document,fetch:(url,init)=>this.#environment.fetch(url,init),state:()=>meta(this.#document,STATE_FIELD),timeout:()=>this.options.timeout,edits:()=>this.#editCount,apply:(answer,since,signal)=>this.#applyLazy(answer,since,signal),loaded:(element)=>this.#contentLoaded(element)});this.#selectors=new Selectors(this.#document,(box)=>this.#edits.set(box,++this.#editCount));this.#session=new SessionWatch(environment.window,(url,init)=>environment.fetch(url,init),(url)=>{this.#leave();this.#environment.assign(url);});const events=environment.events;this.#push=events
?new PushConnection(events,(push,socket)=>this.#pushed(push,socket),environment.socket,(url)=>void this.#refused(url),(topic)=>this.#connection(topic))
:null;}
listen(){this.#stopped=false;this.#life=new AbortController();this.#lost.start(this.#life.signal);const window=this.#environment.window;this.#guardTabs();const edited=(event)=>{if(isElement(event.target)){this.#edits.set(event.target,++this.#editCount);}};const handle=(event)=>this.#handle(event);const shown=(event)=>{if(event.persisted){this.#leaving=this.#duplicated;this.#busy.stop();if(this.#tabs&&!this.#duplicated){this.#checking=true;this.#tabs.resume();}
if(this.#afterCheck.length===0){this.#whenChecked(()=>{this.#subscribe();this.#syncTimers();this.#sendClientInfo();this.#watchSession();});}}};const hidden=()=>{this.#tabs?.pause();this.#push?.close();const left=this.#push?.left();if(left){void this.#environment.fetch(left,{method:'POST',credentials:'same-origin',keepalive:true}).catch(()=>undefined);}
this.#stopTimers();this.#session.stop();};const visibility=()=>{for(const[element,timers]of this.#timers){for(const ticking of timers.values()){this.#arm(element,ticking);}}
this.#lazy.arm();};const keys=(event)=>{const covered=(element)=>this.#busy.veiled()||this.#localVeils.covers(element);if(veilDrops(event,covered)){event.preventDefault();event.stopImmediatePropagation();}};for(const type of KEY_EVENTS){window.addEventListener(type,keys,true);}
const linked=(event)=>{if(isElement(event.target)){addState(event.target);}};for(const type of LINK_EVENTS){this.#document.addEventListener(type,linked,true);}
const editor=(event)=>this.#editor(event);this.#document.addEventListener('keydown',editor,true);this.#document.addEventListener('focusout',editor,true);this.#document.addEventListener('input',edited,true);this.#document.addEventListener('change',edited,true);for(const type of EVENTS){this.#document.addEventListener(type,handle);}
this.#syncListened();const popup=(event)=>{closePopup(window,event);const opened=openPopup(window,event);if(opened){this.#watchPopup(...opened);}};this.#document.addEventListener('click',popup);for(const type of TARGET_EVENTS){this.#document.addEventListener(type,handle,true);}
window.addEventListener('pageshow',shown);window.addEventListener('pagehide',hidden);this.#document.addEventListener('visibilitychange',visibility);const unfollow=this.#caught.start();const unselect=this.#selectors.start();let loaded=false;const load=()=>{if(!loaded){loaded=true;remember(this.#document);this.#selectors.sync();this.#syncListened();this.#whenChecked(()=>{this.#pageCalls();this.#subscribe();this.#syncTimers();this.#sendClientInfo();this.#watchSession();});}};if(this.#document.readyState==='loading'){this.#document.addEventListener('DOMContentLoaded',load,{once:true});}else{queueMicrotask(load);}
return()=>{loaded=true;for(const type of KEY_EVENTS){window.removeEventListener(type,keys,true);}
for(const type of LINK_EVENTS){this.#document.removeEventListener(type,linked,true);}
this.#document.removeEventListener('keydown',editor,true);this.#document.removeEventListener('focusout',editor,true);this.#document.removeEventListener('input',edited,true);this.#document.removeEventListener('change',edited,true);for(const type of EVENTS){this.#document.removeEventListener(type,handle);}
for(const{stop}of this.#listened.values()){stop();}
this.#listened.clear();this.#document.removeEventListener('click',popup);window.clearInterval(this.#popupTimer);this.#popupTimer=undefined;this.#popups.clear();for(const type of TARGET_EVENTS){this.#document.removeEventListener(type,handle,true);}
this.#document.removeEventListener('DOMContentLoaded',load);window.removeEventListener('pageshow',shown);window.removeEventListener('pagehide',hidden);this.#document.removeEventListener('visibilitychange',visibility);unfollow();unselect();this.#tabs?.stop();this.#tabs=null;this.#checking=false;this.#afterCheck=[];this.#halt();};}
#watchPopup(opened,name,topic){if(topic===null||!POPUP_TOPIC.test(topic)){this.#popups.delete(opened);return;}
this.#popups.set(opened,[topic,name]);this.#popupTimer??=this.#environment.window.setInterval(()=>{for(const[popup,[closed,named]]of[...this.#popups]){if(popup.closed){this.#popups.delete(popup);this.#publish(closed,named);}}
if(this.#popups.size===0){this.#environment.window.clearInterval(this.#popupTimer);this.#popupTimer=undefined;}},POPUP_INTERVAL);}
#guardTabs(){const page=meta(this.#document,PAGE_META);const away=meta(this.#document,AWAY_META);if(this.#tabs||this.#duplicated||page===''||away===''){return;}
const window=this.#environment.window;const environment=this.#environment.tabs===undefined?tabEnvironment(window):this.#environment.tabs;if(!environment){return;}
let fresh=true;try{fresh=!new URL(window.location.href).searchParams.has(STATE_PARAM);}catch{}
this.#checking=!fresh;this.#tabs=new TabGuard(environment,page,fresh,(verdict)=>this.#judged(verdict,away));this.#tabs.start();}
#tabId(){if(meta(this.#document,TAB_STATE_META)!=='1'){return'';}
const environment=this.#environment.tabs===undefined?tabEnvironment(this.#environment.window):this.#environment.tabs;return environment?tabId(environment):'';}
#whenChecked(action){if(this.#checking){this.#afterCheck.push(action);}else{action();}}
#judged(verdict,away){if(verdict==='duplicate'){this.#duplicate(away);return;}
if(!this.#checking){return;}
this.#checking=false;const actions=this.#afterCheck;this.#afterCheck=[];for(const action of actions){action();}
this.#next();}
#duplicate(away){if(this.#duplicated){return;}
this.#duplicated=true;this.#checking=false;this.#afterCheck=[];this.#leaving=true;const held=this.#release();this.#stopTimers();this.#push?.close();const dropped=this.#queue;this.#queue=[];this.#drop(dropped,'leave');this.#dropHeld(held);const url=sameOrigin(this.#environment.window,away);if(url===null){console.error('Bails: a second tab shows the page, which has no URL of its origin to go to');}
const go=!this.#stopped&&this.topics.publish(Topic.TAB_DUPLICATE,url)&&url!==null;if(go){this.#busy.showVeil();if(meta(this.#document,FORK_META)==='1'){void this.#fork(url);}else{this.#replace(url);}}else{this.#busy.stop();this.#indicators.end();this.#localVeils.end();}}
#replace(url){const environment=this.#environment;if(environment.replace){environment.replace(url);}else{environment.assign(url);}}
async#fork(away){this.#probe?.abort();const probe=new AbortController();this.#probe=probe;const timeout=this.options.timeout;const timer=timeout>0?setTimeout(()=>probe.abort(),timeout):undefined;const tokens=[meta(this.#document,STATE_FIELD),meta(this.#document,TOKEN_FIELD),this.#tabId()];let copy=null;try{const response=await this.#environment.fetch(away,{method:'POST',headers:{[AJAX_HEADER]:'1','Content-Type':'application/x-www-form-urlencoded;charset=UTF-8',Accept:'application/json'},body:bodyOf(this.#document,[[FORK_FIELD,'1']],tokens).toString(),credentials:'same-origin',signal:probe.signal});if(response.status!==200||!isJson(response)){throw new Error(`the answer is ${response.status}, not JSON`);}
const answer=(await response.json());copy=typeof answer.redirect==='string'?sameOrigin(this.#environment.window,answer.redirect):null;}catch(error){if(!this.#stopped){console.error('Bails: the server made no copy of the page for this tab',error);}}finally{clearTimeout(timer);if(this.#probe===probe){this.#probe=null;}}
if(!this.#stopped){this.#replace(copy??away);}}
api(){const topics=this.topics;const base=()=>this.#base()??'';return Object.freeze({fire:(element,event,fields,veil)=>this.fire(element,event,fields,veil),leave:(element,event,fields)=>this.leave(element,event,fields),register:(name,fn)=>this.register(name,fn),ajaxCallListener:(name,listener)=>this.ajaxCallListener(name,listener),parameters:(name,fn)=>this.parameters(name,fn),onNodeAdded:(listener)=>this.#alias([Topic.DOM_NODE_ADDED],listener,'the elements added'),onNodeRemoving:(listener)=>this.#alias([Topic.DOM_NODE_REMOVING],listener,'the elements removed'),onMessage:(listener)=>this.#alias([Topic.PUSH_MESSAGE,Topic.WEBSOCKET_MESSAGE],listener,'the messages'),configure:(options)=>this.configure(options),nonce:this.#nonce,get base(){return base();},holdSession:()=>this.#session.hold(),Event:Object.freeze({Topic,subscribe:(topic,subscriber)=>topics.subscribe(topic,subscriber),unsubscribe:(topic,subscriber)=>topics.unsubscribe(topic,subscriber),publish:(topic,...args)=>{if(typeof topic!=='string'||topic===''){throw new TypeError('Bails: publish a topic');}
topics.publish(topic,...args);}})});}
#alias(names,listener,what){if(typeof listener!=='function'){throw new TypeError(`Bails: a listener of ${what} is a function`);}
const stops=names.map((topic)=>this.topics.subscribe(topic,(_event,value)=>(listener)(value)));return()=>{for(const stop of stops){stop();}};}
fire(element,event,fields,veil){if(!isElement(element)||typeof event!=='string'||!EVENT_NAME.test(event)){throw new TypeError('Bails: fire an event, named with ASCII letters, digits, -, _, . and :, at an element');}
const sent=fieldsOf(fields);const attribute=EVENT_ATTRIBUTE_PREFIX+event;const source=element.closest(having(attribute));const url=source&&eventUrlOf(source,attribute);if(!source||!url||this.#leaving||this.#stopped){return false;}
const request=requestOf(url,source,event,sent);if(veil&&isElement(veil)){request.region=veil;}
this.#take(request);return true;}
leave(element,event,fields){if(!isElement(element)||typeof event!=='string'||!EVENT_NAME.test(event)){throw new TypeError('Bails: leave with an event, named with ASCII letters, digits, -, _, . and :, at an element');}
const attribute=EVENT_ATTRIBUTE_PREFIX+event;const source=element.closest(having(attribute));const url=source&&eventUrlOf(source,attribute);if(!source||!url||this.#stopped||this.#duplicated||this.#checking){return false;}
const request=requestOf(url,source,event,fieldsOf(fields));this.#addParameters(request);const sent=sentFields(request.attrs.ep);if(sent.some(([,value])=>typeof value!=='string')){return false;}
const form=bodyOf(this.#document,sent,[meta(this.#document,STATE_FIELD),meta(this.#document,TOKEN_FIELD),this.#tabId()]);form.append(LEAVING_FIELD,'1');const id=randomId(this.#environment.window.crypto);form.append(LEAVING_ID_FIELD,id);const body=form.toString();const keepalive=this.#leavingBytes+body.length<=LEAVING_LIMIT;const counted=keepalive?body.length:0;this.#leavingBytes+=counted;const ended=()=>{this.#leavingBytes-=counted;this.#tellLeaving(id,false);};this.#environment.fetch(url,{method:'POST',headers:{[AJAX_HEADER]:'1','Content-Type':'application/x-www-form-urlencoded;charset=UTF-8',Accept:'application/json'},body,credentials:'same-origin',keepalive}).then(ended,ended);this.#tellLeaving(id,true);return true;}
#tellLeaving(id,sent){try{const pair=this.#document.cookie.split(';').find((each)=>each.trim().startsWith(`${LEAVING_COOKIE}=`));const told=pair?pair.slice(pair.indexOf('=')+1).trim().split('.'):[];const ids=told.filter((each)=>each!==''&&each!==id);if(!sent&&ids.length===told.length){return;}
if(sent){ids.push(id);}
const age=ids.length>0?LEAVING_COOKIE_AGE:0;const secure=this.#document.location?.protocol==='https:'?'; Secure':'';this.#document.cookie=`${LEAVING_COOKIE}=${ids.slice(-LEAVING_COOKIE_IDS).join('.')}; Path=${this.#base() || '/'}; Max-Age=${age}; SameSite=Lax${secure}`;}catch{}}
register(name,fn){if(typeof name!=='string'||typeof fn!=='function'){throw new TypeError('Bails: register a function under a name');}
this.#functions.set(name,fn);}
ajaxCallListener(name,listener){if(typeof name!=='string'||!CALL_LISTENER_NAME.test(name)||typeof listener!=='object'||listener===null){throw new TypeError('Bails: register an Ajax call listener, an object of handlers, under a name of ASCII letters, digits, -, _ and .');}
for(const[moment,handler]of Object.entries(listener)){if(!(moment in MOMENTS)||typeof handler!=='function'){throw new TypeError(`Bails: ${moment} is no handler of an Ajax call listener`);}}
this.#callListeners.set(name,{...listener});}
parameters(name,fn){if(typeof name!=='string'||!CALL_LISTENER_NAME.test(name)||typeof fn!=='function'){throw new TypeError('Bails: register a function of parameters under a name of ASCII letters, digits, -, _ and .');}
this.#parameters.set(name,fn);}
#veilDelay(){if(!this.#veilConfigured){const content=meta(this.#document,VEIL_META);if(content==='none'){return Number.POSITIVE_INFINITY;}
if(/^\d{1,6}$/.test(content)){return Number(content);}}
return this.options.veilDelay;}
configure(options){const{veilDelay,timeout,errorText,websocket}=options??{};if(typeof veilDelay==='number'&&!Number.isNaN(veilDelay)){this.options.veilDelay=veilDelay;this.#veilConfigured=true;}
if(typeof timeout==='number'&&timeout>=0){this.options.timeout=timeout;}
if(typeof errorText==='string'){this.options.errorText=errorText;}
if(typeof websocket==='boolean'){this.options.websocket=websocket;}}
#handle(event,listened=false){const type=event.type;if(type==='keydown'){this.#enter(event);}
const target=event.target;if(!isElement(target)||(event.defaultPrevented&&!listened)||postsPage(event)){return;}
const attribute=EVENT_ATTRIBUTE_PREFIX+(listened?type.toLowerCase():type);const sends=listened?`${having(attribute)}[${LISTENS_ATTRIBUTE}~="${type}"]`:having(attribute);const bubbles=listened?event.bubbles:!TARGET_EVENTS.includes(type);let source=bubbles?sourceOf(event,target,sends):target.closest(sends);for(;source;source=source.parentElement?.closest(sends)??null){const call=callOf(source,type);const child=call.sel?childOf(target,source,call.sel,bubbles):null;if(call.sel?!child:!bubbles&&source!==target){continue;}
const url=eventUrlOf(source,attribute);if(!url){return;}
if(call.pd||type==='submit'||(type==='click'&&isLinkOrButton(child??source))){event.preventDefault();}
if(call.sp==='stop'){event.stopPropagation();}else if(call.sp==='stop-immediate'){event.stopImmediatePropagation();}
if(this.#leaving){return;}
const request=this.#request(event,source,url,call);request.attrs.ep.push(...keyFields(event));if(child){request.attrs.ep.push({name:CHILD_FIELD,value:child.id});}
this.#take(request);if(call.sp!=='bubble'){return;}}}
#take(request){const throttle=request.attrs.tr;if(!throttle){this.#enqueue(request);return;}
const key=typeof throttle.id==='string'&&throttle.id!==''?`#${throttle.id}`:`${keyOf(request.source)}.${request.event}`;const held=this.#held.get(key);const release=()=>{const now=this.#held.get(key);this.#held.delete(key);if(now&&!this.#leaving&&!this.#stopped){this.#enqueue(now.request);}};const delay=Math.max(0,Number(throttle.d)||0);if(!held){this.#held.set(key,{request,timer:setTimeout(release,delay)});return;}
const replaced=held.request;held.request=request;if(throttle.p===true){clearTimeout(held.timer);held.timer=setTimeout(release,delay);}
this.#moment('dropped',replaced,'throttle');}
#syncTimers(){if(this.#stopped||this.#leaving){return;}
const shown=new Set();for(const element of this.#document.querySelectorAll(`[${TIMER_ATTRIBUTE}]`)){for(const token of(element.getAttribute(TIMER_ATTRIBUTE)??'').split(/\s+/)){const[,event=TIMER_EVENT,milliseconds]=TIMER_TOKEN.exec(token)??[];const interval=Number(milliseconds);if(!(interval>=SHORTEST_TIMER_INTERVAL)||!element.hasAttribute(EVENT_ATTRIBUTE_PREFIX+event)){continue;}
const timers=this.#timers.get(element)??new Map();this.#timers.set(element,timers);const ticking=timers.get(event);if(ticking?.interval===interval){shown.add(ticking);continue;}
clearTimeout(ticking?.timeout);const started={event,interval,since:Date.now(),busy:false,failed:false};shown.add(started);timers.set(event,started);this.#arm(element,started);}}
for(const[element,timers]of this.#timers){for(const[event,ticking]of timers){if(!shown.has(ticking)){clearTimeout(ticking.timeout);timers.delete(event);}}
if(timers.size===0){this.#timers.delete(element);}}
this.#syncListened();this.#lazy.scan();this.#selectors.sync();}
#syncListened(){if(this.#stopped){return;}
const named=new Map();for(const element of this.#document.querySelectorAll(`[${LISTENS_ATTRIBUTE}]`)){for(const type of(element.getAttribute(LISTENS_ATTRIBUTE)??'').split(/\s+/)){if(EVENT_NAME.test(type)&&!EVENTS.includes(type)&&!TARGET_EVENTS.includes(type)){const prevents=PASSIVE_EVENTS.includes(type)&&callOf(element,type).pd===true;named.set(type,named.get(type)===true||prevents);}}}
for(const[type,{prevents,stop}]of this.#listened){if(named.get(type)!==prevents){stop();this.#listened.delete(type);}}
for(const[type,prevents]of named){if(this.#listened.has(type)){continue;}
const passive=PASSIVE_EVENTS.includes(type)&&!prevents;const captured=(event)=>{if(!event.bubbles){this.#handle(event,true);}};const bubbled=(event)=>this.#handle(event,true);this.#document.addEventListener(type,captured,{capture:true,passive});this.#document.addEventListener(type,bubbled,{passive});const stop=()=>{this.#document.removeEventListener(type,captured,true);this.#document.removeEventListener(type,bubbled);};this.#listened.set(type,{prevents,stop});}}
#arm(element,ticking){clearTimeout(ticking.timeout);ticking.timeout=undefined;if(ticking.busy||ticking.failed||this.#document.hidden||this.#stopped||this.#leaving){return;}
const wait=Math.max(0,ticking.since+ticking.interval-Date.now());ticking.timeout=setTimeout(()=>this.#tick(element,ticking),wait);}
#ticks(element,ticking){return this.#timers.get(element)?.get(ticking.event)===ticking;}
#tick(element,ticking){ticking.timeout=undefined;const url=eventUrlOf(element,EVENT_ATTRIBUTE_PREFIX+ticking.event);if(!this.#ticks(element,ticking)||!element.isConnected||!url){return;}
ticking.busy=true;const request=requestOf(url,element,ticking.event,[],{quiet:true});request.ticking=ticking;this.#take(request);}
#sendClientInfo(){if(this.#stopped||this.#leaving){return;}
const attribute=EVENT_ATTRIBUTE_PREFIX+CLIENT_INFO_EVENT;for(const element of this.#document.querySelectorAll(`[${attribute}]`)){const url=eventUrlOf(element,attribute);const key=element.id||element;if(!url||this.#informed.has(key)){continue;}
this.#informed.add(key);this.#take(requestOf(url,element,CLIENT_INFO_EVENT,clientInfo(this.#environment.window),{quiet:true}));}}
#stopTimers(){for(const timers of this.#timers.values()){for(const ticking of timers.values()){clearTimeout(ticking.timeout);}}
this.#timers.clear();this.#lazy.stop();}
#release(){const held=[...this.#held.values()];this.#held.clear();return held.map(({request,timer})=>{clearTimeout(timer);return request;});}
#editor(event){const target=event.target;if(!isElement(target)||!target.hasAttribute(EDITOR_ATTRIBUTE)){return;}
let name=SAVE_EVENT;if(event.type==='keydown'){const{key,isComposing,ctrlKey,metaKey}=event;const enter=key==='Enter'&&(target.localName!=='textarea'||ctrlKey||metaKey);if(isComposing||!(enter||key==='Escape')){return;}
event.preventDefault();event.stopPropagation();name=enter?SAVE_EVENT:CANCEL_EVENT;}else if(!target.isConnected||this.#document.activeElement===target){return;}
const url=eventUrlOf(target,EVENT_ATTRIBUTE_PREFIX+name);if(!url||this.#leaving||this.#closing.has(target)){return;}
this.#closing.add(target);const fields=name===SAVE_EVENT?controlFields(target):[];this.#enqueue(requestOf(url,target,name,fields,{control:target,cause:event}));}
#enter(event){const target=event.target;if(event.key!=='Enter'||event.defaultPrevented||event.isComposing||!isElement(target)||target.localName!=='input'||!isTyped(target)){return;}
const form=(target).form;const attribute=EVENT_ATTRIBUTE_PREFIX+'submit';const inner=target.closest(`[${attribute}]`);const url=inner&&eventUrlOf(inner,attribute);if(!form||!inner||!url||inner===form||!form.contains(inner)){return;}
event.preventDefault();const button=Array.from(form.elements).find((control)=>isSubmitButton(control)&&!(control).disabled&&control.closest(`[${attribute}]`)===inner,);if(button){form.requestSubmit(button);}else if(!this.#leaving){this.#enqueue(requestOf(url,inner,'submit',formFields(form,null),{form,cause:event}));}}
#request(event,source,url,{f:whole,sr}){if(event.type==='submit'&&typeof whole!=='string'){const form=isForm(event.target)?event.target:source.closest('form');if(form){const fields=formFields(form,(event).submitter??null);return requestOf(url,source,event.type,fields,{form,cause:event});}}
const changed=event.type==='change'||event.type==='input';const control=changed?([event.target,source].find(isNamedControl)??undefined):undefined;const named=typeof whole==='string'?this.#document.getElementById(whole):null;const around=whole===true?(isForm(source)?source:source.closest('form')):null;const form=isForm(named)?named:around;if(form){const all=formFields(form,null);const fields=named?all:all.filter(([,value])=>typeof value==='string');return requestOf(url,source,event.type,fields,{form,control,cause:event});}
if(sr){return requestOf(url,source,event.type,elementFields(source),{control,cause:event});}
if(control){return requestOf(url,source,event.type,controlFields(control),{control,cause:event});}
return requestOf(url,source,event.type,[],{cause:event});}
#enqueue(request,first=false){if(request.event==='submit'&&request.form){const same=(other)=>isRequest(other)&&other.event==='submit'&&other.form===request.form&&other.source===request.source;if(same(this.#current)||this.#queue.some(same)){const twice=request.source.getAttribute(SENT_TWICE_ATTRIBUTE);const refused=(other)=>same(other)&&(other).twice==='refuse';if(twice!=='run'&&(twice!=='refuse'||refused(this.#current)||this.#queue.some(refused))){return;}
request.twice=twice;}}
for(const name of request.listeners){if(!this.#callListeners.has(name)){console.error(`Bails: no Ajax call listener is registered as "${name}"`);}}
this.#addParameters(request);this.#moment('init',request);if(this.#leaving||this.#stopped){this.#drop([request],'leave');return;}
if(this.#left(request)){this.#drop([request],'gone');return;}
if(request.attrs.cu===true&&this.#cancelUpload()){first=true;}else if(request.attrs.bu===true&&this.#uploading()&&!hasFiles(request)){void this.#sendBeside(request);return;}
const[channel,kind]=channelOf(request.attrs.ch);if(channel!==''){const same=(other)=>isRequest(other)&&channelOf(other.attrs.ch)[0]===channel;if(kind==='active'&&(same(this.#current)||this.#queue.some(same))){this.#drop([request],'active');return;}
if(kind==='drop'){const dropped=this.#queue.filter(same);this.#queue=this.#queue.filter((other)=>!same(other));this.#drop(dropped,'drop');}}
const indicator=request.attrs.i;if(typeof indicator==='string'&&indicator!==''){this.#indicators.show(indicator,request.source);request.indicated=true;}else if(!request.quiet&&request.attrs.nv!==true){const regions=this.#regionsOf(request);if(regions.length>0||Array.isArray(request.attrs.v)){request.veiled=regions.map((region)=>this.#localVeils.show(region));}}
const last=this.#queue[this.#queue.length-1];if(isRequest(last)&&(request.event==='input'||request.event==='change')&&last.event===request.event&&last.source===request.source&&last.control===request.control){this.#queue[this.#queue.length-1]=request;this.#drop([last],'newer');this.#tellQueued(request);return;}
if(request.quiet){const topic=fieldOf(request,TOPIC_FIELD);const data=fieldOf(request,DATA_FIELD);const waiting=this.#queue.filter((other)=>isRequest(other)&&other.quiet===true&&other.event===request.event&&other.source===request.source&&fieldOf(other,TOPIC_FIELD)===topic);let dropped=waiting.filter((other)=>fieldOf(other,DATA_FIELD)===data);if(dropped.length===0&&waiting.length>=WAITING_PUSHES_LIMIT){console.error(`Bails: more than ${WAITING_PUSHES_LIMIT} pushes of a topic wait, the oldest is dropped`);dropped=waiting.slice(0,1);}
this.#queue=this.#queue.filter((other)=>!isRequest(other)||!dropped.includes(other));this.#drop(dropped,'newer');}else if(marksBusy(request)){this.#busy.start(request.veiled===undefined);}
if(first){this.#queue.unshift(request);}else{this.#queue.push(request);}
this.#next();this.#tellQueued(request);}
#tellQueued(request){if(this.#queue.includes(request)){this.#moment('queued',request,channelOf(request.attrs.ch)[0]);}}
#addParameters(request){let count=0;for(const name of request.attrs.dep??[]){const fn=this.#parameters.get(name);if(!fn){console.error(`Bails: no function of parameters is registered as "${name}"`);continue;}
let given;try{given=fn(request.attrs);}catch(error){console.error(`Bails: the function of parameters "${name}" failed`,error);continue;}
if(typeof given!=='object'||given===null||Array.isArray(given)){console.error(`Bails: the function of parameters "${name}" gave no object of parameters`);continue;}
for(const[param,values]of Object.entries(given)){for(const value of Array.isArray(values)?values:[values]){if(isReservedParam(param)||param===''){console.error(`Bails: "${param}" is the client's own, no parameter of "${name}"`);}else if(typeof value!=='string'){console.error(`Bails: the parameter "${param}" of "${name}" is no string`);}else if(new TextEncoder().encode(value).length>PARAM_VALUE_LIMIT){console.error(`Bails: the parameter "${param}" of "${name}" is longer than ${PARAM_VALUE_LIMIT} bytes`);}else if(count>=DYNAMIC_PARAMS_LIMIT){console.error(`Bails: a call sends at most ${DYNAMIC_PARAMS_LIMIT} parameters of functions`);return;}else{request.attrs.ep.push({name:param,value});count++;}}}}}
#dropHeld(held){for(const request of held){this.#moment('dropped',request,'leave');}}
#drop(items,reason){for(const item of items){if(isRequest(item)){this.#moment('dropped',item,reason);this.#moment('done',item);}}}
#left(request){const source=this.#shown(request.source);const sends=source!==null&&eventUrlOf(source,EVENT_ATTRIBUTE_PREFIX+request.event)!==null;const left=!sends||(request.form!==null&&this.#shown(request.form)===null);if(left&&request.event===CLIENT_INFO_EVENT){this.#informed.delete(request.source.id||request.source);}
return left;}
#shown(element){const now=element.isConnected?element:element.id?this.#document.getElementById(element.id):null;return now?.hasAttribute(PLACEHOLDER_ATTRIBUTE)?null:now;}
#regionsOf(request){if(request.region){return[request.region];}
const ids=request.attrs.v;if(Array.isArray(ids)&&ids.length>0){return ids.slice(0,VEILS_LIMIT).filter((id)=>typeof id==='string'&&id!=='').map((id)=>this.#document.getElementById(id)).filter((element)=>element!==null);}
const region=this.#localVeils.regionOf(request.source);return region?[region]:[];}
#moment(moment,request,...args){if(moment==='done'&&request.veiled!==undefined){request.veiled.forEach((key)=>this.#localVeils.hide(key));request.veiled=undefined;}
if(moment==='done'&&request.indicated){request.indicated=false;this.#indicators.hide(request.attrs.i??'',request.source);}
if(moment==='done'){this.#closing.delete(request.source);}
const ticking=moment==='done'||moment==='dropped'?request.ticking:undefined;if(ticking){request.ticking=undefined;ticking.busy=false;ticking.since=Date.now();if(this.#ticks(request.source,ticking)){this.#arm(request.source,ticking);}}
if(this.#stopped){return moment!=='precondition';}
const attrs=request.attrs;for(const name of request.listeners){const listener=this.#callListeners.get(name);const handler=listener?.[moment];if(typeof handler!=='function'){continue;}
try{if(handler.call(listener,attrs,...args)===false&&moment==='precondition'){return false;}}catch(error){console.error(`Bails: the ${moment} of the Ajax call listener "${name}" failed`,error);}}
const passed=this.topics.publish(MOMENTS[moment],attrs,...args);return moment!=='precondition'||passed;}
#connection(topic){const root=this.#document.documentElement;if(topic===Topic.PUSH_OPEN||topic===Topic.WEBSOCKET_OPEN){root.setAttribute(CONNECTED_ATTRIBUTE,'');}else if(topic===Topic.PUSH_CLOSED||topic===Topic.WEBSOCKET_CLOSED){root.removeAttribute(CONNECTED_ATTRIBUTE);}
this.#publish(topic);}
#publish(topic,...args){if(!this.#stopped){this.topics.publish(topic,...args);}}
#next(){if(this.#current||this.#leaving||this.#stopped||this.#checking){return;}
const item=this.#queue.shift();const left=[item,...this.#queue].filter(marksBusy);if(left.length===0){this.#busy.stop();}else if(left.every((request)=>request.veiled!==undefined)){this.#busy.unwanted();}
if(!item){return;}
this.#current=item;void(isRequest(item)?this.#send(item):this.#applyPush(item));}
async#send(request){if(request.ticking&&!this.#ticks(request.source,request.ticking)){this.#drop([request],'gone');this.#current=null;this.#next();return;}
if(this.#left(request)){this.#drop([request],'gone');this.#current=null;this.#next();return;}
this.#moment('before',request);if(this.#current!==request){return;}
if(!this.#moment('precondition',request)){this.#moment('done',request);if(this.#current===request){this.#current=null;this.#next();}
return;}
if(this.#current!==request){return;}
const state=meta(this.#document,STATE_FIELD);const token=meta(this.#document,TOKEN_FIELD);const tab=this.#tabId();const fields=sentFields(request.attrs.ep);const files=fields.some(([,value])=>typeof value!=='string');const body=bodyOf(this.#document,fields,[state,token,tab]);if(request.twice==='refuse'){body.append(SENT_TWICE_FIELD,'1');}
const push=this.#push;const socket=push?.events===true&&!files&&!request.url.includes(`${LIMITS_PARAM}=`);request.attrs.socket=socket;this.#moment('beforeSend',request);if(this.#current!==request){return;}
const since=this.#editCount;const sent=sentControl(this.#document,fields);const controller=new AbortController();this.#controller=controller;const timeout=this.#timeout(request);const timer=timeout>0?setTimeout(()=>controller.abort(),timeout):undefined;controller.signal.addEventListener('abort',()=>clearTimeout(timer),{once:true});let status=0;let answer;let errorPage=null;if(socket&&push){const sending=push.send(request.url,body.toString(),controller.signal);this.#moment('after',request);try{const reply=await sending;if(typeof reply.cookie==='string'){await this.#setCookies(reply.cookie,token,controller.signal);}
if(typeof reply.error==='number'){status=reply.error;errorPage=reply.page;throw new Error(`the answer is ${status}: ${String(reply.text ?? '')}`);}
status=200;answer=reply.answer;}catch(error){if(this.#current===request){this.#fail(request,status,error,errorPage);}
return;}finally{clearTimeout(timer);}
await this.#answered(request,answer,since,controller,status,sent);return;}
const init={method:'POST',headers:files
?{[AJAX_HEADER]:'1',...this.#socketHeader(),Accept:'application/json'}
:{[AJAX_HEADER]:'1',...this.#socketHeader(),'Content-Type':'application/x-www-form-urlencoded;charset=UTF-8',Accept:'application/json'},body:files?body:body.toString(),credentials:'same-origin',signal:controller.signal};const upload=files?this.#environment.upload:undefined;const bars=upload?progressBars(request.form):[];const letGo=upload?this.#session.hold():null;let fetching;request.uploading=files;try{if(upload){if(bars.length>0){this.#busy.hold();this.#localVeils.hold();showBars(bars);}
fetching=upload.call(this.#environment,request.url,init,(loaded,total)=>{if(this.#current!==request||controller.signal.aborted){return;}
fillBars(bars,loaded,total);this.#moment('progress',request,loaded,total);if(total>0&&loaded>=total){this.#busy.release();this.#localVeils.release();}});}else{fetching=this.#environment.fetch(request.url,init);}}catch(error){fetching=Promise.reject(error);}
this.#moment('after',request);try{const response=await fetching;status=response.status;errorPage=response.headers.get(ERROR_PAGE_HEADER);if(status!==200||!isJson(response)){throw new Error(`the answer is ${status}, not JSON`);}
answer=await response.json();}catch(error){request.uploading=false;if(this.#current===request){hideBars(bars);this.#busy.release();this.#localVeils.release();if(request.cancelled){this.#cancelled(request,error);}else{this.#fail(request,status,error,errorPage);}}
return;}finally{clearTimeout(timer);letGo?.();}
request.uploading=false;hideBars(bars);this.#busy.release();this.#localVeils.release();if(files&&this.#current===request&&!uploadShown(request)){this.#cancelled(request,new DOMException('The form of the upload left the page','AbortError'));return;}
await this.#answered(request,answer,since,controller,status,sent);}
async#answered(request,answer,since,controller,status,sent){if(this.#current!==request){return;}
try{await this.#apply(answer,since,controller.signal,this.#timeout(request),request.event==='submit',sent);}catch(error){if(this.#current===request){this.#fail(request,status,error);}
return;}
const download=isAnswer(answer)&&!this.#leaving?answer.download:undefined;let outcome=null;if(this.#current===request&&download&&typeof download==='object'){outcome=await this.#download(request,download,controller.signal);}
if(this.#current===request){this.#moment('success',request,answer,status);this.#moment('complete',request,status);this.#moment('done',request);}
if(this.#current===request){this.#current=null;this.#controller=null;if(download&&outcome){this.#downloaded(download,outcome);}
this.#subscribe();this.#syncTimers();this.#sendClientInfo();this.#watchSession();this.#next();}}
async#download(request,download,signal){this.#publish(Topic.DOWNLOAD_BEFORE,request.attrs,download);const stop=new AbortController();const abort=()=>stop.abort();signal.addEventListener('abort',abort,{once:true});const timeout=this.#timeout(request);const timer=timeout>0?setTimeout(abort,timeout):undefined;let outcome;try{outcome=await fetchDownload(this.#environment,download,stop.signal);}catch(error){if(!signal.aborted){console.error('Bails: the download failed',error);}
outcome={ok:false,status:0,text:''};}finally{clearTimeout(timer);signal.removeEventListener('abort',abort);}
if(signal.aborted||this.#current!==request){return null;}
if(outcome.ok){this.#publish(Topic.DOWNLOAD_SUCCESS,request.attrs,download);}else{this.#publish(Topic.DOWNLOAD_FAILURE,request.attrs,download,outcome.status,outcome.text);}
return outcome;}
#timeout(request){const own=request.attrs.rt;return typeof own==='number'&&own>=0?own:this.options.timeout;}
#downloaded(download,outcome){const event=outcome.ok?DOWNLOADED_EVENT:DOWNLOAD_FAILED_EVENT;const attribute=EVENT_ATTRIBUTE_PREFIX+event;const source=typeof download.id==='string'?this.#document.getElementById(download.id):null;const url=source&&eventUrlOf(source,attribute);if(source&&url){const fields=outcome.ok
?[]
:[[STATUS_FIELD,String(outcome.status)],[TEXT_FIELD,outcome.text]];this.#enqueue(requestOf(url,source,event,fields),true);return;}
if(!outcome.ok){const window=this.#environment.window;const error=new window.CustomEvent('bails:error',{detail:{status:outcome.status,download:true},cancelable:true});if(this.#document.dispatchEvent(error)){this.#busy.showMessage(this.options.errorText);}}}
async#setCookies(sealed,token,signal){const body=new URLSearchParams();body.append(COOKIE_FIELD,sealed);body.append(TOKEN_FIELD,token);const base=this.#base();if(base===null){throw new Error(`the page's ${BASE_META} is not a base path, so the cookies of the answer were not set`);}
const response=await this.#environment.fetch(`${base}${COOKIE_PATH}`,{method:'POST',headers:{'Content-Type':'application/x-www-form-urlencoded;charset=UTF-8'},body:body.toString(),credentials:'same-origin',signal});if(response.status!==204){throw new Error(`the cookies of the answer were not set (${response.status})`);}}
#pushed(push,socket){if(this.#leaving||this.#stopped){return;}
if(push.sessionEnd===true&&meta(this.#document,EXPIRY_META)===''){return;}
if(push.refused===true&&!mayLoadAgain(this.#environment.window)){console.error('Bails: the server refused the connection for pushes, so the page gets none');this.#push?.again();return;}
this.#queue.push({push,since:this.#editCount,socket});this.#next();}
async#applyPush(item){const controller=new AbortController();this.#controller=controller;const push=item.push;try{await this.#apply({...push,state:undefined,url:undefined,mark:undefined},item.since,controller.signal);if(this.#current===item&&!this.#leaving){const topic=item.socket?Topic.WEBSOCKET_MESSAGE:Topic.PUSH_MESSAGE;for(const message of list(push.messages)){this.#publish(topic,message);}
for(const fire of list(push.fire)){this.#fire(fire);}}}catch(error){console.error('Bails: a push could not be applied',error);}
if(this.#current===item){this.#current=null;this.#controller=null;this.#subscribe();this.#syncTimers();this.#sendClientInfo();this.#next();}}
#fire(fire){const topic=fire?.topic;if(typeof topic!=='string'){return;}
const fields=[[TOPIC_FIELD,topic]];if(fire.data!==undefined&&fire.data!==null){fields.push([DATA_FIELD,JSON.stringify(fire.data)]);}
const attribute=EVENT_ATTRIBUTE_PREFIX+PUSH_EVENT;for(const source of this.#document.querySelectorAll(`[${PUSH_ATTRIBUTE}][${attribute}]`)){const url=eventUrlOf(source,attribute);if(url&&tokensOf(source).some((token)=>token.split('~')[0]===topic)){this.#enqueue(requestOf(url,source,PUSH_EVENT,[...fields],{quiet:true}));}}}
#subscribe(){if(!this.#push||this.#stopped||this.#leaving){return;}
const tokens=[];for(const element of this.#document.querySelectorAll(`[${PUSH_ATTRIBUTE}]`)){for(const token of tokensOf(element)){if(!tokens.includes(token)){tokens.push(token);}}}
const base=this.#base();if(base===null){this.#push.update([]);return;}
this.#push.update(tokens,this.#socketUrl(),meta(this.#document,MARK_META),base);}
#watchSession(){if(this.#stopped||this.#leaving||this.#duplicated){return;}
const seconds=Number(meta(this.#document,EXPIRY_META));const base=this.#base();if(!Number.isInteger(seconds)||seconds<1||base===null){this.#session.stop();return;}
this.#session.arm(`${base}${SESSION_PATH}`,seconds,readWarning(meta(this.#document,WARNING_META)));}
async#refused(url){this.#probe?.abort();const probe=new AbortController();this.#probe=probe;let status;try{const response=await this.#environment.fetch(url,{headers:{Accept:'text/event-stream'},credentials:'same-origin',signal:probe.signal});status=response.status;}catch{return;}finally{probe.abort();if(this.#probe===probe){this.#probe=null;}}
if(status!==403||this.#stopped||this.#leaving){return;}
if(!mayLoadAgain(this.#environment.window)){console.error('Bails: the server refused the connection for pushes, so the page gets none');return;}
this.#leave();this.#environment.reload();}
#base(){const base=basePathOf(this.#document);if(base===null&&!this.#wrongBase){this.#wrongBase=true;console.error(`Bails: the page's ${BASE_META} is not a base path, so the client sends nothing to its own paths`);}
return base;}
#socketHeader(){return this.#push?.socketOpen?{[SOCKET_HEADER]:'1'}:{};}
#socketUrl(){const path=this.options.websocket?meta(this.#document,SOCKET_META):'';if(path===''){return'';}
const url=new URL(path,this.#environment.window.location.href);url.protocol=url.protocol==='https:'?'wss:':'ws:';url.search='';url.hash='';return url.href;}
#halt(){this.#stopped=true;this.#life.abort();this.#release();this.#push?.close();this.#session.stop();this.#probe?.abort();this.#probe=null;this.#queue=[];this.#current=null;const controller=this.#controller;this.#controller=null;controller?.abort();this.#busy.end();this.#indicators.end();this.#localVeils.end();this.#stopTimers();}
#uploading(){const current=this.#current;return isRequest(current)&&current.uploading===true?current:null;}
#cancelUpload(){const request=this.#uploading();if(!request){return false;}
request.cancelled=true;this.#controller?.abort();return true;}
async#sendBeside(request){this.#moment('before',request);if(!this.#moment('precondition',request)){this.#moment('done',request);return;}
const state=meta(this.#document,STATE_FIELD);const token=meta(this.#document,TOKEN_FIELD);const body=bodyOf(this.#document,sentFields(request.attrs.ep),[state,token,this.#tabId()]);body.append(BESIDE_FIELD,'1');request.attrs.socket=false;this.#moment('beforeSend',request);const since=this.#editCount;const controller=new AbortController();const timeout=this.#timeout(request);const timer=timeout>0?setTimeout(()=>controller.abort(),timeout):undefined;let status=0;let answer;let fetching;try{fetching=this.#environment.fetch(request.url,{method:'POST',headers:{[AJAX_HEADER]:'1',...this.#socketHeader(),'Content-Type':'application/x-www-form-urlencoded;charset=UTF-8',Accept:'application/json'},body:body.toString(),credentials:'same-origin',signal:controller.signal});}catch(error){fetching=Promise.reject(error);}
this.#moment('after',request);try{const response=await fetching;status=response.status;if(status!==200||!isJson(response)){throw new Error(`the answer is ${status}, not JSON`);}
answer=await response.json();clearTimeout(timer);if(this.#stopped||this.#leaving){return;}
await this.#apply(answer,since,controller.signal,timeout);if(this.#stopped){return;}}catch(error){console.error(`Bails: the request beside the upload failed (${status})`,error);this.#moment('failure',request,error,status);this.#moment('complete',request,status);this.#moment('done',request);return;}finally{clearTimeout(timer);}
this.#moment('success',request,answer,status);this.#moment('complete',request,status);this.#moment('done',request);const upload=this.#uploading();if(upload&&!uploadShown(upload)){this.#cancelUpload();}}
#cancelled(request,error){this.#current=null;this.#controller=null;this.#moment('failure',request,error,0);this.#moment('complete',request,0);this.#moment('done',request);this.#next();}
#fail(request,status,error,errorPage=null){console.error(`Bails: the request failed (${status})`,error);if(request.ticking){request.ticking.failed=true;}
const dropped=this.#queue;this.#queue=[];this.#current=null;this.#controller=null;this.#busy.stop();this.#moment('failure',request,error,status);const window=this.#environment.window;const event=new window.CustomEvent('bails:error',{detail:{status},cancelable:true});const page=this.#document.dispatchEvent(event)?this.#errorPage(errorPage):null;if(page===null&&!event.defaultPrevented){this.#busy.showMessage(this.options.errorText);}
this.#moment('complete',request,status);this.#moment('done',request);this.#drop(dropped,'failure');if(page!==null&&!this.#leaving&&!this.#stopped){this.#leave();this.#environment.assign(page);}}
#errorPage(url){const base=this.#base();return typeof url==='string'&&base!==null&&url.startsWith(`${base}${ERROR_PATH}?`)?url:null;}
async#apply(answer,since,signal,timeout=this.options.timeout,submitted=false,sent=null){if(!isAnswer(answer)){this.#leave();this.#environment.reload();return;}
if(typeof answer.redirect==='string'){if(isProtocolRelative(answer.redirect)){console.error(`Bails: the answer sends the browser to "${answer.redirect}", another host's URL without a scheme, so the page stays`,);return;}
const target=webUrl(answer.redirect,this.#document.baseURI);if(target===null){console.error(`Bails: the answer sends the browser to "${answer.redirect}", which is not the URL of a page, so the page stays`,);return;}
if(target.origin!==this.#environment.window.location.origin){sendNoReferrer(this.#document);}
this.#leave();if(answer.close===true&&closeWindow(this.#environment.window)){return;}
const{location,history}=this.#environment.window;const[there,here]=[target.href,location.href].map((url)=>url.split('#',1)[0]);if(target.href.includes('#')&&there===here){history.replaceState(history.state,'',withState(here,versionOf(meta(this.#document,STATE_FIELD))));}
this.#environment.assign(answer.redirect);return;}
if(answer.reload===true){this.#leave();this.#environment.reload();return;}
if(typeof answer.state==='string'){setMeta(this.#document,STATE_FIELD,answer.state);keepVersion(this.#document,answer.state);}
if(typeof answer.mark==='string'&&meta(this.#document,MARK_META)===''){setMeta(this.#document,MARK_META,answer.mark);}
if(typeof answer.url==='string'){const history=this.#environment.window.history;history.replaceState(history.state,'',answer.url);}else if(typeof answer.base==='string'&&typeof answer.state==='string'){const history=this.#environment.window.history;history.replaceState(history.state,'',withState(answer.base,versionOf(answer.state)));}
await this.#head(list(answer.head),signal);if(signal.aborted){return;}
if(!(await this.#calls(answer.prepend,timeout))||signal.aborted){return;}
const focus=saveFocus(this.#document);if(typeof answer.page==='string'){this.#page(answer.page,since,submitted,sent);}
for(const update of list(answer.updates)){this.#update(update,since,submitted,sent);}
syncLabels(this.#document,answer.labels);restoreFocus(this.#document,focus);this.#remove(answer);if(typeof answer.focus==='string'){(this.#document.getElementById(answer.focus))?.focus();}
await this.#calls(answer.append,timeout);}
async#applyLazy(answer,since,signal){if(this.#stopped||this.#leaving){return;}
if(!isAnswer(answer)||typeof answer.redirect==='string'||answer.reload===true){await this.#apply(answer,since,signal);return;}
await this.#head(list(answer.head),signal);if(signal.aborted||this.#leaving){return;}
if(!(await this.#calls(answer.prepend,this.options.timeout))||signal.aborted||this.#leaving){return;}
const focus=saveFocus(this.#document);for(const update of list(answer.updates)){this.#update(update,since);}
syncLabels(this.#document,answer.labels);restoreFocus(this.#document,focus);this.#remove(answer);if(!(await this.#calls(answer.append,this.options.timeout))){return;}
this.#subscribe();this.#syncTimers();this.topics.publish(Topic.LAZY_SUCCESS,answer);}
#contentLoaded(element){const url=eventUrlOf(element,EVENT_ATTRIBUTE_PREFIX+CONTENT_LOADED_EVENT);if(url&&!this.#stopped&&!this.#leaving){this.#take(requestOf(url,element,CONTENT_LOADED_EVENT,[],{quiet:true}));}}
async#head(items,signal){const has=new Map();for(const element of this.#document.querySelectorAll(`[${HEAD_ATTRIBUTE}]`)){has.set(element.getAttribute(HEAD_ATTRIBUTE)??'',element);}
const loading=[];for(const item of items){const key=headKey(item);if(item?.kind==='importmap'){if(this.#document.querySelector('script[type=importmap]')?.textContent!==item.content){console.error('Bails: an Ajax answer cannot add or change the import map of the page');}
continue;}
if(key===null){continue;}
const old=has.get(key);if(old&&!changes(item,old)){continue;}
if(old&&item.kind==='meta'){old.setAttribute('content',item.content??'');continue;}
const element=headElement(this.#document,item,key,this.#nonce);if(!element){continue;}
has.set(key,element);if(old){loading.push(swapped(old,element,key,item.url??''));continue;}
if(item.kind==='script'||item.kind==='style'){loading.push(loaded(element,item.url??'',signal,this.#lost));}
const parent=item.body===true?this.#document.body:this.#document.head;(parent??this.#document.documentElement).append(element);}
if(loading.length===0){return;}
const timeout=this.options.timeout;let timer;const late=new Promise((resolve)=>{signal.addEventListener('abort',()=>{clearTimeout(timer);resolve();},{once:true});if(timeout>0){timer=setTimeout(()=>{console.error('Bails: the scripts and style sheets of the answer did not load in time');resolve();},timeout);}});await Promise.race([Promise.all(loading),late]);clearTimeout(timer);}
#leave(){this.#leaving=true;const held=this.#release();this.#stopTimers();this.#push?.close();this.#session.stop();const dropped=this.#queue;this.#queue=[];this.#busy.showVeil();this.#drop(dropped,'leave');this.#dropHeld(held);}
#update(update,since,submitted=false,sent=null){if(typeof update?.id!=='string'||typeof update.html!=='string'){return;}
const target=this.#document.getElementById(update.id);if(!target){this.#place(update);return;}
const next=parse(update.html,update.id,this.#document,target.parentElement);if(next){this.#become(target,next,update.id,replaces(next,meta(this.#document,REPLACE_META)==='1'),since,submitted,sent);}}
#page(html,since,submitted,sent){const page=parsePage(html,this.#document);if(page.title!==this.#document.title){this.#document.title=page.title;}
this.#become(this.#document.body,page.body,page.body.id,false,since,submitted,sent);}
#become(target,next,id,whole,since,submitted,sent){const added=[];morph(target,next,{removing:(element)=>this.#publish(Topic.DOM_NODE_REMOVING,element),added:(element)=>added.push(element),keeps:(control)=>this.#keeps(control,since,submitted,sent),renamed:(control)=>this.#renamed(id,next,control)},whole);for(const element of added){if(element.isConnected){this.#publish(Topic.DOM_NODE_ADDED,element);}}}
#renamed(id,next,control){if(!next.hasAttribute('bails:path')||this.#renamedWarned.has(id)){return;}
this.#renamedWarned.add(id);console.warn(`Bails: an update of #${id} matched by its place a field whose name changed, from "${control.getAttribute('name') ?? ''}"; give the rows around it ids`);}
#remove(answer){const focus=typeof answer.focus==='string'?this.#document.getElementById(answer.focus):null;const removing=(element)=>this.#publish(Topic.DOM_NODE_REMOVING,element);removeElements(this.#document,list(answer.removals),removing,focus===null);}
#place(update){const place=update.place;const into=typeof place?.into==='string'?this.#document.getElementById(place.into):null;const next=into&&parse(update.html,update.id,this.#document,into);if(!into||!next){return;}
const before=typeof place?.before==='string'?this.#document.getElementById(place.before):null;into.insertBefore(next,before?.parentElement===into?before:null);remember(next);this.#publish(Topic.DOM_NODE_ADDED,next);}
#keeps(control,since,submitted,sent){const input=control;const answered=control===sent?.control&&input.value===sent.value;const typing=control===this.#document.activeElement&&!answered&&isTyped(control);const secret=!submitted&&control.localName==='input'&&input.type==='password';const changed=(element)=>(this.#edits.get(element)??0)>since;const radio=control.localName==='input'&&input.type==='radio';return typing||secret||changed(control)||(radio&&groupOf(input).some(changed));}
#pageCalls(){const content=meta(this.#document,CALLS_META);if(content===''){return;}
let calls;try{calls=JSON.parse(content);}catch(error){console.error('Bails: the calls of the page are not JSON',error);return;}
const life=this.#life.signal;const settled=this.#lost.settled();if(settled===null){void this.#calls(calls,this.options.timeout);return;}
void settled.then(()=>{if(!life.aborted){void this.#calls(calls,this.options.timeout);}});}
async#calls(calls,timeout){const life=this.#life.signal;const ended=new AbortController();let timer;let late;let over=false;let waited='';for(const call of list(calls)){const done=this.#call(call);if(!done||over){continue;}
waited=call.name;late??=new Promise((resolve)=>{const stopped=()=>{clearTimeout(timer);resolve();};life.addEventListener('abort',stopped,{once:true,signal:ended.signal});if(timeout>0){timer=setTimeout(()=>{over=true;console.error(`Bails: the function "${waited}" did not end in time`);resolve();},timeout);}});await Promise.race([done,late]);if(life.aborted){return false;}}
clearTimeout(timer);ended.abort();return!life.aborted;}
#call(call){const name=call?.name;const fn=typeof name==='string'?this.#functions.get(name):undefined;if(!fn){console.error(`Bails: no function is registered as "${String(name)}"`);return undefined;}
const failed=(error)=>console.error(`Bails: the function "${name}" failed`,error);try{const result=fn(...list(call.args));if(typeof result?.then==='function'){return Promise.resolve(result).then(()=>undefined,failed);}}catch(error){failed(error);}
return undefined;}}
function syncLabels(document,labels){if(typeof labels!=='object'||labels===null){return;}
for(const label of document.querySelectorAll('label[for]')){const control=label.getAttribute('for')??'';const classes=Object.hasOwn(labels,control)?labels[control]:undefined;if(typeof classes!=='string'){continue;}
const now=classes.split(' ');for(const name of LABEL_CLASSES){label.classList.toggle(name,now.includes(name));}}}
function clientInfo(window){const fields=[];try{const zone=Intl.DateTimeFormat().resolvedOptions().timeZone;if(typeof zone==='string'&&zone!==''){fields.push([ClientInfoField.timeZone,zone]);}}catch{}
fields.push([ClientInfoField.utcOffset,String(-new Date().getTimezoneOffset())]);const navigator=window.navigator;const languages=navigator.languages?.length?navigator.languages:[navigator.language];for(const language of languages.slice(0,CLIENT_INFO_LANGUAGES)){if(language){fields.push([ClientInfoField.language,language]);}}
const sides=(width,height,names)=>{if(Number.isFinite(width)&&Number.isFinite(height)){fields.push([names[0],String(Math.round(width))],[names[1],String(Math.round(height))]);}};sides(window.screen?.width,window.screen?.height,[ClientInfoField.screenWidth,ClientInfoField.screenHeight]);sides(window.innerWidth,window.innerHeight,[ClientInfoField.windowWidth,ClientInfoField.windowHeight]);if(Number.isFinite(window.devicePixelRatio)){fields.push([ClientInfoField.pixelRatio,String(window.devicePixelRatio)]);}
if(typeof window.matchMedia==='function'){fields.push([ClientInfoField.dark,String(window.matchMedia('(prefers-color-scheme: dark)').matches)],[ClientInfoField.reducedMotion,String(window.matchMedia('(prefers-reduced-motion: reduce)').matches)]);}
fields.push([ClientInfoField.touch,String((navigator.maxTouchPoints??0)>0)]);return fields;}
function fieldsOf(fields){const sent=[];for(const[name,value]of Object.entries(fields??{})){if(name===STATE_FIELD||name===TOKEN_FIELD){throw new TypeError(`Bails: the field ${name} is the client's own`);}
for(const item of Array.isArray(value)?value:[value]){if(item!==null&&item!==undefined){sent.push([name,String(item)]);}}}
return sent;}
function isRequest(item){return item!==null&&item!==undefined&&!('push'in item);}
function marksBusy(item){return isRequest(item)&&!item.quiet&&!item.indicated&&item.attrs.nv!==true;}
function fieldOf(request,name){return request.attrs.ep.find((field)=>field?.name===name)?.value;}
function requestOf(url,source,event,fields,more={}){const{ep=[],f:whole,...call}=callOf(source,event);const attrs={u:url,e:event,c:source.id,...(more.form?{f:more.form.id}:{}),ep:[...fields,...ep].map(([name,value])=>({name,value})),element:source,...(more.cause?{event:more.cause}:{}),...call};return{url,source,event,form:more.form??null,control:more.control??null,quiet:more.quiet===true,attrs,listeners:listenersOf(source)};}
function callOf(element,event){const json=element.getAttribute(AJAX_ATTRIBUTE);if(!json){return{};}
let own;try{own=Object(Object(JSON.parse(json))[event]);}catch(error){console.error('Bails: the Ajax attributes of an element are not JSON',error);return{};}
const call={};const{ch,tr,pd,sp,rt,sel,ep,dep,f,sr,i,nv,v,cu,bu}=own;if(typeof ch==='string'){call.ch=ch;}
if(typeof tr==='object'&&tr!==null&&typeof(tr).d==='number'){const{id,d,p}=tr;call.tr={...(typeof id==='string'?{id}:{}),d,p:p===true};}
if(pd===true){call.pd=true;}
if(typeof sp==='string'){call.sp=sp;}
if(typeof rt==='number'){call.rt=rt;}
if(typeof sel==='string'){call.sel=sel;}
if(Array.isArray(ep)){call.ep=ep.filter((pair)=>Array.isArray(pair)&&typeof pair[0]==='string'&&typeof pair[1]==='string');}
if(Array.isArray(dep)){call.dep=dep.filter((name)=>typeof name==='string');}
if(f===true||(typeof f==='string'&&f!=='')){call.f=f;}
if(sr===true){call.sr=true;}
if(typeof i==='string'){call.i=i;}
if(nv===true){call.nv=true;}
if(Array.isArray(v)){call.v=v.filter((id)=>typeof id==='string'&&id!=='').slice(0,VEILS_LIMIT);}
if(cu===true){call.cu=true;}
if(bu===true){call.bu=true;}
return call;}
function channelOf(ch){if(typeof ch!=='string'||ch===''){return['','queue'];}
const at=ch.lastIndexOf('|');return at<0?[ch,'queue']:[ch.slice(0,at),ch.slice(at+1)];}
function childOf(target,source,selector,bubbles){try{const child=bubbles?target.closest(selector):target.matches(selector)?target:null;return child&&child!==source&&source.contains(child)?child:null;}catch(error){console.error(`Bails: "${selector}" is no CSS selector`,error);return null;}}
const EVENT_NAME=/^[\w.:-]+$/;function having(attribute){return`[${attribute.replace(/[.:]/g, '\\$&')}]`;}
const KEYS=new WeakMap();let lastKey=0;function eventUrlOf(element,attribute){const url=element.getAttribute(attribute);if(url!==''||element.localName!=='a'){return url||null;}
const href=element.getAttribute('href');return href&&isSameOrigin(element.ownerDocument,href)?linkEventUrl(href):null;}
function isSameOrigin(document,url){try{return new URL(url,document.baseURI).origin===document.location?.origin;}catch{return false;}}
function keyOf(element){let key=KEYS.get(element);if(key===undefined){key=++lastKey;KEYS.set(element,key);}
return key;}
function listenersOf(element){return(element.getAttribute(CALL_LISTENERS_ATTRIBUTE)??'').split(/\s+/).filter((name)=>name!=='');}
function sentFields(ep){const sent=[];for(const field of list(ep)){const name=field?.name;const value=field?.value;if(typeof name!=='string'||value===null||value===undefined){continue;}
if(name===STATE_FIELD||name===TOKEN_FIELD){console.error(`Bails: the field ${name} is the client's own, so the call does not send another`);continue;}
sent.push([name,isBlob(value)?value:String(value)]);}
return sent;}
function isBlob(value){const kind=Object.prototype.toString.call(value);return kind==='[object File]'||kind==='[object Blob]';}
function tokensOf(element){return(element.getAttribute(PUSH_ATTRIBUTE)??'').split(/\s+/).filter((token)=>token!=='');}
function isElement(target){return(target)?.nodeType===1;}
function isForm(target){return isElement(target)&&target.localName==='form';}
function sourceOf(event,target,sends){const submitter=event.type==='submit'?(event).submitter:null;const inner=submitter?.closest(sends);if(inner&&target.contains(inner)){return inner;}
return target.closest(sends);}
function postsPage(event){const submitter=event.type==='submit'?(event).submitter:null;return!!submitter?.hasAttribute(PAGE_SUBMIT_ATTRIBUTE);}
const POPUP_FEATURES=/^popup(?:,(?:width|height|left|top)=-?\d{1,5}|,(?:location|menubar|resizable|scrollbars|status|toolbar))*$/;const POPUP_TOPIC=/^[\w.:/-]{1,128}$/;const POPUP_INTERVAL=250;function isModified(event){return event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey||event.altKey;}
function closeWindow(window){if(!window.opener){return false;}
window.close();return window.closed;}
function closePopup(window,event){const link=isElement(event.target)?event.target.closest(`a[href][${POPUP_CLOSE_ATTRIBUTE}]`):null;if(link&&!isModified(event)&&!event.defaultPrevented&&closeWindow(window)){event.preventDefault();}}
function openPopup(window,event){const link=isElement(event.target)?event.target.closest(`a[href][${POPUP_ATTRIBUTE}]`):null;if(!link||isModified(event)||event.defaultPrevented){return null;}
const features=link.getAttribute(POPUP_ATTRIBUTE);if(!/^[A-Za-z0-9][\w-]*$/.test(link.target)||!POPUP_FEATURES.test(features)||!isSameOrigin(link.ownerDocument,link.href)){return null;}
const opened=window.open(link.href,link.target,features);if(!opened){return null;}
event.preventDefault();opened.focus();return[opened,link.target,link.getAttribute(POPUP_CLOSED_ATTRIBUTE)];}
function isSubmitButton(element){const tag=element.localName;if(tag==='button'){return(element).type==='submit';}
return tag==='input'&&['submit','image'].includes((element).type);}
function isLinkOrButton(element){const tag=element.localName;if(tag==='a'||tag==='area'||tag==='button'){return true;}
return tag==='input'&&['submit','button','image','reset'].includes((element).type);}
function isNamedControl(target){if(!isElement(target)||!['input','select','textarea'].includes(target.localName)){return false;}
return(target).name!=='';}
function sentControl(document,fields){const control=document.activeElement;if(!control||!isTyped(control)){return null;}
const{name,value}=control;return name!==''&&fields.some(([key,sent])=>key===name&&sent===value)?{control,value}:null;}
function isTyped(control){return(control.localName==='textarea'||(control.localName==='input'&&!NOT_TYPED.has((control).type)));}
function formFields(form,submitter){const fields=[];const window=form.ownerDocument.defaultView;const data=window?new window.FormData(form):new FormData(form);for(const[name,value]of data){if(name===STATE_FIELD||name===TOKEN_FIELD){continue;}
if(typeof value==='string'){fields.push([name,value]);}else if(value.name!==''||value.size>0){fields.push([name,value]);}}
const button=submitter;if(button?.name&&!button.disabled){fields.push([button.name,button.value]);}
return fields;}
function elementFields(element){const fields=[];for(const control of[element,...element.querySelectorAll('input, select, textarea')]){if(!isNamedControl(control)||control.matches(':disabled')||control.closest('datalist')){continue;}
const{name,type,value,checked}=control;if(name===STATE_FIELD||name===TOKEN_FIELD){continue;}
if(control.localName==='select'){for(const option of(control).selectedOptions){if(!option.matches(':disabled')){fields.push([name,option.value]);}}}else if(type==='checkbox'||type==='radio'?checked:type!=='file'&&!isLinkOrButton(control)){fields.push([name,value]);}}
return fields;}
function controlFields(control){const name=(control).name;if(control.localName==='select'){return Array.from((control).selectedOptions,(option)=>[name,option.value]);}
const input=control;if(control.localName==='input'&&(input.type==='checkbox'||input.type==='radio')){return groupOf(input).filter((box)=>box.checked).map((box)=>[name,box.value]);}
return[[name,input.value]];}
function groupOf(input){if(input.name===''){return[input];}
const all=input.form?Array.from(input.form.elements):Array.from(input.ownerDocument.querySelectorAll('input'));return all.filter((other)=>other.localName==='input'&&(other).type===input.type&&(other).name===input.name&&!(other).disabled);}
const JSON_TYPE=/^((application|text)\/json|[a-z0-9+._-]+\/[a-z0-9+._-]*\+json)$/;function headKey(item){const text=(value)=>typeof value==='string'&&value!=='';switch(item?.kind){case'style':if(text(item.url)&&text(item.name)){return`style ${item.name}`;}
return text(item.url)?item.url:null;case'script':return text(item.url)?item.url:null;case'link':if(!text(item.url)||!text(item.rel)){return null;}
return text(item.hreflang)?`${item.rel} ${item.url} ${item.hreflang}`:`${item.rel} ${item.url}`;case'meta':if(text(item.name)){return`name ${item.name}`;}
return text(item.property)?`property ${item.property}`:null;case'json':return text(item.type)&&JSON_TYPE.test(item.type)&&text(item.name)?`${item.type} ${item.name}`:null;case'speculationrules':return text(item.name)?`speculationrules ${item.name}`:null;default:return null;}}
function headElement(document,item,key,nonce){let element;let fetches=true;if(item.kind==='meta'){const meta=document.createElement('meta');if(typeof item.name==='string'){meta.name=item.name;}else{meta.setAttribute('property',item.property??'');}
meta.content=item.content??'';element=meta;fetches=false;}else if(item.kind==='json'||item.kind==='speculationrules'){const script=document.createElement('script');script.type=item.kind==='json'?(item.type??''):item.kind;script.text=trustedData(document,item.content??'');element=script;fetches=item.kind!=='json';}else{const url=item.url??'';if(!isWebUrl(document,url)){console.error(`Bails: the head item ${url} is not of the web`);return null;}
if(item.kind==='script'){const script=document.createElement('script');if(item.classic!==true){script.type='module';}
script.async=item.async===true;script.defer=item.defer===true;script.src=trustedScriptUrl(document,url);element=script;}else if(item.kind==='style'||item.kind==='link'){const link=document.createElement('link');link.rel=item.kind==='style'?'stylesheet':(item.rel??'');link.href=url;if(typeof item.as==='string'){link.setAttribute('as',item.as);}
for(const name of['hreflang','type','title','sizes']){const value=item[name];if(item.kind==='link'&&typeof value==='string'){link.setAttribute(name,value);}}
fetches=item.kind==='style'||item.rel==='preload'||item.rel==='modulepreload';element=link;}else{return null;}}
if(typeof item.media==='string'){element.setAttribute('media',item.media);}
if(typeof item.integrity==='string'){element.setAttribute('integrity',item.integrity);}
if(typeof item.crossorigin==='string'){element.setAttribute('crossorigin',item.crossorigin);}
element.setAttribute(HEAD_ATTRIBUTE,key);if(fetches&&nonce!==''){element.nonce=nonce;}
return element;}
function changes(item,old){if(item.keep===true){return false;}
if(item.kind==='meta'){return!/^bails-/i.test(item.name??'')&&old.localName==='meta'&&old.getAttribute('content')!==(item.content??'');}
return item.kind==='style'&&typeof item.name==='string'&&item.name!==''&&old.getAttribute('href')!==item.url;}
function swapped(old,element,key,url){const done=loaded(element,url);element.addEventListener('load',()=>{if(!element.isConnected){return;}
for(const other of element.ownerDocument.querySelectorAll(`link[${HEAD_ATTRIBUTE}]`)){if(other===element){break;}
if(other.getAttribute(HEAD_ATTRIBUTE)===key){other.remove();other.dispatchEvent(new Event('load'));}}},{once:true});element.addEventListener('error',()=>element.remove(),{once:true});old.after(element);return done;}
function loaded(element,url,signal,lost){return new Promise((resolve)=>{element.addEventListener('load',()=>resolve(),{once:true,signal});element.addEventListener('error',()=>{const again=lost?.again(element);if(again){void again.then(()=>resolve());return;}
console.error(`Bails: ${url} did not load`);resolve();},{once:true,signal});});}
function mayLoadAgain(window){try{const storage=window.sessionStorage;const now=Date.now();const then=Number(storage.getItem(REFUSED_KEY));if(then>0&&now-then<REFUSED_WAIT){return false;}
storage.setItem(REFUSED_KEY,String(now));return true;}catch{return false;}}
function isProtocolRelative(url){let start='';for(const character of url){if(character==='\t'||character==='\n'||character==='\r'||(start===''&&character<=' ')){continue;}
start+=character;if(start.length===2){break;}}
return start==='//'||start==='/\\'||start==='\\/'||start==='\\\\';}
function webUrl(url,base){try{const whole=new URL(url,base);return whole.protocol==='https:'||whole.protocol==='http:'?whole:null;}catch{return null;}}
function sendNoReferrer(document){const meta=document.createElement('meta');meta.name='referrer';meta.content='no-referrer';document.head.append(meta);}
function sameOrigin(window,url){try{const whole=new URL(url,window.location.href);return whole.origin===window.location.origin?whole.href:null;}catch{return null;}}
function meta(document,name){return document.querySelector(`meta[name="${name}"]`)?.getAttribute('content')??'';}
function keepVersion(document,state){for(const input of document.querySelectorAll(`input[type="hidden"][name="${STATE_FIELD}"]`)){input.value=state;}
const link=new RegExp(`[?&]${EVENT_PARAM}=[^&#]*${LINK_KEY_SEPARATOR}`);const version=new RegExp(`([?&]${STATE_PARAM}=)[^&#]*`);for(const element of document.querySelectorAll(`a[href][${EVENT_ATTRIBUTE_PREFIX}click]`)){const href=element.getAttribute('href');if(link.test(href)&&version.test(href)){element.setAttribute('href',href.replace(version,(_,start)=>start+queryValue(state)));}}}
const RESOURCE_LINK=new RegExp(`[?&]${RESOURCE_PARAM}=[^&#]+&${STATE_PARAM}=[^&#]*(?:#|$)`);const STATED=new WeakSet();function addState(target){const link=target.closest('a[href]');const href=link?.getAttribute('href');if(!link||!href||!isSameOrigin(link.ownerDocument,href)){return;}
const version=new RegExp(`&${STATE_PARAM}=[^&#]*`);if(RESOURCE_LINK.test(href)){const shown=versionOf(meta(link.ownerDocument,STATE_FIELD));if(shown!==''){link.setAttribute('href',withState(href.replace(version,''),shown));}
return;}
if(linkEventUrl(href)===null){return;}
if(!STATED.has(link)&&new RegExp(`[?&]${STATE_PARAM}=`).test(href)){return;}
const state=meta(link.ownerDocument,STATE_FIELD);if(state!==''){link.setAttribute('href',withState(href.replace(version,''),state));STATED.add(link);}}
function versionOf(state){const end=state.lastIndexOf('~');return end<0?state:state.slice(0,end);}
function withState(url,state){const end=url.indexOf('#');const[start,hash]=end<0?[url,'']:[url.slice(0,end),url.slice(end)];return`${start}${start.includes('?') ? '&' : '?'}${STATE_PARAM}=${queryValue(state)}${hash}`;}
function queryValue(text){let value='';for(const byte of new TextEncoder().encode(text)){const char=String.fromCharCode(byte);value+=byte<0x20||byte>=0x7f||' "#%&+<=>`'.includes(char)
?`%${byte.toString(16).toUpperCase().padStart(2, '0')}`
:char;}
return value;}
function setMeta(document,name,content){let element=document.querySelector(`meta[name="${name}"]`);if(!element){element=document.createElement('meta');element.setAttribute('name',name);(document.head??document.documentElement).append(element);}
element.setAttribute('content',content);}
function progressBars(form){if(!form){return[];}
return[...form.querySelectorAll(`[${UPLOAD_PROGRESS_ATTRIBUTE}]`)].filter((element)=>element.localName==='progress');}
function showBars(bars){for(const bar of bars){bar.removeAttribute('value');bar.hidden=false;}}
function fillBars(bars,loaded,total){if(total<=0){return;}
for(const bar of bars){bar.max=total;bar.value=Math.min(loaded,total);}}
function hideBars(bars){for(const bar of bars){bar.hidden=true;bar.removeAttribute('value');}}
function bodyOf(document,fields,[state,token,tab]){const files=fields.some(([,value])=>typeof value!=='string');const window=document.defaultView;const body=files?(window?new window.FormData():new FormData()):new URLSearchParams();body.append(STATE_FIELD,state);body.append(TOKEN_FIELD,token);if(tab!==''){body.append(TAB_FIELD,tab);}
const focused=saveFocus(document)?.element.id??'';if(focused!==''&&focused.length<=FOCUS_ID_LIMIT){body.append(FOCUS_FIELD,focused);}
for(const[name,value]of fields){if(body instanceof URLSearchParams){body.append(name,value);}else{body.append(name,value);}}
return body;}
function uploadShown(request){return request.source.isConnected&&(request.form===null||request.form.isConnected);}
function hasFiles(request){return request.attrs.ep.some((field)=>isBlob(field.value));}
function isJson(response){const type=response.headers.get('Content-Type')??'';return type.split(';')[0].trim().toLowerCase()==='application/json';}
function isAnswer(answer){return typeof answer==='object'&&answer!==null&&(answer).v===PROTOCOL_VERSION;}
function list(value){return Array.isArray(value)?(value):[];}
function ofKind(was,now){const type=(element)=>(element).type;return was===now||(was.localName===now.localName&&type(was)===type(now));}
function saveFocus(document){const element=document.activeElement;if(!element||element===document.body||element===document.documentElement){return null;}
const input=element;let start=null;let end=null;try{start=typeof input.selectionStart==='number'?input.selectionStart:null;end=typeof input.selectionEnd==='number'?input.selectionEnd:null;}catch{}
return{element,start,end};}
function restoreFocus(document,focus){if(!focus){return;}
const element=focus.element.isConnected
?focus.element
:focus.element.id
?document.getElementById(focus.element.id)
:null;if(!element){return;}
if(document.activeElement!==element){(element).focus({preventScroll:true});}
const caret=focus.start!==null&&focus.end!==null&&ofKind(focus.element,element);if(caret&&document.activeElement===element){const length=(element).value.length;try{(element).setSelectionRange(Math.min(focus.start,length),Math.min(focus.end,length));}catch{}}}
function headersOf(text){const headers=new Headers();for(const line of text.trim().split(/[\r\n]+/)){const colon=line.indexOf(':');if(colon>0){try{headers.append(line.slice(0,colon).trim(),line.slice(colon+1).trim());}catch{}}}
return headers;}
const EMPTY=new Set([101,103,204,205,304]);function xhrUpload(window){return(url,init,progress)=>new Promise((resolve,reject)=>{const signal=init.signal;const aborted=()=>new window.DOMException('The upload was aborted','AbortError');if(signal?.aborted){reject(aborted());return;}
const xhr=new window.XMLHttpRequest();xhr.open(init.method??'POST',url);xhr.withCredentials=init.credentials==='include';for(const[name,value]of new Headers(init.headers)){xhr.setRequestHeader(name,value);}
let total=0;let told=-1;const tell=(loaded)=>{if(loaded!==told){told=loaded;progress(loaded,total);}};xhr.upload.addEventListener('progress',(event)=>{total=event.lengthComputable?event.total:0;tell(event.loaded);});xhr.upload.addEventListener('load',()=>{if(total>0){tell(total);}});const abort=()=>xhr.abort();signal?.addEventListener('abort',abort,{once:true});const settle=()=>signal?.removeEventListener('abort',abort);xhr.addEventListener('load',()=>{settle();const status=xhr.status;const body=EMPTY.has(status)?null:xhr.responseText;try{resolve(new window.Response(body,{status,statusText:xhr.statusText,headers:headersOf(xhr.getAllResponseHeaders())}));}catch(error){reject(error);}});xhr.addEventListener('error',()=>{settle();reject(new TypeError('the upload failed'));});xhr.addEventListener('timeout',()=>{settle();reject(new TypeError('the upload timed out'));});xhr.addEventListener('abort',()=>{settle();reject(aborted());});xhr.send(init.body);});}
const nonce=(document.currentScript)?.nonce??'';if(!window.Bails){const client=new Client({nonce,window,fetch:(url,init)=>window.fetch(url,init),upload:xhrUpload(window),assign:(url)=>window.location.assign(url),replace:(url)=>window.location.replace(url),reload:()=>window.location.reload(),events:(url)=>new EventSource(url),socket:(url)=>new WebSocket(url),save:(blob,name)=>saveBlob(window,blob,name),open:(url)=>openWindow(window,url)});client.listen();window.Bails=client.api();}
})();
