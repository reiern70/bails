/* Bails' development aids, built from client/src by client/scripts/build.mjs, served in development mode only. Apache-2.0. */
(()=>{"use strict";
const PANEL_CLASS='bails-debug-panel';const MARK_CLASS='bails-debug-mark';const PICK_CLASS='bails-debug-pick';const PATH_ATTRIBUTE='bails:path';function renderOf(value){let render=value;if(typeof value==='string'){try{render=JSON.parse(value);}catch{return null;}}
const{components,left_out:leftOut}=(render??{});if(!Array.isArray(components)){return null;}
return{components:components.filter(isRendered),leftOut:isCount(leftOut)?leftOut:0};}
function isCount(value){return typeof value==='number'&&Number.isSafeInteger(value)&&value>=0;}
function isRendered(value){const{path,type,location,visible,enabled,time,own}=(value??{});return([path,type,location].every((text)=>typeof text==='string')&&typeof visible==='boolean'&&typeof enabled==='boolean'&&isCount(time)&&isCount(own));}
function isInside(path,around){return path!==around&&(around===''||path.startsWith(`${around}:`));}
function merged(page,rendered){const next=[...page];for(let from=0;from<rendered.length;){const{path}=rendered[from];let to=from+1;while(to<rendered.length&&isInside(rendered[to].path,path)){to++;}
const endOf=(at)=>{let end=at+1;while(end<next.length&&isInside(next[end].path,next[at].path)){end++;}
return end;};let at=next.findIndex((component)=>component.path===path);let count=0;if(at>=0){count=endOf(at)-at;}else{const around=next.reduce((nearest,component,index)=>isInside(path,component.path)&&(nearest<0||component.path.length>next[nearest].path.length)?index:nearest,-1);at=around<0?next.length:endOf(around);}
next.splice(at,count,...rendered.slice(from,to));from=to;}
return next;}
const MAX_TYPE=60;function shortType(name){const short=name.replace(/(?:[\w#]+::)+(?=[\w{])/g,'');return short.length>MAX_TYPE?`${short.slice(0, MAX_TYPE)}…`:short;}
function formatTime(micros){return micros<1000?`${micros} µs`:`${(micros / 1000).toFixed(2)} ms`;}
function elementsOf(document,path){const all=[...document.getElementsByTagName('*')].filter((element)=>element.hasAttribute(PATH_ATTRIBUTE));const pathOf=(element)=>element.getAttribute(PATH_ATTRIBUTE)??'';const own=all.filter((element)=>pathOf(element)===path);if(own.length>0){return own;}
const inside=new Set(all.filter((element)=>isInside(pathOf(element),path)));return[...inside].filter((element)=>{for(let around=element.parentElement;around;around=around.parentElement){if(inside.has(around)){return false;}}
return true;});}
class Inspector{toggle;panel;#document;#views=new Map();#pick;#note;#rows;#shield;#page;#last;#view='tree';constructor(document,render){this.#document=document;this.#page=render.components;this.#last=render;this.toggle=this.#button('Components',"Show the page's components",()=>this.#open(this.panel.hidden!==false));this.toggle.setAttribute('aria-expanded','false');this.panel=document.createElement('div');this.panel.className=PANEL_CLASS;this.panel.hidden=true;this.panel.setAttribute('role','region');this.panel.setAttribute('aria-label',"The page's components");const tools=document.createElement('div');const views=[['tree','Tree',"The page's components, as they are in one another"],['time','Slowest','What rendered last, the slowest first, with the components inside each'],['own','Slowest alone','What rendered last, the slowest first, without the components inside each']];for(const[view,text,title]of views){const button=this.#button(text,title,()=>this.#show(view));this.#views.set(view,button);tools.append(button);}
this.#pick=this.#button('Pick','Pick an element of the page to find its component; Escape stops',()=>this.#picking(!this.#shield.isConnected));this.#pick.setAttribute('aria-pressed','false');this.#note=document.createElement('small');tools.append(this.#pick,this.#note);const table=document.createElement('table');const head=document.createElement('thead');head.append(this.#row('th',['component','type','template','time','alone','']));this.#rows=document.createElement('tbody');table.append(head,this.#rows);this.panel.append(tools,table);this.#shield=document.createElement('div');this.#shield.className=PICK_CLASS;this.#shield.addEventListener('mousemove',(event)=>this.#mark(this.#at(event)));this.#shield.addEventListener('click',(event)=>{const path=this.#at(event);this.#picking(false);if(path!==null){this.#reveal(path);}});}
update(render){this.#page=merged(this.#page,render.components);this.#last=render;if(!this.panel.hidden){this.#show(this.#view);}}
stop(){this.#picking(false);this.#mark(null);}
#button(text,title,click){const button=this.#document.createElement('button');button.type='button';button.textContent=text;button.title=title;button.addEventListener('click',click);return button;}
#row(cell,texts){const row=this.#document.createElement('tr');for(const text of texts){const element=this.#document.createElement(cell);element.textContent=text;row.append(element);}
return row;}
#open(open){this.stop();this.panel.hidden=!open;this.toggle.setAttribute('aria-expanded',String(open));if(open){this.#show(this.#view);}}
#show(view){this.#view=view;this.#mark(null);for(const[other,button]of this.#views){button.setAttribute('aria-pressed',String(other===view));}
const{components,leftOut}=this.#last;this.#note.textContent=leftOut>0?`the last render left out its ${leftOut} fastest`:'';const shown=view==='tree'?this.#page:[...components].sort((one,other)=>other[view]-one[view]);const last=new Set(components);this.#rows.replaceChildren(...shown.map((component)=>this.#component(component,last.has(component))));}
#component(component,latest){const{path,type,location,visible,enabled,time,own}=component;const state=[visible?'':'hidden',enabled?'':'disabled'].filter(Boolean).join(', ');const row=this.#row('td',['',shortType(type),location,formatTime(time),formatTime(own),state]);const segments=path===''?[]:path.split(':');const name=this.#button(this.#view==='tree'?(segments.at(-1)??'page'):path||'page',path||'The page',()=>elementsOf(this.#document,path)[0]?.scrollIntoView({block:'center'}));row.cells[0].append(this.#view==='tree'?'  '.repeat(segments.length):'',name);row.cells[1].title=type;row.classList.toggle('bails-debug-latest',latest);row.classList.toggle('bails-debug-off',!visible);row.dataset.path=path;row.addEventListener('mouseenter',()=>this.#mark(path));row.addEventListener('mouseleave',()=>this.#mark(null));name.addEventListener('focus',()=>this.#mark(path));name.addEventListener('blur',()=>this.#mark(null));return row;}
#mark(path){const marked=new Set(path===null?[]:elementsOf(this.#document,path));for(const element of this.#document.querySelectorAll(`.${MARK_CLASS}`)){if(!marked.has(element)){element.classList.remove(MARK_CLASS);if(element.classList.length===0){element.removeAttribute('class');}}}
for(const element of marked){element.classList.add(MARK_CLASS);}}
#picking(picking){if(picking===this.#shield.isConnected){return;}
this.panel.hidden=picking;this.#pick.setAttribute('aria-pressed',String(picking));if(picking){this.panel.after(this.#shield);this.#document.addEventListener('keydown',this.#escape,true);}else{this.#shield.remove();this.#document.removeEventListener('keydown',this.#escape,true);this.#show(this.#view);}}
#escape=(event)=>{if(event.key==='Escape'){event.preventDefault();event.stopPropagation();this.#picking(false);}};#at({clientX,clientY}){const under=this.#document.elementsFromPoint(clientX,clientY).find((element)=>!this.#shield.parentElement?.contains(element));const known=new Set(this.#page.map(({path})=>path));for(let element=under??null;element;element=element.parentElement){const path=element.getAttribute(PATH_ATTRIBUTE);if(path!==null&&known.has(path)){return path;}}
return null;}
#reveal(path){this.#show('tree');for(const row of this.#rows.children){if(row instanceof this.#document.defaultView.HTMLElement&&row.dataset.path===path){row.scrollIntoView({block:'center'});row.querySelector('button')?.focus();}}}}
const DEBUG_META='bails-debug';const BAR_CLASS='bails-debug-bar';const SHOWN=4;const HIDDEN='•••';const TOKEN=/([?&](?:s|t|k|mark|c)=)([^&#\s"'<>]*)/g;const LINK_KEY=/([?&]e=[^&#\s"'<>~%]*(?:~|%7[Ee]))([^&#\s"'<>]*)/g;function cut(token){return token.length>SHOWN?`${token.slice(0, SHOWN)}…`:token;}
function cutTokens(text){return text.replace(TOKEN,(_,name,value)=>name+cut(value)).replace(LINK_KEY,(_,event,key)=>event+cut(key));}
function shownFields(attrs){const document=attrs.element.ownerDocument;const form=attrs.f?document.getElementById(attrs.f):attrs.element.closest('form');return attrs.ep.map(({name,value})=>{if(name.startsWith('bails-')){return{name,value:cut(String(value))};}
if(isPassword(form,name)||isPassword(attrs.element,name)){return{name,value:HIDDEN};}
if(typeof Blob!=='undefined'&&value instanceof Blob){const named=value;return{name,value:`${named.name ?? 'file'} (${formatBytes(value.size)})`};}
return{name,value};});}
function isPassword(around,name){if(!around){return false;}
for(const control of[around,...around.querySelectorAll('input')]){if(control.localName==='input'&&control.type==='password'&&control.name===name){return true;}}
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
function startLog(events,console){const{Topic}=events;events.subscribe(Topic.AJAX_CALL_QUEUED,(_,attrs,channel)=>{console.log(`Bails ▸ ${label(attrs)} waits${channel === '' ? '' : ` in the channel ${channel}`}`);});events.subscribe(Topic.AJAX_CALL_DROPPED,(_,attrs,reason)=>{console.log(`Bails ▸ ${label(attrs)} is dropped: ${reason}`);});events.subscribe(Topic.AJAX_CALL_BEFORE_SEND,(_,attrs)=>{console.groupCollapsed(`Bails ▸ ${label(attrs)} → ${cutTokens(attrs.u)}${attrs.socket ? ' (socket)' : ''}`);console.log('fields',shownFields(attrs));console.groupEnd();});events.subscribe(Topic.AJAX_CALL_SUCCESS,(_,attrs,answer,status)=>{console.groupCollapsed(`Bails ◂ ${status} ${label(attrs)}: ${summary(answer)}`);console.log('answer',shownAnswer(answer));console.groupEnd();});events.subscribe(Topic.AJAX_CALL_FAILURE,(_,attrs,error,status)=>{console.warn(`Bails ◂ ${status || 'no answer'} ${label(attrs)} failed: ${cutTokens(String(error))}`);});console.info('Bails: the Ajax calls are logged here (client_log, in development mode only)');}
function formatBytes(bytes){if(bytes<1024){return`${bytes} B`;}
if(bytes<1024*1024){return`${(bytes / 1024).toFixed(1)} KiB`;}
return`${(bytes / (1024 * 1024)).toFixed(1)} MiB`;}
function sizesOf(value){if(!isObject(value)){return null;}
const read=(key)=>{const number=typeof value[key]==='string'?Number(value[key]):value[key];return typeof number==='number'&&Number.isSafeInteger(number)&&number>=0?number:null;};const[state,session,version]=[read('state'),read('session'),read('version')];return state===null||session===null||version===null?null:{state,session,version};}
function figuresOf(value){let figures=value;if(typeof value==='string'){try{figures=JSON.parse(value);}catch{return[];}}
return Array.isArray(figures)
?figures.filter((figure)=>isObject(figure)&&typeof figure.name==='string'&&typeof figure.value==='string')
:[];}
class Bar{element;#sizes;#inspector;constructor(document,render=null){this.#inspector=render&&new Inspector(document,render);this.element=document.createElement('div');this.element.className=BAR_CLASS;this.element.setAttribute('aria-label','Bails debug bar');const title=document.createElement('strong');title.textContent='Bails';this.#sizes=document.createElement('span');const hide=document.createElement('button');hide.type='button';hide.textContent='×';hide.title='Hide the debug bar';hide.setAttribute('aria-label','Hide the debug bar');hide.addEventListener('click',()=>{this.#inspector?.stop();this.element.remove();});this.element.append(title,this.#sizes,...(this.#inspector?[this.#inspector.toggle,hide,this.#inspector.panel]:[hide]));}
show(sizes,figures=[]){const shown=[`state ${formatBytes(sizes.state)}`,`session ${formatBytes(sizes.session)}`,`version ${sizes.version}`];this.#sizes.textContent=[...shown,...figures.map(({name,value})=>`${name} ${value}`)].join(' · ');}
rendered(render){this.#inspector?.update(render);}}
function startBar(document,events,sizes,figures=[],render=null){const bar=new Bar(document,render);const rendered=(answer)=>{const render=renderOf(answer.rendered);if(render){bar.rendered(render);}};if(sizes){bar.show(sizes,figures);}
events.subscribe(events.Topic.AJAX_CALL_SUCCESS,(_,_attrs,answer)=>{if(!isObject(answer)){return;}
const debug=sizesOf(answer.debug);if(debug){bar.show(debug,figuresOf(answer.figures));}
rendered(answer);});events.subscribe(events.Topic.LAZY_SUCCESS,(_,answer)=>{if(isObject(answer)){rendered(answer);}});const place=()=>{document.body.append(bar.element);};if(document.body){place();}else{document.addEventListener('DOMContentLoaded',place,{once:true});}
return bar;}
const STARTED=Symbol.for('bails-debug-started');function startDebug(window){const document=window.document;const meta=document.querySelector(`meta[name="${DEBUG_META}"]`);const marked=window;if(!meta||marked[STARTED]){return;}
const events=window.Bails?.Event;if(!events){console.warn("Bails: the development aids need the client, whose script comes before theirs");return;}
marked[STARTED]=true;const aids=new Set((meta.getAttribute('content')??'').split(/\s+/));if(aids.has('log')){startLog(events,console);}
if(aids.has('bar')){const sizes=sizesOf({state:meta.getAttribute('data-state'),session:meta.getAttribute('data-session'),version:meta.getAttribute('data-version')});startBar(document,events,sizes,figuresOf(meta.getAttribute('data-figures')),renderOf(meta.getAttribute('data-rendered')));}}
function isObject(value){return typeof value==='object'&&value!==null;}
startDebug(window);
})();
