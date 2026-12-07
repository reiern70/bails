/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/uploader.ts by widgets/scripts/build.mjs. Apache-2.0. */
const FIELD='data-antilia-upload';const TUS='1.0.0';const ERROR_HEADER='antilia-upload-error';const AT_ONCE=3;const MOST_TRIES=6;const LONGEST_WAIT=30;const MOST_REMEMBERED=20;const STORAGE='antilia-upload:';const REMEMBERED_FOR=60*60*1000;const PICKER_OVER='antilia-file-picker-over';const UNITS=['byte','kilobyte','megabyte','gigabyte','terabyte'];const fields=new Map();function fill(text,args){return text.split(/\{(\d+)\}/).map((part,index)=>(index%2===1?(args[Number(part)]??`{${part}}`):part)).join('');}
function text(field,name,...args){return fill(field.texts.get(name)??'',args);}
function refusal(field,key){return key===null?null:(field.errors.get(key)??null);}
function size(field,bytes){let value=bytes;let unit=0;while(value>=1024&&unit<UNITS.length-1){value/=1024;unit+=1;}
const digits=unit===0||value>=10?0:1;return format(field.locale,{style:'unit',unit:UNITS[unit],unitDisplay:'short',maximumFractionDigits:digits},value,);}
function duration(field,seconds){const whole=Math.max(1,Math.round(seconds));const[unit,value]=whole<60
?['second',whole]
:whole<3600
?['minute',Math.round(whole/60)]
:['hour',Math.round(whole/360)/10];return format(field.locale,{style:'unit',unit,unitDisplay:'short',maximumFractionDigits:1},value);}
function format(locale,options,value){try{return new Intl.NumberFormat(locale,options).format(value);}catch{return new Intl.NumberFormat(undefined,options).format(value);}}
function whole(value,fallback){return value!==null&&/^\d{1,16}$/.test(value)?Number(value):fallback;}
function classes(element,names,on){for(const name of names.split(/\s+/).filter((name)=>name!=='')){element.classList.toggle(name,on);}}
function token(){return document.querySelector('meta[name="bails-token"]')?.getAttribute('content')??'';}
function uploadUrl(field,raw){if(raw===null){return null;}
let url;let endpoint;try{endpoint=new URL(field.endpoint,location.href);url=new URL(raw,endpoint);}catch{return null;}
const below=`${endpoint.pathname.replace(/\/$/, '')}/`;const id=url.pathname.slice(below.length);if(url.origin!==location.origin||endpoint.origin!==location.origin||url.search!==''||url.hash!==''||url.username!==''||url.password!==''||!url.pathname.startsWith(below)||!/^[A-Za-z0-9_-]{1,128}$/.test(id)){return null;}
return url.href;}
function send(method,url,headers,body,progress,){const request=new XMLHttpRequest();const answer=new Promise((resolve)=>{request.addEventListener('loadend',()=>resolve({status:request.status,header:(name)=>request.getResponseHeader(name)}),);});request.open(method,url);request.setRequestHeader('Tus-Resumable',TUS);request.setRequestHeader('Bails-Token',token());for(const[name,value]of Object.entries(headers)){request.setRequestHeader(name,value);}
if(progress){request.upload.addEventListener('progress',(event)=>progress(event.loaded));}
request.send(body);return{request,answer};}
function base64(text){let binary='';for(const byte of new TextEncoder().encode(text)){binary+=String.fromCharCode(byte);}
return btoa(binary);}
function fingerprintOf(file){return{name:file.name,size:file.size,type:file.type,modified:file.lastModified};}
function same(a,b){return a.name===b.name&&a.size===b.size&&a.type===b.type&&a.modified===b.modified;}
function remembered(field){let stored;try{stored=JSON.parse(localStorage.getItem(field.storage)??'[]');}catch{stored=[];}
const now=Date.now();const kept=[];for(const entry of Array.isArray(stored)?stored:[]){if(typeof entry!=='object'||entry===null){continue;}
const{url,name,size,type,modified,expires}=entry;const valid=typeof url==='string'&&typeof name==='string'&&name.length<=1024&&typeof size==='number'&&Number.isSafeInteger(size)&&size>=0&&typeof type==='string'&&type.length<=255&&typeof modified==='number'&&typeof expires==='number'&&expires>now&&uploadUrl(field,url)===url;if(valid){kept.push({url,name,size,type,modified,expires});}}
return kept.slice(-MOST_REMEMBERED);}
function keep(field,entries){try{if(entries.length===0){localStorage.removeItem(field.storage);}else{localStorage.setItem(field.storage,JSON.stringify(entries.slice(-MOST_REMEMBERED)));}}catch{}}
function remember(upload){const{field,url}=upload;if(url===null){return;}
const entries=remembered(field).filter((entry)=>entry.url!==url);entries.push({url,...upload.fingerprint,expires:upload.expires});keep(field,entries);}
function forget(upload){const{field,url}=upload;if(url!==null){keep(field,remembered(field).filter((entry)=>entry.url!==url),);}}
function expiry(answer){const told=Date.parse(answer.header('upload-expires')??'');return Number.isNaN(told)?Date.now()+REMEMBERED_FOR:told;}
function part(field,selector){const found=field.template.content.querySelector(selector);if(!found){throw new Error(`antilia-widgets: the upload field has no ${selector} in its template`);}
return found.cloneNode(true);}
function of(upload,selector){return upload.item.querySelector(selector);}
function added(field,fingerprint,file,state){const item=part(field,'li');const upload={field,item,file,fingerprint,url:null,offset:0,going:0,state,request:null,run:0,tries:0,restarted:false,timer:0,expires:0,rate:0,sample:null,};const name=of(upload,'.antilia-resumable-upload-name');if(name){name.textContent=fingerprint.name;}
of(upload,'progress')?.setAttribute('aria-label',fingerprint.name);listen(upload);field.uploads.push(upload);field.list.append(item);return upload;}
function listen(upload){of(upload,'.antilia-resumable-upload-play')?.addEventListener('click',()=>play(upload));of(upload,'.antilia-resumable-upload-pause')?.addEventListener('click',()=>pause(upload));of(upload,'.antilia-resumable-upload-stop')?.addEventListener('click',()=>stop(upload));}
function show(upload,quiet=false){const{field,item,state,fingerprint}=upload;const done=state==='done';const failed=state==='failed'||state==='canceled';const stopped=state==='paused'||state==='offline'||state==='interrupted';item.dataset.state=state;classes(item,field.element.getAttribute('data-item-done')??'',done);classes(item,field.element.getAttribute('data-item-failed')??'',failed);classes(item,field.element.getAttribute('data-item-paused')??'',stopped);const name=fingerprint.name;const sizeText=of(upload,'.antilia-resumable-upload-size');if(sizeText){sizeText.textContent=size(field,fingerprint.size);}
const live=state==='queued'||state==='starting'||state==='uploading'||state==='retrying';const canPlay=(stopped&&(upload.file!==null||state==='interrupted'))||(state==='failed'&&upload.file!==null);const play=of(upload,'.antilia-resumable-upload-play');if(play){const label=upload.file===null&&state==='interrupted'
?text(field,'continue-file',name)
:text(field,'resume',name);play.hidden=!canPlay;play.setAttribute('aria-label',label);play.title=label;play.disabled=field.disabled;}
const pauseButton=of(upload,'.antilia-resumable-upload-pause');if(pauseButton){pauseButton.hidden=!live;pauseButton.setAttribute('aria-label',text(field,'pause',name));pauseButton.title=text(field,'pause',name);pauseButton.disabled=field.disabled;}
const stopButton=of(upload,'.antilia-resumable-upload-stop');if(stopButton){const label=done||failed?text(field,'remove',name):text(field,'cancel',name);stopButton.setAttribute('aria-label',label);stopButton.title=label;stopButton.disabled=field.disabled;}
const sent=Math.min(fingerprint.size,upload.offset+upload.going);const percent=done?100:fingerprint.size===0?0:Math.floor((sent/fingerprint.size)*100);const shown=format(field.locale,{style:'percent',maximumFractionDigits:0},percent/100);const progress=of(upload,'progress');if(progress){progress.value=percent;progress.textContent=shown;}
const label=of(upload,'.antilia-progress-bar-label');if(label){label.textContent=shown;}
const status=of(upload,'.antilia-upload-status');const said=statusOf(upload,sent);if(status){status.textContent=said;classes(status,field.element.getAttribute('data-status-done')??'',done);classes(status,field.element.getAttribute('data-status-failed')??'',failed);}
if(!quiet){announce(field,`${name}: ${said}`);}
update(field);}
function statusOf(upload,sent){const{field,fingerprint}=upload;const amounts=[size(field,sent),size(field,fingerprint.size)];switch(upload.state){case'queued':return text(field,'queued');case'starting':return text(field,'starting');case'uploading':{const parts=[text(field,'sent',...amounts)];if(upload.rate>0){parts.push(text(field,'rate',size(field,upload.rate)));parts.push(text(field,'remaining',duration(field,(fingerprint.size-sent)/upload.rate)));}
return parts.join(' · ');}
case'paused':return text(field,'paused',...amounts);case'retrying':return text(field,'retrying',duration(field,waitOf(upload)));case'offline':return text(field,'disconnected',...amounts);case'interrupted':return text(field,'interrupted',...amounts);case'done':return text(field,'done',size(field,fingerprint.size));case'canceled':return text(field,'canceled');case'failed':return upload.item.dataset.failure??text(field,'failed');}}
function waitOf(upload){return Number(upload.item.dataset.wait??'1');}
function announce(field,words){field.announcer.textContent=words;}
function update(field){const states=field.uploads.map((upload)=>upload.state);const any=(...wanted)=>states.some((state)=>wanted.includes(state));field.list.hidden=field.uploads.length===0;if(any('starting','uploading','retrying')){field.list.setAttribute('aria-busy','true');}else{field.list.removeAttribute('aria-busy');}
field.pauseAll.hidden=!any('queued','starting','uploading','retrying');field.resumeAll.hidden=!field.uploads.some(resumable);field.clear.hidden=!any('done','failed','canceled');field.toolbar.hidden=field.pauseAll.hidden&&field.resumeAll.hidden&&field.clear.hidden;}
function resumable(upload){return['paused','offline','failed'].includes(upload.state)&&upload.file!==null;}
function going(){let count=0;for(const field of fields.values()){count+=field.uploads.filter((upload)=>upload.state==='starting'||upload.state==='uploading').length;}
return count;}
function next(){for(const field of fields.values()){for(const upload of field.uploads){if(going()>=AT_ONCE){return;}
if(upload.state==='queued'){void run(upload);}}}}
function halt(upload){upload.run+=1;window.clearTimeout(upload.timer);upload.timer=0;const request=upload.request;upload.request=null;request?.abort();upload.going=0;upload.sample=null;upload.rate=0;return upload.run;}
function fail(upload,why){halt(upload);forget(upload);upload.url=null;upload.state='failed';upload.item.dataset.failure=why;show(upload);next();}
async function run(upload){const file=upload.file;if(file===null){return;}
const run=halt(upload);const field=upload.field;upload.state=upload.url===null?'starting':'uploading';show(upload);const current=()=>upload.run===run;if(upload.url===null){const grant=field.element.querySelector(':scope > input[type="hidden"][name$=".grant"]')?.value??'';const url=`${field.endpoint}${field.endpoint.includes('?') ? '&' : '?'}grant=${encodeURIComponent(grant)}`;const metadata=`filename ${base64(file.name)},filetype ${base64(file.type || 'application/octet-stream')}`;const sent=send('POST',url,{'Upload-Length':String(file.size),'Upload-Metadata':metadata},null);upload.request=sent.request;const answer=await sent.answer;if(!current()){return;}
upload.request=null;if(answer.status!==201){trouble(upload,answer);return;}
const location=uploadUrl(field,answer.header('location'));if(location===null){fail(upload,text(field,'failed'));return;}
upload.url=location;upload.offset=0;upload.expires=expiry(answer);remember(upload);}else{const sent=send('HEAD',upload.url,{},null);upload.request=sent.request;const answer=await sent.answer;if(!current()){return;}
upload.request=null;if(answer.status!==200){trouble(upload,answer);return;}
const offset=whole(answer.header('upload-offset'),-1);if(offset<0||offset>file.size||whole(answer.header('upload-length'),-1)!==file.size){lost(upload);return;}
upload.offset=offset;upload.expires=expiry(answer);remember(upload);}
upload.state='uploading';show(upload,true);while(upload.offset<file.size){const url=upload.url;if(url===null){return;}
const piece=file.slice(upload.offset,Math.min(file.size,upload.offset+field.chunkSize));const sent=send('PATCH',url,{'Content-Type':'application/offset+octet-stream','Upload-Offset':String(upload.offset)},piece,(bytes)=>{if(current()){progress(upload,bytes);}},);upload.request=sent.request;const answer=await sent.answer;if(!current()){return;}
upload.request=null;upload.going=0;if(answer.status!==204){trouble(upload,answer);return;}
const offset=whole(answer.header('upload-offset'),-1);if(offset<=upload.offset||offset>file.size){lost(upload);return;}
upload.offset=offset;upload.tries=0;upload.expires=expiry(answer);remember(upload);show(upload,true);}
finish(upload);}
function progress(upload,bytes){upload.going=bytes;const now=performance.now();const sent=upload.offset+bytes;const sample=upload.sample;if(sample===null){upload.sample={at:now,bytes:sent};}else if(now-sample.at>=500){const rate=((sent-sample.bytes)*1000)/(now-sample.at);upload.rate=upload.rate===0?rate:upload.rate*0.7+rate*0.3;upload.sample={at:now,bytes:sent};}
show(upload,true);}
function finish(upload){const{field,url}=upload;halt(upload);forget(upload);const id=url===null?'':(new URL(url).pathname.split('/').pop()??'');const input=document.createElement('input');input.type='hidden';input.name=field.native.name;input.value=id;upload.item.append(input);upload.item.dataset.uploadId=id;upload.file=null;upload.state='done';show(upload);next();}
function trouble(upload,answer){const{field}=upload;const status=answer.status;const key=answer.header(ERROR_HEADER);const told=refusal(field,key);if(told!==null&&key!=='antilia-upload-lost'){fail(upload,told);return;}
if(status===404||status===410||key==='antilia-upload-lost'){lost(upload);return;}
if(status===409){upload.tries+=1;if(upload.tries>MOST_TRIES){fail(upload,text(field,'failed'));}else{upload.state='queued';next();}
return;}
if(status!==0&&status!==423&&status<500){fail(upload,text(field,'server-error',String(status)));return;}
if(!navigator.onLine){halt(upload);upload.state='offline';show(upload);announce(field,text(field,'offline'));next();return;}
upload.tries+=1;if(upload.tries>MOST_TRIES){fail(upload,status===0?text(field,'lost'):text(field,'server-error',String(status)));return;}
retry(upload,Math.min(LONGEST_WAIT,2**(upload.tries-1)));}
function retry(upload,seconds){const run=halt(upload);upload.state='retrying';upload.item.dataset.wait=String(seconds);show(upload);next();let left=seconds;const tick=()=>{if(upload.run!==run){return;}
left-=1;if(left<=0){upload.timer=0;upload.state='queued';show(upload,true);next();}else{upload.item.dataset.wait=String(left);show(upload,true);upload.timer=window.setTimeout(tick,1000);}};upload.timer=window.setTimeout(tick,1000);}
function lost(upload){const{field}=upload;if(upload.restarted||upload.file===null){fail(upload,refusal(field,'antilia-upload-lost')??text(field,'lost'));return;}
halt(upload);forget(upload);upload.restarted=true;upload.url=null;upload.offset=0;upload.state='queued';show(upload,true);next();}
function play(upload){if(upload.field.disabled){return;}
if(upload.file===null){if(upload.state==='interrupted'){upload.field.native.click();}
return;}
if(upload.state==='failed'){forget(upload);upload.url=null;upload.offset=0;upload.restarted=false;delete upload.item.dataset.failure;}
upload.tries=0;upload.state='queued';show(upload,true);next();}
function pause(upload){if(upload.field.disabled||!['queued','starting','uploading','retrying'].includes(upload.state)){return;}
const run=halt(upload);upload.state='paused';show(upload);next();const url=upload.url;if(url===null){return;}
void send('HEAD',url,{},null).answer.then((answer)=>{const offset=whole(answer.header('upload-offset'),-1);const still=upload.run===run&&upload.state==='paused';if(still&&answer.status===200&&offset>=0&&offset<=upload.fingerprint.size){upload.offset=offset;upload.expires=expiry(answer);show(upload,true);}});}
function stop(upload){const{field}=upload;if(field.disabled){return;}
const state=upload.state;halt(upload);forget(upload);if(upload.url!==null&&state!=='failed'&&state!=='canceled'){void send('DELETE',upload.url,{},null).answer;}
if(state==='done'||state==='failed'||state==='canceled'){take(upload);}else{upload.url=null;upload.file=null;upload.state='canceled';show(upload);}
next();}
function take(upload){const{field}=upload;upload.item.remove();field.uploads=field.uploads.filter((each)=>each!==upload);update(field);}
function takeFiles(field,files){if(field.disabled||files.length===0){return;}
const rejected=[];for(const file of files){const fingerprint=fingerprintOf(file);const waiting=field.uploads.find((upload)=>upload.state==='interrupted'&&upload.file===null&&same(upload.fingerprint,fingerprint),);if(waiting){waiting.file=file;waiting.state='queued';show(waiting,true);continue;}
if(!accepts(field,file)){rejected.push(file.name);continue;}
const held=field.uploads.filter((upload)=>upload.state!=='failed'&&upload.state!=='canceled').length;const upload=added(field,fingerprint,file,'queued');if(file.size>field.maxSize){fail(upload,text(field,'too-large',size(field,field.maxSize)));}else if(held>=field.maxFiles){fail(upload,refusal(field,'antilia-upload-too-many')??text(field,'failed'));}else{show(upload,true);}}
field.error.hidden=rejected.length===0;field.error.textContent=rejected.map((name)=>text(field,'rejected',name)).join(' ');classes(field.zone,field.element.getAttribute('data-zone-invalid')??'',rejected.length>0);const waiting=field.uploads.some((upload)=>upload.state==='interrupted'&&upload.file===null);if(field.asking?.reason==='recalled'&&!waiting){answered(field);}
next();}
function accepts(field,file){const accept=field.native.accept.trim();if(accept===''){return true;}
const name=file.name.toLowerCase();const type=file.type.toLowerCase();return accept.split(',').map((each)=>each.trim().toLowerCase()).some((each)=>each.startsWith('.')
?name.endsWith(each)
:each.endsWith('/*')
?type.startsWith(each.slice(0,-1))
:type===each,);}
function ask(field,reason,yes,no){const words=part(field,'.antilia-resumable-upload-question-text');words.textContent=text(field,reason);const actions=part(field,'.antilia-resumable-upload-question-actions');for(const[selector,[label,action]]of[['.antilia-resumable-upload-question-resume',yes],['.antilia-resumable-upload-question-cancel',no],]){const button=actions.querySelector(selector);if(button){const span=button.querySelector(':scope > span:last-of-type')??button;span.textContent=label;button.disabled=field.disabled;button.addEventListener('click',action);}}
field.question.replaceChildren(words,actions);field.question.dataset.reason=reason;field.question.hidden=false;field.asking={reason,yes,no};announce(field,words.textContent);}
function answered(field){field.question.hidden=true;field.question.replaceChildren();delete field.question.dataset.reason;field.asking=null;}
async function recall(field){const entries=remembered(field);keep(field,entries);if(entries.length===0){return;}
const answers=await Promise.all(entries.map(async(entry)=>({entry,answer:await send('HEAD',entry.url,{},null).answer})),);const still=[];for(const{entry,answer}of answers){const offset=whole(answer.header('upload-offset'),-1);if(answer.status!==200||offset<0||whole(answer.header('upload-length'),-1)!==entry.size){continue;}
if(field.uploads.some((upload)=>upload.url===entry.url)){continue;}
still.push({...entry,expires:expiry(answer)});const{url,expires,...fingerprint}=entry;const upload=added(field,fingerprint,null,'interrupted');upload.url=url;upload.offset=offset;upload.expires=expires;show(upload,true);}
keep(field,still);if(still.length>0){ask(field,'recalled',[text(field,'continue-uploads'),()=>field.native.click()],[text(field,'discard-uploads'),()=>{for(const upload of field.uploads.filter((each)=>each.state==='interrupted')){stop(upload);take(upload);}
answered(field);},],);}}
function online(){for(const field of fields.values()){const waiting=field.uploads.filter((upload)=>upload.state==='offline');if(waiting.length===0||field.asking?.reason==='recalled'){continue;}
ask(field,'reconnected',[text(field,'resume-uploads'),()=>{answered(field);for(const upload of field.uploads.filter((each)=>each.state==='offline')){play(upload);}},],[text(field,'cancel-uploads'),()=>{answered(field);for(const upload of field.uploads.filter((each)=>each.state==='offline')){stop(upload);}},],);}}
function offline(){for(const field of fields.values()){const held=field.uploads.filter((upload)=>['starting','uploading','retrying'].includes(upload.state));for(const upload of held){halt(upload);upload.state='offline';show(upload,true);}
if(held.length>0){announce(field,text(field,'offline'));}}}
function rendered(field){for(const item of field.list.querySelectorAll(':scope > li[data-upload-id]')){if(field.uploads.some((upload)=>upload.item===item)){continue;}
const name=item.querySelector('.antilia-resumable-upload-name')?.textContent??'';const bytes=whole(item.getAttribute('data-size'),0);const upload={field,item,file:null,fingerprint:{name,size:bytes,type:'',modified:0},url:uploadUrl(field,`${field.endpoint.replace(/\/$/, '')}/${item.dataset.uploadId ?? ''}`),offset:bytes,going:0,state:'done',request:null,run:0,tries:0,restarted:false,timer:0,expires:0,rate:0,sample:null,};listen(upload);field.uploads.push(upload);show(upload,true);}}
function partsOf(element){const find=(selector)=>element.querySelector(selector);const widget=find('.antilia-resumable-upload');const native=find('input.antilia-file-picker-native');const picker=find('.antilia-file-picker');const zone=find('.antilia-file-picker-zone');const error=find('.antilia-file-picker-error');const question=find('.antilia-resumable-upload-question');const toolbar=find('.antilia-resumable-upload-toolbar');const pauseAll=find('.antilia-resumable-upload-pause-all');const resumeAll=find('.antilia-resumable-upload-resume-all');const clear=find('.antilia-resumable-upload-clear');const list=find('.antilia-resumable-upload-list');const announcer=find('.antilia-resumable-upload-announcer');const template=find('.antilia-resumable-upload > template');if(!widget||!native||!picker||!zone||!error||!question||!toolbar||!pauseAll||!resumeAll||!clear||!list||!announcer||!template){return null;}
const choose=find('.antilia-file-picker-choose');return{widget,native,choose,picker,zone,error,question,toolbar,pauseAll,resumeAll,clear,list,announcer,template,};}
function read(field){const{element}=field;field.texts.clear();field.errors.clear();for(const each of field.template.content.querySelectorAll('li[data-text], li[data-error]')){const name=each.getAttribute('data-text');if(name!==null){field.texts.set(name,each.textContent??'');}else{field.errors.set(each.getAttribute('data-error')??'',each.textContent??'');}}
field.maxFiles=whole(element.getAttribute('data-max-files'),1);field.maxSize=whole(element.getAttribute('data-max-size'),Number.MAX_SAFE_INTEGER);field.chunkSize=Math.max(1,whole(element.getAttribute('data-chunk-size'),1024*1024));field.locale=element.getAttribute('data-locale')??document.documentElement.lang;field.disabled=field.native.disabled;}
function takeOver(element){if(fields.has(element)){return;}
const parts=partsOf(element);const endpoint=element.getAttribute(FIELD);if(!parts||!endpoint){return;}
const place=element.getAttribute('data-place')??'';const field={...parts,element,endpoint,texts:new Map(),errors:new Map(),maxFiles:1,maxSize:Number.MAX_SAFE_INTEGER,chunkSize:1024*1024,storage:`${STORAGE}${new URL(endpoint, location.href).href}|${location.pathname}|${place}`,locale:'',disabled:false,uploads:[],asking:null,dragged:0,};fields.set(element,field);read(field);wire(field);rendered(field);update(field);void recall(field);}
function wire(field){const{native,zone}=field;native.tabIndex=-1;native.setAttribute('aria-hidden','true');native.addEventListener('change',()=>{const files=Array.from(native.files??[]);native.value='';takeFiles(field,files);});field.choose?.addEventListener('click',()=>{if(!field.disabled){native.click();}});zone.addEventListener('dragenter',(event)=>dragging(field,event,1));zone.addEventListener('dragover',(event)=>dragging(field,event,0));zone.addEventListener('dragleave',(event)=>dragging(field,event,-1));zone.addEventListener('drop',(event)=>{event.preventDefault();over(field,false);field.dragged=0;takeFiles(field,Array.from(event.dataTransfer?.files??[]));});field.pauseAll.addEventListener('click',()=>{for(const upload of[...field.uploads]){pause(upload);}});field.resumeAll.addEventListener('click',()=>{for(const upload of field.uploads.filter(resumable)){play(upload);}});field.clear.addEventListener('click',()=>{for(const upload of field.uploads.filter((each)=>['done','failed','canceled'].includes(each.state))){stop(upload);}});}
function dragging(field,event,step){if(field.disabled||!event.dataTransfer?.types.includes('Files')){return;}
event.preventDefault();event.dataTransfer.dropEffect='copy';field.dragged=Math.max(0,field.dragged+step);over(field,field.dragged>0);}
function over(field,on){field.picker.classList.toggle(PICKER_OVER,on);classes(field.zone,field.element.getAttribute('data-zone-over')??'',on);}
function start(root){if(root instanceof HTMLElement&&root.hasAttribute(FIELD)){takeOver(root);}
for(const element of root.querySelectorAll(`[${FIELD}]`)){takeOver(element);}
settle();}
function settle(){for(const[element,field]of fields){if(!element.isConnected){for(const upload of field.uploads){halt(upload);}
fields.delete(element);continue;}
if(field.widget.isConnected){continue;}
const parts=partsOf(element);if(!parts){continue;}
Object.assign(field,parts);read(field);wire(field);field.dragged=0;field.uploads=field.uploads.filter((upload)=>upload.state!=='done');for(const upload of field.uploads){field.list.append(upload.item);show(upload,true);}
rendered(field);update(field);const asked=field.asking;if(asked){ask(field,asked.reason,asked.yes,asked.no);}}
next();}
window.addEventListener('online',online);window.addEventListener('offline',offline);const client=window.Bails;if(client){client.onNodeAdded(start);client.Event.subscribe(client.Event.Topic.AJAX_CALL_DONE??'/ajax/call/done',()=>settle());}
start(document);
