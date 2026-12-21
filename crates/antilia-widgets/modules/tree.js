/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/tree.ts by widgets/scripts/build.mjs. Apache-2.0. */
const{copyPart,drawIcon,fill,isNode,keepIcons,MOST_LEVEL,MOST_NODES,nodeId,readChildren}=(()=>{const MOST_NODES=5000;const MOST_LEVEL=64;const MOST_KEY=200;const FIELD_PATTERN=/\{\{\{?\s*(@?[A-Za-z0-9_.-]{1,100})\s*\}?\}\}/g;const ICON='data-antilia-tree-icon';const ICON_OPEN='data-antilia-tree-icon-open';const MOST_ICON=50_000;const MOST_ICON_DEPTH=16;const MOST_ICONS=500;const DRAWN=new Set(['i','span','svg','g','path','circle','ellipse','line','polyline','polygon','rect','text','tspan','title','defs','linearGradient','radialGradient','stop','clipPath','mask']);const DRAWING=new RegExp('^(?:class|id|role|focusable|aria-[a-z]+|viewBox|preserveAspectRatio|width|height|d|x|y|x1|y1|x2|y2|'+'cx|cy|r|rx|ry|fx|fy|dx|dy|points|pathLength|transform|color|opacity|offset|mask|(?:fill|stroke|stop|clip)(?:-[a-z]+)*|'+'font-(?:family|size|style|weight)|text-anchor|dominant-baseline|vector-effect|paint-order|shape-rendering|'+'gradientUnits|gradientTransform|spreadMethod|clipPathUnits|maskUnits|maskContentUnits)$');const FOREIGN_URL=/url\((?!\s*["']?#)|\\/i;const icons=new Map();function isIcon(value){return value===undefined||typeof value==='string';}
function isNode(value){if(value===null||typeof value!=='object'){return false;}
const node=value;return typeof node.key==='string'&&node.key!==''&&node.key.length<=MOST_KEY&&typeof node.leaf==='boolean'&&isIcon(node.icon)&&isIcon(node.iconOpen)&&(node.children===undefined||Array.isArray(node.children));}
function copyPart(host,name){const template=Array.from(host.querySelectorAll(':scope > template.antilia-tree-template')).find((each)=>each.getAttribute('data-antilia-tree-part')===name);return template?document.importNode(template.content,true):document.createDocumentFragment();}
function keepIcons(icon,node){if(node.icon!==undefined){icon?.setAttribute(ICON,node.icon);}
if(node.iconOpen!==undefined){icon?.setAttribute(ICON_OPEN,node.iconOpen);}}
function drawIcon(host,icon,expanded){const own=icon?.getAttribute(expanded==='true'?ICON_OPEN:ICON);icon?.replaceChildren(own!=null
?ownIcon(own)
:copyPart(host,expanded===null?'leaf':expanded==='true'?'folder-open':'folder'));}
function ownIcon(markup){let icon=icons.get(markup);if(!icon){icon=document.createDocumentFragment();if(markup.length<=MOST_ICON){copyDrawn(new DOMParser().parseFromString(markup,'text/html').body,icon,0);}
if(icons.size>=MOST_ICONS){icons.clear();}
icons.set(markup,icon);}
return document.importNode(icon,true);}
function copyDrawn(from,to,depth){for(const child of Array.from(from.childNodes)){if(child instanceof Text){to.appendChild(document.createTextNode(child.data));}else if(child instanceof Element&&DRAWN.has(child.localName)&&depth<MOST_ICON_DEPTH){const copy=document.createElementNS(child.namespaceURI,child.localName);for(const{name,value}of Array.from(child.attributes)){if(DRAWING.test(name)&&!FOREIGN_URL.test(value)){copy.setAttribute(name,value);}}
copyDrawn(child,copy,depth+1);to.appendChild(copy);}}}
function nodeId(host,key){const digits=Array.from(new TextEncoder().encode(key),(byte)=>byte.toString(16).padStart(2,'0')).join('');return`${host.getAttribute('data-antilia-tree-nodes') ?? ''}${digits}`;}
function valueOf(data,meta,path){if(path.startsWith('@')){return meta[path.slice(1)]??'';}
let value=data;for(const name of path.split('.')){value=value!==null&&typeof value==='object'&&Object.hasOwn(value,name)
?(value)[name]
:undefined;}
return typeof value==='string'||typeof value==='number'||typeof value==='boolean'?String(value):'';}
function fillable(name){return name==='class'||name==='title'||name==='alt'||name.startsWith('aria-')||(name.startsWith('data-')&&!name.startsWith('data-bails'));}
function fill(root,data,meta){const filled=(text)=>text.replace(FIELD_PATTERN,(_,path)=>valueOf(data,meta,path));const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT|NodeFilter.SHOW_ELEMENT);for(let node=walker.nextNode();node;node=walker.nextNode()){if(node instanceof Text){if(node.data.includes('{{')){node.data=filled(node.data);}}else if(node instanceof Element){for(const attribute of Array.from(node.attributes)){if(!attribute.value.includes('{{')){continue;}
if(fillable(attribute.name)){attribute.value=filled(attribute.value);}else{node.removeAttribute(attribute.name);}}}}}
function siteUrl(url){return url!==''&&!/^[A-Za-z][A-Za-z0-9+.-]*:/.test(url)&&!url.startsWith('//')&&!url.includes('\\');}
async function readChildren(url,keys){if(!siteUrl(url)){return null;}
const address=new URL(url,document.baseURI);const state=document.querySelector('meta[name="bails-state"]')?.getAttribute('content');if(state){address.searchParams.set('s',state);}
for(const key of keys){address.searchParams.append('key',key);}
try{const response=await fetch(address.href,{credentials:'same-origin',headers:{Accept:'application/json'}});const answer=response.ok?await response.json():null;return Array.isArray(answer?.nodes)?answer.nodes:null;}catch{return null;}}
return{copyPart,drawIcon,fill,isNode,keepIcons,MOST_LEVEL,MOST_NODES,nodeId,readChildren};})();const TREE='[data-antilia-tree]';const ITEM='li[role="treeitem"][data-key]';const TOGGLE='.antilia-tree-toggle';const ACTION='[data-antilia-tree-action]';const LINKS='a.antilia-tree-toggle, a.antilia-tree-content';const OWN_CLICK='input, select, textarea, button, label';const LEVEL_PATTERN=/^\d{1,2}$/;const HEIGHT_PATTERN=/^\d{1,4}(px|%|vh)$/;const UPDATED_CALL='antilia-tree-node-updated';const focused=new Map();function treeOf(element){return element.closest(TREE);}
function isJson(tree){return tree.hasAttribute('data-antilia-tree-children');}
function itemsOf(tree){return Array.from(tree.querySelectorAll(ITEM)).filter((item)=>{if(treeOf(item)!==tree){return false;}
for(let parent=parentItem(item);parent;parent=parentItem(parent)){if(parent.getAttribute('aria-expanded')!=='true'){return false;}}
return true;});}
function parentItem(item){return item.parentElement?.closest(ITEM)??null;}
function levelOf(item){const level=item.getAttribute('aria-level')??'';return LEVEL_PATTERN.test(level)?Number(level):1;}
function groupOf(item){return item.querySelector(':scope > ul[role="group"]');}
function lineageOf(item){const keys=[];for(let each=item;each;each=parentItem(each)){keys.unshift(each.getAttribute('data-key')??'');}
return keys;}
function send(item,event,fields={}){const tree=treeOf(item);const key=item.getAttribute('data-key');if(tree&&key!==null){window.Bails?.fire(tree,event,{key,...fields});}}
function focus(item){if(!item){return;}
const tree=treeOf(item);for(const each of tree?Array.from(tree.querySelectorAll(ITEM)):[]){each.tabIndex=each===item?0:-1;}
item.focus();}
function setIcon(tree,item){drawIcon(tree,item.querySelector(':scope > .antilia-tree-row > .antilia-tree-icon'),item.getAttribute('aria-expanded'));}
function build(tree,node,level,count){count.nodes+=1;const branch=!node.leaf;const selectable=!branch||tree.hasAttribute('data-antilia-tree-select-branches');const item=document.createElement('li');item.className=branch?'antilia-tree-item':'antilia-tree-item antilia-tree-item--leaf';item.setAttribute('role','treeitem');item.setAttribute('data-key',node.key);item.setAttribute('aria-level',String(level));item.tabIndex=-1;const expanded=branch&&Array.isArray(node.children);if(branch){item.setAttribute('aria-expanded',String(expanded));}
if(selectable){item.setAttribute('aria-selected','false');}
const row=document.createElement('div');row.className='antilia-tree-row';row.id=nodeId(tree,node.key);row.style.setProperty('--antilia-tree-level',String(level));const toggle=document.createElement('span');toggle.className='antilia-tree-toggle';toggle.setAttribute('aria-hidden','true');if(branch){toggle.append(copyPart(tree,'toggle'));}
const icon=document.createElement('span');icon.className='antilia-tree-icon';icon.setAttribute('aria-hidden','true');keepIcons(icon,node);const content=document.createElement('span');content.className='antilia-tree-content';const template=copyPart(tree,'node');fill(template,node.data,{key:node.key,level:String(level)});content.append(template);row.append(toggle,icon,content);item.append(row);setIcon(tree,item);if(expanded){item.append(group(tree,node.children??[],level+1,count));}
return item;}
function group(tree,nodes,level,count){const list=document.createElement('ul');list.className='antilia-tree-group';list.setAttribute('role','group');const valid=nodes.filter((node)=>count.nodes<MOST_NODES&&level<=MOST_LEVEL&&isNode(node));for(const node of valid){if(count.nodes>=MOST_NODES){break;}
list.append(build(tree,node,level,count));}
if(list.childElementCount===0){list.append(status(tree,'empty',level));}
return list;}
function status(tree,kind,level){const item=document.createElement('li');item.setAttribute('role','none');item.className=`antilia-tree-status antilia-tree-status--${kind}`;item.style.setProperty('--antilia-tree-level',String(level));item.textContent=tree.querySelector(':scope > .antilia-tree-status')?.getAttribute(`data-antilia-tree-${kind}`)??'';return item;}
async function load(tree,item){const url=tree.getAttribute('data-antilia-tree-children')??'';const toggle=item.querySelector(`:scope > .antilia-tree-row > ${TOGGLE}`);const level=levelOf(item)+1;const waiting=document.createElement('ul');waiting.className='antilia-tree-group';waiting.setAttribute('role','group');waiting.append(status(tree,'loading',level));item.append(waiting);toggle?.classList.add('antilia-tree-toggle--loading');const nodes=await readChildren(url,lineageOf(item));toggle?.classList.remove('antilia-tree-toggle--loading');waiting.remove();if(!item.isConnected){return;}
if(nodes===null){expand(tree,item,false);send(item,'toggle',{expanded:'false'});return;}
const built=group(tree,nodes,level,{nodes:0});built.hidden=item.getAttribute('aria-expanded')!=='true';item.append(built);markSelected(tree);}
function expand(tree,item,open){item.setAttribute('aria-expanded',String(open));const children=groupOf(item);if(children){children.hidden=!open;}
setIcon(tree,item);const toggle=item.querySelector(`:scope > .antilia-tree-row > a${TOGGLE}`);const label=tree.getAttribute(open?'data-antilia-tree-collapse':'data-antilia-tree-expand');if(toggle&&label){toggle.setAttribute('aria-label',label);}}
function toggle(item,open){const tree=treeOf(item);const expanded=item.getAttribute('aria-expanded');if(!tree||expanded===null){return;}
if(!isJson(tree)){if(open===undefined||open!==(expanded==='true')){send(item,'toggle');}
return;}
const now=open??expanded!=='true';if(now===(expanded==='true')){return;}
expand(tree,item,now);send(item,'toggle',{expanded:String(now)});if(now&&!groupOf(item)){void load(tree,item);}}
function markSelected(tree){const key=tree.getAttribute('data-antilia-tree-selected');for(const item of Array.from(tree.querySelectorAll(ITEM))){if(treeOf(item)!==tree||!item.hasAttribute('aria-selected')){continue;}
const selected=item.getAttribute('data-key')===key;item.setAttribute('aria-selected',String(selected));item.classList.toggle('antilia-tree-item--selected',selected);}}
function select(item){const tree=treeOf(item);if(!tree||!item.hasAttribute('aria-selected')){return;}
if(isJson(tree)){if(tree.hasAttribute('data-antilia-tree-open-on-select')&&item.getAttribute('aria-expanded')==='false'){toggle(item,true);}
tree.setAttribute('data-antilia-tree-selected',item.getAttribute('data-key')??'');markSelected(tree);}
send(item,'select');}
function prepare(tree){const height=tree.getAttribute('data-antilia-height')??'';if(HEIGHT_PATTERN.test(height)){tree.style.height=height;}
for(const item of Array.from(tree.querySelectorAll(ITEM))){if(treeOf(item)!==tree){continue;}
item.querySelector(':scope > .antilia-tree-row')?.style.setProperty('--antilia-tree-level',String(levelOf(item)));item.querySelectorAll(`:scope > .antilia-tree-row > :is(${LINKS})`).forEach((link)=>{link.tabIndex=-1;});if(item.getAttribute('aria-selected')==='true'&&!tree.hasAttribute('data-antilia-tree-selected')){tree.setAttribute('data-antilia-tree-selected',item.getAttribute('data-key')??'');}}
const key=tree.id?focused.get(tree.id):undefined;if(key!==undefined){focused.delete(tree.id);focus(itemsOf(tree).find((item)=>item.getAttribute('data-key')===key));}}
function updated({id}){const row=document.getElementById(id);const item=row?.closest(ITEM);const tree=item&&treeOf(item);if(!row||!item||!tree||!row.hidden){return;}
let closed=null;for(let parent=parentItem(item);parent;parent=parentItem(parent)){if(parent.getAttribute('aria-expanded')==='false'){closed=parent;}}
if(closed){groupOf(closed)?.remove();return;}
const items=itemsOf(tree);const next=items.slice(items.indexOf(item)).find((each)=>!item.contains(each))??items[items.indexOf(item)-1];const stop=item.tabIndex===0||item.querySelector('[tabindex="0"]')!==null;if(item.contains(document.activeElement)){focus(next);}else if(stop&&next){next.tabIndex=0;}
item.remove();}
function scan(root){const trees=Array.from(root.querySelectorAll(TREE));if(root instanceof HTMLElement&&root.matches(TREE)){trees.unshift(root);}
trees.forEach(prepare);}
function click(event){const target=event.target instanceof Element?event.target:null;const item=target?.closest(ITEM);if(!target||!item||!treeOf(item)||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey){return;}
const action=target.closest(ACTION);if(action&&item.contains(action)){event.preventDefault();send(item,'action',{action:action.getAttribute('data-antilia-tree-action')??''});}else if(target.closest(TOGGLE)&&item.hasAttribute('aria-expanded')){event.preventDefault();toggle(item);}else if(item.hasAttribute('aria-selected')&&!target.closest(OWN_CLICK)){event.preventDefault();select(item);}else if(item.hasAttribute('aria-expanded')&&!target.closest(OWN_CLICK)){event.preventDefault();toggle(item);}}
function keydown(event){const item=event.target instanceof HTMLLIElement&&event.target.matches(ITEM)?event.target:null;const tree=item&&treeOf(item);if(!item||!tree||event.altKey||event.ctrlKey||event.metaKey){return;}
const items=itemsOf(tree);const at=items.indexOf(item);const expanded=item.getAttribute('aria-expanded');let handled=true;switch(event.key){case'ArrowDown':focus(items[at+1]);break;case'ArrowUp':focus(items[at-1]);break;case'Home':focus(items[0]);break;case'End':focus(items[items.length-1]);break;case'ArrowRight':if(expanded==='false'){toggle(item,true);}else if(expanded==='true'&&items[at+1]&&parentItem(items[at+1])===item){focus(items[at+1]);}
break;case'ArrowLeft':if(expanded==='true'){toggle(item,false);}else{focus(parentItem(item)??undefined);}
break;case'Enter':case' ':if(item.hasAttribute('aria-selected')){select(item);}else if(expanded!==null){toggle(item);}
break;default:handled=false;}
if(handled){event.preventDefault();}}
function start(){document.addEventListener('click',click);document.addEventListener('keydown',keydown);const bails=window.Bails;bails?.onNodeRemoving((element)=>{const active=document.activeElement;const item=active instanceof HTMLLIElement&&element.contains(active)?active:null;const tree=item&&treeOf(item);const key=item?.getAttribute('data-key');if(tree?.id&&key!=null){focused.set(tree.id,key);}});bails?.register(UPDATED_CALL,updated);bails?.onNodeAdded((element)=>scan(element));bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE??'/ajax/call/done',()=>scan(document));scan(document);}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
