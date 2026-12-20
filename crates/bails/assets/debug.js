/* Bails' development aids, built from client/src by client/scripts/build.mjs, served in development mode only. Apache-2.0. */
(()=>{"use strict";
const DEBUG_META='bails-debug';const BAR_CLASS='bails-debug-bar';const SHOWN=4;const HIDDEN='•••';const TOKEN=/([?&](?:s|t|k|mark|c)=)([^&#\s"'<>]*)/g;const LINK_KEY=/([?&]e=[^&#\s"'<>~%]*(?:~|%7[Ee]))([^&#\s"'<>]*)/g;function cut(token){return token.length>SHOWN?`${token.slice(0, SHOWN)}…`:token;}
function cutTokens(text){return text.replace(TOKEN,(_,name,value)=>name+cut(value)).replace(LINK_KEY,(_,event,key)=>event+cut(key));}
function shownFields(attrs){const document=attrs.element.ownerDocument;const form=attrs.f?document.getElementById(attrs.f):attrs.element.closest('form');return attrs.ep.map(({name,value})=>{if(name.startsWith('bails-')){return{name,value:cut(String(value))};}
if(isPassword(form,name)){return{name,value:HIDDEN};}
if(typeof Blob!=='undefined'&&value instanceof Blob){const named=value;return{name,value:`${named.name ?? 'file'} (${formatBytes(value.size)})`};}
return{name,value};});}
function isPassword(form,name){if(!form){return false;}
for(const control of form.querySelectorAll('input')){if(control.type==='password'&&control.name===name){return true;}}
return false;}
function shownAnswer(answer){if(!isObject(answer)){return answer;}
const shown={...answer};for(const key of['state','mark']){if(typeof shown[key]==='string'){shown[key]=cut(shown[key]);}}
for(const key of['url','redirect']){if(typeof shown[key]==='string'){shown[key]=cutTokens(shown[key]);}}
if(Array.isArray(shown.updates)){shown.updates=shown.updates.map((update)=>isObject(update)&&typeof update.html==='string'?{...update,html:`(${update.html.length} characters)`}:update);}
for(const key of['prepend','append']){const calls=shown[key];if(Array.isArray(calls)){shown[key]=calls.map((call)=>isObject(call)&&Array.isArray(call.args)
?{...call,args:call.args.map((arg)=>(typeof arg==='string'?cutTokens(arg):arg))}
:call);}}
if(isObject(shown.download)&&typeof shown.download.url==='string'){shown.download={...shown.download,url:cutTokens(shown.download.url)};}
return shown;}
function summary(answer){if(!isObject(answer)){return'no answer of the protocol';}
if(typeof answer.redirect==='string'){return'redirect';}
if(answer.reload===true){return'reload';}
const count=(key,one,many)=>{const items=answer[key];return Array.isArray(items)&&items.length>0?`${items.length} ${items.length === 1 ? one : many}`:null;};const parts=[count('updates','update','updates'),count('append','call','calls'),isObject(answer.download)?'a download':null].filter((part)=>part!==null);return parts.length>0?parts.join(', '):'nothing to apply';}
function label(attrs){if(attrs.c){return`${attrs.e} #${attrs.c}`;}
const path=componentOf(attrs.u);return`${attrs.e} ${path ? `of ${path}` : 'of the page'}`;}
function componentOf(url){const query=url.indexOf('?');if(query<0){return null;}
for(const pair of url.slice(query+1).split('&')){if(pair.startsWith('e=')){const event=decodeURIComponent(pair.slice(2)).split('~')[0]??'';const dot=event.lastIndexOf('.');return dot>0?event.slice(0,dot):null;}}
return null;}
function startLog(events,console){const{Topic}=events;events.subscribe(Topic.AJAX_CALL_BEFORE_SEND,(_,attrs)=>{console.groupCollapsed(`Bails ▸ ${label(attrs)} → ${cutTokens(attrs.u)}${attrs.socket ? ' (socket)' : ''}`);console.log('fields',shownFields(attrs));console.groupEnd();});events.subscribe(Topic.AJAX_CALL_SUCCESS,(_,attrs,answer,status)=>{console.groupCollapsed(`Bails ◂ ${status} ${label(attrs)}: ${summary(answer)}`);console.log('answer',shownAnswer(answer));console.groupEnd();});events.subscribe(Topic.AJAX_CALL_FAILURE,(_,attrs,error,status)=>{console.warn(`Bails ◂ ${status || 'no answer'} ${label(attrs)} failed: ${cutTokens(String(error))}`);});console.info('Bails: the Ajax calls are logged here (client_log, in development mode only)');}
function formatBytes(bytes){if(bytes<1024){return`${bytes} B`;}
if(bytes<1024*1024){return`${(bytes / 1024).toFixed(1)} KiB`;}
return`${(bytes / (1024 * 1024)).toFixed(1)} MiB`;}
function sizesOf(value){if(!isObject(value)){return null;}
const read=(key)=>{const number=typeof value[key]==='string'?Number(value[key]):value[key];return typeof number==='number'&&Number.isSafeInteger(number)&&number>=0?number:null;};const[state,session,version]=[read('state'),read('session'),read('version')];return state===null||session===null||version===null?null:{state,session,version};}
function figuresOf(value){let figures=value;if(typeof value==='string'){try{figures=JSON.parse(value);}catch{return[];}}
return Array.isArray(figures)
?figures.filter((figure)=>isObject(figure)&&typeof figure.name==='string'&&typeof figure.value==='string')
:[];}
class Bar{element;#sizes;constructor(document){this.element=document.createElement('div');this.element.className=BAR_CLASS;this.element.setAttribute('aria-label','Bails debug bar');const title=document.createElement('strong');title.textContent='Bails';this.#sizes=document.createElement('span');const hide=document.createElement('button');hide.type='button';hide.textContent='×';hide.title='Hide the debug bar';hide.setAttribute('aria-label','Hide the debug bar');hide.addEventListener('click',()=>this.element.remove());this.element.append(title,this.#sizes,hide);}
show(sizes,figures=[]){const shown=[`state ${formatBytes(sizes.state)}`,`session ${formatBytes(sizes.session)}`,`version ${sizes.version}`];this.#sizes.textContent=[...shown,...figures.map(({name,value})=>`${name} ${value}`)].join(' · ');}}
function startBar(document,events,sizes,figures=[]){const bar=new Bar(document);if(sizes){bar.show(sizes,figures);}
events.subscribe(events.Topic.AJAX_CALL_SUCCESS,(_,_attrs,answer)=>{if(!isObject(answer)){return;}
const debug=sizesOf(answer.debug);if(debug){bar.show(debug,figuresOf(answer.figures));}});const place=()=>{document.body.append(bar.element);};if(document.body){place();}else{document.addEventListener('DOMContentLoaded',place,{once:true});}
return bar;}
const STARTED=Symbol.for('bails-debug-started');function startDebug(window){const document=window.document;const meta=document.querySelector(`meta[name="${DEBUG_META}"]`);const marked=window;if(!meta||marked[STARTED]){return;}
const events=window.Bails?.Event;if(!events){console.warn("Bails: the development aids need the client, whose script comes before theirs");return;}
marked[STARTED]=true;const aids=new Set((meta.getAttribute('content')??'').split(/\s+/));if(aids.has('log')){startLog(events,console);}
if(aids.has('bar')){const sizes=sizesOf({state:meta.getAttribute('data-state'),session:meta.getAttribute('data-session'),version:meta.getAttribute('data-version')});startBar(document,events,sizes,figuresOf(meta.getAttribute('data-figures')));}}
function isObject(value){return typeof value==='object'&&value!==null;}
startDebug(window);
})();
