/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/dropdown.ts by widgets/scripts/build.mjs. Apache-2.0. */
const{CHIP,CHIP_MORE,CHIP_REMOVE,CHIP_TEXT,PAGE,changed,chipped,copied,fill,fold,follow,marked,named,place,printable,set,settled,shown,stepped}=(()=>{const ACTIVE_CLASS='data-active-class';const MARGIN=8;const GAP=4;const CHIP='antilia-chip';const CHIP_TEXT='antilia-chip-text';const CHIP_REMOVE='antilia-chip-remove';const CHIP_MORE='antilia-chip-more';const PAGE=10;function set(element,name,value){if(value===null){if(element.hasAttribute(name)){element.removeAttribute(name);}}else if(element.getAttribute(name)!==value){element.setAttribute(name,value);}}
function style(element,name,value){if(value===null){if(element.style.getPropertyValue(name)!==''){element.style.removeProperty(name);}}else if(element.style.getPropertyValue(name)!==value){element.style.setProperty(name,value);}
if(element.style.length===0&&element.hasAttribute('style')){element.removeAttribute('style');}}
function toggleClasses(element,classes,on){for(const name of classes){if(element.classList.contains(name)!==on){element.classList.toggle(name,on);}}}
function fold(text){return text.normalize('NFD').replace(/\p{M}/gu,'').toLocaleLowerCase();}
function fill(text,value){return text.replace('{0}',()=>value);}
function copied(template,at){const part=template?.content.children[at];return part instanceof HTMLElement?(document.importNode(part,true)):null;}
function chipped(chip,label,remove){const text=chip.querySelector(`.${CHIP_TEXT}`);if(text){text.textContent=label;}
const x=chip.querySelector(`.${CHIP_REMOVE}`);if(x){x.setAttribute('aria-label',fill(remove,label));x.setAttribute('title',fill(remove,label));}}
function named(labels,host,elements){if(labels.length===0){return;}
if(labels.every((label)=>label.id!==''&&!label.contains(host))){const ids=labels.map((label)=>label.id).join(' ');for(const element of elements){set(element,'aria-labelledby',ids);set(element,'aria-label',null);}
return;}
const text=labels.map((label)=>ownText(label,host)).filter((text)=>text!=='').join(' ');for(const element of elements){if(!element.hasAttribute('aria-labelledby')&&text!==''){set(element,'aria-label',text);}}}
function ownText(label,host){const walker=document.createTreeWalker(label,NodeFilter.SHOW_TEXT);const texts=[];for(let node=walker.nextNode();node;node=walker.nextNode()){if(!host.contains(node)){texts.push(node.textContent??'');}}
return texts.join('').replace(/\s+/g,' ').trim();}
function place(field,menu,list){const button=field.getBoundingClientRect();style(menu,'min-width',`${button.width}px`);style(list,'max-height',null);let box=menu.getBoundingClientRect();const below=window.innerHeight-button.bottom-GAP-MARGIN;const above=button.top-GAP-MARGIN;const up=box.height>below&&above>below;const room=up?above:below;if(box.height>room&&list.clientHeight>0){style(list,'max-height',`${Math.max(list.clientHeight - (box.height - room), 0)}px`);box=menu.getBoundingClientRect();}
const top=up?button.top-GAP-box.height:button.bottom+GAP;const left=Math.max(MARGIN,Math.min(button.left,window.innerWidth-MARGIN-box.width));style(menu,'left',`${left}px`);style(menu,'top',`${top}px`);}
function shown(field,menu,list,open){if(open){if(menu.hidden){menu.hidden=false;}
if(menu.hasAttribute('popover')&&!menu.matches(':popover-open')){menu.showPopover();}
place(field,menu,list);return;}
if(menu.hasAttribute('popover')&&menu.matches(':popover-open')){menu.hidePopover();}
if(!menu.hidden){menu.hidden=true;}
for(const name of['min-width','left','top']){style(menu,name,null);}
style(list,'max-height',null);}
function marked(host,items,active){const classes=(host.getAttribute(ACTIVE_CLASS)??'').split(/\s+/).filter((name)=>name!=='');for(const each of items){toggleClasses(each,classes,each===active);}}
function stepped(count,at,by){if(count===0){return-1;}
if(by==='first'){return 0;}
if(by==='last'){return count-1;}
if(at<0){return by>0?0:count-1;}
return Math.max(0,Math.min(count-1,at+by));}
function printable(event){return event.key.length===1&&event.key!==' '&&!event.ctrlKey&&!event.metaKey&&!event.altKey;}
function changed(field){field.dispatchEvent(new Event('input',{bubbles:true}));field.dispatchEvent(new Event('change',{bubbles:true}));}
const observers=new WeakMap();function settled(host){observers.get(host)?.takeRecords();}
function follow(kind){const sent=new WeakMap();const taken=new WeakSet();const hostOf=(element)=>element?.closest(`[${kind.host}]`)??null;const start=(host)=>{if(!observers.has(host)){const observer=new MutationObserver((records)=>{kind.updated(host,records);kind.restore(host);});observer.observe(host,{subtree:true,childList:true,characterData:true,attributes:true,attributeFilter:kind.watched});observers.set(host,observer);}
kind.changes(host);kind.restore(host);};document.addEventListener('pointerdown',(event)=>{const current=kind.current();if(current&&!(event.target instanceof Node&&current.contains(event.target))){kind.close(current,false);}},true);for(const type of['scroll','resize']){window.addEventListener(type,()=>{const current=kind.current();if(current&&kind.isOpen(kind.keyOf(current))){kind.place(current);}},{capture:true,passive:true});}
const changing=(call)=>{if(call?.e!=='change'||!(call.element instanceof Element)){return null;}
return call.element.hasAttribute(kind.host)?(call.element):hostOf(call.element);};const client=window.Bails;if(client){const{Topic}=client.Event;client.Event.subscribe(Topic.AJAX_CALL_INIT,(_event,call)=>{const host=changing(call);const values=host&&kind.values(host);if(host&&values){sent.set(call,values);kind.changes(host).pending+=1;}});client.Event.subscribe(Topic.AJAX_CALL_SUCCESS,(_event,call)=>{if(sent.has(call)){taken.add(call);}});client.Event.subscribe(Topic.AJAX_CALL_DONE,(_event,call)=>{const host=changing(call);const kept=sent.get(call);if(!host||!kept){return;}
const changes=kind.changes(host);changes.pending=Math.max(0,changes.pending-1);if(taken.has(call)){changes.accepted=kept;}else{changes.refused=true;}
if(changes.pending>0||!changes.refused){return;}
changes.refused=false;kind.refused(host,changes.accepted);});client.onNodeAdded((element)=>{const around=hostOf(element);if(around){start(around);}
for(const host of element.querySelectorAll(`[${kind.host}]`)){start(host);}});client.onNodeRemoving((element)=>{const hosts=element.hasAttribute(kind.host)
?[element]
:Array.from(element.querySelectorAll(`[${kind.host}]`));for(const host of hosts){observers.get(host)?.disconnect();observers.delete(host);if(kind.current()===host){kind.setCurrent(null);}
queueMicrotask(()=>{const key=kind.keyOf(host);const again=typeof key==='string'?document.getElementById(key):null;if(again?.hasAttribute(kind.host)){if(kind.isOpen(key)){kind.setCurrent(again);}}else{kind.forget(key);}});}});}
for(const host of document.querySelectorAll(`[${kind.host}]`)){start(host);}}
return{CHIP,CHIP_MORE,CHIP_REMOVE,CHIP_TEXT,PAGE,changed,chipped,copied,fill,fold,follow,marked,named,place,printable,set,settled,shown,stepped};})();const HOST='data-antilia-dropdown';const MORE='data-more';const REMOVE='data-remove';const OPEN='antilia-dropdown-open';const NATIVE='antilia-dropdown-native';const TOGGLE='antilia-dropdown-toggle';const VALUE='antilia-dropdown-value';const PLACEHOLDER='antilia-dropdown-placeholder';const MENU='antilia-dropdown-menu';const FILTER='antilia-dropdown-filter';const LIST='antilia-dropdown-list';const GROUP='antilia-dropdown-group';const TEXT='antilia-dropdown-text';const EMPTY='antilia-dropdown-empty';const OPTIONS='[role="option"][data-index]';const CHIPS=3;const PART_VALUE=0;const PART_PLACEHOLDER=1;const PART_CHIP=2;const PART_MORE=3;const TYPEAHEAD=600;const WATCHED=['hidden','class','style','title','tabindex','disabled','selected','aria-hidden','aria-label','aria-labelledby','aria-expanded','aria-selected','aria-activedescendant','data-index','id',HOST];const memories=new Map();let current=null;function keyOf(host){return host.id||host;}
function hostOf(element){return element?.closest(`[${HOST}]`)??null;}
function partsOf(host){const select=host.querySelector(`:scope > select.${NATIVE}`);const toggle=host.querySelector(`:scope > button.${TOGGLE}`);const menu=host.querySelector(`:scope > .${MENU}`);const list=menu?.querySelector(`.${LIST}`)??null;if(!select||!toggle||!menu||!list){return null;}
return{select,toggle,menu,list,filter:menu.querySelector(`:scope > input.${FILTER}`),empty:menu.querySelector(`:scope > .${EMPTY}`),template:host.querySelector(':scope > template')};}
function memoryOf(host){const key=keyOf(host);let memory=memories.get(key);if(!memory){const parts=partsOf(host);memory={open:false,active:-1,query:'',typed:'',typedAt:0,accepted:parts?values(parts.select):[],pending:0,refused:false};memories.set(key,memory);}
return memory;}
function values(select){return Array.from(select.selectedOptions,(option)=>option.value);}
function chosen(select){const indexes=[];Array.from(select.options).forEach((option,index)=>{if(option.selected){indexes.push(index);}});return indexes;}
function items(parts){return Array.from(parts.list.querySelectorAll(OPTIONS));}
function indexOf(item){return Number(item.getAttribute('data-index'));}
function itemAt(parts,index){return items(parts).find((item)=>indexOf(item)===index)??null;}
function textOf(item){return item?.querySelector(`.${TEXT}`)?.textContent??'';}
function usable(parts,item){const option=parts.select.options[indexOf(item)];return!item.hidden&&item.getAttribute('aria-disabled')!=='true'&&option!==undefined&&!option.disabled;}
function shows(host,value,labels,multiple){const placeholder=value.classList.contains(PLACEHOLDER);if(labels.length===0){return placeholder;}
if(placeholder){return false;}
if(!multiple){return value.childElementCount===0&&value.textContent===labels[0][1];}
const chips=Array.from(value.children);const wanted=labels.slice(0,CHIPS);const more=labels.length-wanted.length;if(chips.length!==wanted.length+(more>0?1:0)){return false;}
const same=wanted.every(([index,label],at)=>{const chip=chips[at];return(!chip.classList.contains(CHIP_MORE)&&chip.getAttribute('data-index')===String(index)&&chip.querySelector(`.${CHIP_TEXT}`)?.textContent===label);});if(!same||more===0){return same;}
const last=chips[chips.length-1];return(last.classList.contains(CHIP_MORE)&&last.querySelector(`.${CHIP_TEXT}`)?.textContent===fill(host.getAttribute(MORE)??'',String(more)));}
function drawn(host,parts,labels,multiple){if(labels.length===0){return copied(parts.template,PART_PLACEHOLDER);}
const value=copied(parts.template,PART_VALUE);if(!value){return null;}
if(!multiple){value.textContent=labels[0][1];return value;}
const remove=host.getAttribute(REMOVE)??'';for(const[index,label]of labels.slice(0,CHIPS)){const chip=copied(parts.template,PART_CHIP);if(!chip){return null;}
chip.setAttribute('data-index',String(index));chipped(chip,label,remove);value.append(chip);}
if(labels.length>CHIPS){const more=copied(parts.template,PART_MORE);const text=more?.querySelector(`.${CHIP_TEXT}`);if(more&&text){text.textContent=fill(host.getAttribute(MORE)??'',String(labels.length-CHIPS));value.append(more);}}
return value;}
function draw(host,parts){const{select,toggle}=parts;const indexes=chosen(select);const byIndex=new Map();for(const item of items(parts)){byIndex.set(indexOf(item),item);set(item,'aria-selected',indexes.includes(indexOf(item))?'true':'false');}
const labels=[];for(const index of indexes){const label=textOf(byIndex.get(index)??null);if(label!==''){labels.push([index,label]);}}
set(toggle,'title',labels.length>0?labels.map(([,label])=>label).join(', '):null);const value=toggle.querySelector(`:scope > .${VALUE}`);if(value&&shows(host,value,labels,select.multiple)){return;}
const next=drawn(host,parts,labels,select.multiple);if(!next){return;}
if(value){value.replaceWith(next);}else{toggle.prepend(next);}}
function filter(parts,query){const needle=fold(query.trim());let any=false;for(const item of items(parts)){const match=needle===''||fold(textOf(item)).includes(needle);if(item.hidden===match){item.hidden=!match;}
any||=match;}
for(const group of parts.list.querySelectorAll(`.${GROUP}`)){const shown=Array.from(group.querySelectorAll(OPTIONS)).some((item)=>!item.hidden);if(group.hidden===shown){group.hidden=!shown;}}
if(parts.empty&&parts.empty.hidden===!any){parts.empty.hidden=any;}}
function restore(host){const parts=partsOf(host);if(!parts){return;}
const memory=memoryOf(host);const{select,toggle,menu,filter:field,list}=parts;set(select,'tabindex','-1');set(select,'aria-hidden','true');named(Array.from(select.labels??[]),host,[toggle,list]);draw(host,parts);const open=memory.open&&!toggle.disabled&&host.isConnected;if(!open&&memory.open){memory.open=false;if(current===host){current=null;}}
if(host.classList.contains(OPEN)!==open){host.classList.toggle(OPEN,open);}
set(toggle,'aria-expanded',open?'true':'false');if(field&&field.value!==(open?memory.query:'')){field.value=open?memory.query:'';}
filter(parts,open?memory.query:'');shown(toggle,menu,list,open);const item=open&&memory.active>=0?itemAt(parts,memory.active):null;const active=item&&usable(parts,item)?item:null;marked(host,items(parts),active);const holder=field??list;set(holder,'aria-activedescendant',active?.id||null);if(field){set(list,'aria-activedescendant',null);}
settled(host);}
function activate(host,parts,index){memoryOf(host).active=index;restore(host);itemAt(parts,index)?.scrollIntoView({block:'nearest'});}
function openingAt(parts,last){const options=items(parts).filter((item)=>usable(parts,item));const chosenItem=options.find((item)=>parts.select.options[indexOf(item)]?.selected);const item=chosenItem??(last?options[options.length-1]:options[0]);return item?indexOf(item):-1;}
function open(host,parts,index){if(parts.toggle.disabled){return;}
if(current&&current!==host){close(current,false);}
const memory=memoryOf(host);memory.open=true;memory.query='';current=host;activate(host,parts,index);(parts.filter??parts.list).focus({preventScroll:true});}
function close(host,focus){const memory=memoryOf(host);memory.open=false;memory.query='';memory.active=-1;if(current===host){current=null;}
restore(host);if(focus){partsOf(host)?.toggle.focus({preventScroll:true});}}
function pick(host,parts,index){const{select}=parts;const option=select.options[index];const item=itemAt(parts,index);if(!option||!item||!usable(parts,item)){return;}
const before=values(select).join('\0');if(select.multiple){option.selected=!option.selected;}else{option.selected=true;}
const after=values(select).join('\0');draw(host,parts);if(before!==after){changed(select);}
if(select.multiple){activate(host,parts,index);}else{close(host,true);}}
function leaveOut(host,parts,index){const option=parts.select.options[index];if(!option?.selected||parts.toggle.disabled){return;}
option.selected=false;draw(host,parts);changed(parts.select);restore(host);}
function move(host,parts,by){const options=items(parts).filter((item)=>usable(parts,item));if(options.length===0){return;}
const memory=memoryOf(host);const at=options.findIndex((item)=>indexOf(item)===memory.active);activate(host,parts,indexOf(options[stepped(options.length,at,by)]));}
function typeahead(host,parts,key){const memory=memoryOf(host);const now=Date.now();memory.typed=now-memory.typedAt>TYPEAHEAD?key:memory.typed+key;memory.typedAt=now;const typed=fold(memory.typed);const repeated=typed.length>1&&[...typed].every((char)=>char===typed[0]);const needle=repeated?typed[0]:typed;const options=items(parts).filter((item)=>usable(parts,item));const at=options.findIndex((item)=>indexOf(item)===memory.active);const from=repeated||typed.length===1?at+1:Math.max(at,0);const ordered=[...options.slice(from),...options.slice(0,from)];const found=ordered.find((item)=>fold(textOf(item)).startsWith(needle));if(!memory.open){open(host,parts,found?indexOf(found):openingAt(parts,false));}else if(found){activate(host,parts,indexOf(found));}}
function buttonKey(event,host,parts){const{select}=parts;switch(event.key){case'ArrowDown':open(host,parts,openingAt(parts,false));break;case'ArrowUp':open(host,parts,openingAt(parts,true));break;case'Backspace':case'Delete':{const indexes=chosen(select);if(!select.multiple||indexes.length===0){return;}
leaveOut(host,parts,indexes[indexes.length-1]);break;}
default:if(!printable(event)){return;}
if(parts.filter){open(host,parts,openingAt(parts,false));typed(host,parts,event.key);}else{typeahead(host,parts,event.key);}}
event.preventDefault();}
function typed(host,parts,text){if(!parts.filter){return;}
parts.filter.value=text;searched(host,parts);}
function searched(host,parts){const memory=memoryOf(host);memory.query=parts.filter?.value??'';filter(parts,memory.query);const first=items(parts).find((item)=>usable(parts,item));activate(host,parts,first?indexOf(first):-1);}
function listKey(event,host,parts,inFilter){const memory=memoryOf(host);switch(event.key){case'ArrowDown':move(host,parts,1);break;case'ArrowUp':if(event.altKey){close(host,true);}else{move(host,parts,-1);}
break;case'PageDown':move(host,parts,PAGE);break;case'PageUp':move(host,parts,-PAGE);break;case'Home':case'End':if(inFilter){return;}
move(host,parts,event.key==='Home'?'first':'last');break;case'Enter':if(memory.active>=0){pick(host,parts,memory.active);}
break;case' ':if(inFilter){return;}
if(memory.active>=0){pick(host,parts,memory.active);}
break;case'Escape':close(host,true);break;case'Tab':parts.toggle.focus({preventScroll:true});close(host,false);return;default:if(inFilter||!printable(event)){return;}
typeahead(host,parts,event.key);}
event.preventDefault();}
document.addEventListener('keydown',(event)=>{if(event.defaultPrevented||event.isComposing){return;}
const target=event.target;const host=target instanceof Element?hostOf(target):null;const parts=host&&partsOf(host);if(!host||!parts||parts.toggle.disabled){return;}
const memory=memoryOf(host);if(memory.open&&(target===parts.filter||target===parts.list)){listKey(event,host,parts,target===parts.filter);}else if(target===parts.toggle&&!memory.open){buttonKey(event,host,parts);}});for(const type of['input','change']){document.addEventListener(type,(event)=>{const target=event.target;const host=target instanceof HTMLInputElement&&target.classList.contains(FILTER)?hostOf(target):null;const parts=host&&partsOf(host);if(!host||!parts||target!==parts.filter){return;}
event.stopPropagation();if(type==='input'&&memoryOf(host).open){searched(host,parts);}},true);}
document.addEventListener('click',(event)=>{const target=event.target instanceof Element?event.target:null;const host=hostOf(target);const parts=host&&partsOf(host);if(!host||!parts||!target){return;}
if(parts.toggle.contains(target)){event.preventDefault();const x=target.closest(`.${CHIP_REMOVE}`);const chip=x?.closest(`.${CHIP}`);if(x&&chip&&parts.select.multiple){leaveOut(host,parts,Number(chip.getAttribute('data-index')));return;}
if(memoryOf(host).open){close(host,true);}else{open(host,parts,openingAt(parts,false));}
return;}
const item=target.closest(OPTIONS);if(item&&parts.list.contains(item)&&memoryOf(host).open){event.preventDefault();pick(host,parts,indexOf(item));}});document.addEventListener('mousedown',(event)=>{const target=event.target instanceof Element?event.target:null;const host=hostOf(target);const parts=host&&partsOf(host);if(parts&&target&&parts.menu.contains(target)&&target!==parts.filter){event.preventDefault();}});document.addEventListener('pointermove',(event)=>{const target=event.target instanceof Element?event.target:null;const item=target?.closest(OPTIONS);const host=item?hostOf(item):null;const parts=host&&partsOf(host);if(!host||!parts||!item||!memoryOf(host).open||!usable(parts,item)){return;}
if(memoryOf(host).active!==indexOf(item)){memoryOf(host).active=indexOf(item);restore(host);}});document.addEventListener('click',(event)=>{const target=event.target;if(target instanceof HTMLSelectElement&&target.classList.contains(NATIVE)&&hostOf(target)){event.preventDefault();}},true);document.addEventListener('focusin',(event)=>{const target=event.target;if(target instanceof HTMLSelectElement&&target.classList.contains(NATIVE)){const parts=hostOf(target)&&partsOf(hostOf(target));if(parts&&!parts.toggle.disabled){parts.toggle.focus({preventScroll:true});}
return;}
if(current&&!(target instanceof Node&&current.contains(target))){close(current,false);}});document.addEventListener('reset',(event)=>{const form=event.target;if(!(form instanceof HTMLFormElement)){return;}
setTimeout(()=>{for(const host of form.querySelectorAll(`[${HOST}]`)){restore(host);}});});follow({host:HOST,watched:WATCHED,restore,updated(host,records){const memory=memoryOf(host);const parts=partsOf(host);if(parts&&memory.pending===0&&records.some((record)=>parts.select.contains(record.target))){memory.accepted=Array.from(parts.select.options).filter((option)=>option.defaultSelected).map((option)=>option.value);}},keyOf,isOpen:(key)=>memories.get(key)?.open??false,forget:(key)=>{memories.delete(key);},current:()=>current,setCurrent:(host)=>{current=host;},close,place:(host)=>{const parts=partsOf(host);if(parts){place(parts.toggle,parts.menu,parts.list);}},changes:memoryOf,values:(host)=>{const parts=partsOf(host);return parts?values(parts.select):null;},refused(host,accepted){const parts=partsOf(host);if(!parts){return;}
for(const option of parts.select.options){option.selected=accepted.includes(option.value);}
restore(host);}});
