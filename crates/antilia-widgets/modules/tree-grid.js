/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/tree-grid.ts by widgets/scripts/build.mjs. Apache-2.0. */
const{copyPart,drawIcon,fill,isNode,keepIcons,MOST_LEVEL,MOST_NODES,nodeId,readChildren}=(()=>{const MOST_NODES=5000;const MOST_LEVEL=64;const MOST_KEY=200;const FIELD_PATTERN=/\{\{\{?\s*(@?[A-Za-z0-9_.-]{1,100})\s*\}?\}\}/g;const ICON='data-antilia-tree-icon';const ICON_OPEN='data-antilia-tree-icon-open';const MOST_ICON=50_000;const MOST_ICON_DEPTH=16;const MOST_ICONS=500;const DRAWN=new Map(['i','span','svg','g','path','circle','ellipse','line','polyline','polygon','rect','text','tspan','title','defs','linearGradient','radialGradient','stop','clipPath','mask'].map((name)=>[name.toLowerCase(),name]));const HTML_DRAWN=new Set(['i','span']);const VOID=new Set(['area','base','br','col','embed','hr','img','input','link','meta','source','track','wbr']);const DRAWING=new RegExp('^(?:class|id|role|focusable|aria-[a-z]+|viewBox|preserveAspectRatio|width|height|d|x|y|x1|y1|x2|y2|'+'cx|cy|r|rx|ry|fx|fy|dx|dy|points|pathLength|transform|color|opacity|offset|mask|(?:fill|stroke|stop|clip)(?:-[a-z]+)*|'+'font-(?:family|size|style|weight)|text-anchor|dominant-baseline|vector-effect|paint-order|shape-rendering|'+'gradientUnits|gradientTransform|spreadMethod|clipPathUnits|maskUnits|maskContentUnits)$');const SVG_CASED=new Map(['viewBox','preserveAspectRatio','pathLength','gradientUnits','gradientTransform','spreadMethod','clipPathUnits','maskUnits','maskContentUnits'].map((name)=>[name.toLowerCase(),name]));const FOREIGN_URL=/url\((?!\s*["']?#)|\\/i;const HTML_NS='http://www.w3.org/1999/xhtml';const SVG_NS='http://www.w3.org/2000/svg';const IGNORED=new Set(['html','head','body']);const COMMENT=/<!--(?:-?>|[\s\S]*?(?:-->|$))/y;const END_TAG=/<\/([A-Za-z][^\s/>]*)[^>]*(?:>|$)/y;const NO_ELEMENT=/<[!?/][^>]*(?:>|$)/y;const START_TAG=/<([A-Za-z][^\s/>]*)/y;const ATTRIBUTE=/[\s/]*([^\s/>][^\s/>=]*)(?:\s*=\s*(?:"([^"]*)("?)|'([^']*)('?)|([^\s>]*)))?/y;const TAG_END=/[\s/]*(>|$)/y;const REFERENCE=/&(?:#([0-9]{1,7})|#[xX]([0-9a-fA-F]{1,6})|(amp|lt|gt|quot|apos|nbsp));/g;const NAMED={amp:'&',lt:'<',gt:'>',quot:'"',apos:"'",nbsp:'\u00a0'};const icons=new Map();function isIcon(value){return value===undefined||typeof value==='string';}
function isNode(value){if(value===null||typeof value!=='object'){return false;}
const node=value;return typeof node.key==='string'&&node.key!==''&&node.key.length<=MOST_KEY&&typeof node.leaf==='boolean'&&isIcon(node.icon)&&isIcon(node.iconOpen)&&(node.children===undefined||Array.isArray(node.children));}
function copyPart(host,name){const template=Array.from(host.querySelectorAll(':scope > template.antilia-tree-template')).find((each)=>each.getAttribute('data-antilia-tree-part')===name);return template?document.importNode(template.content,true):document.createDocumentFragment();}
function keepIcons(icon,node){if(node.icon!==undefined){icon?.setAttribute(ICON,node.icon);}
if(node.iconOpen!==undefined){icon?.setAttribute(ICON_OPEN,node.iconOpen);}}
function drawIcon(host,icon,expanded){const own=icon?.getAttribute(expanded==='true'?ICON_OPEN:ICON);icon?.replaceChildren(own!=null
?ownIcon(own)
:copyPart(host,expanded===null?'leaf':expanded==='true'?'folder-open':'folder'));}
function ownIcon(markup){let icon=icons.get(markup);if(!icon){icon=document.createDocumentFragment();if(markup.length<=MOST_ICON){build(readIcon(markup),icon);}
if(icons.size>=MOST_ICONS){icons.clear();}
icons.set(markup,icon);}
return document.importNode(icon,true);}
function build(nodes,to){for(const node of nodes){if(typeof node==='string'){to.appendChild(document.createTextNode(node));}else{const element=document.createElementNS(node.svg?SVG_NS:HTML_NS,node.name);for(const[name,value]of node.attributes){element.setAttribute(name,value);}
build(node.children,element);to.appendChild(element);}}}
function readIcon(markup){const top=[];const open=[{name:'',svg:false,children:top}];let at=0;while(at<markup.length){const parent=open[open.length-1];const next=markup.indexOf('<',at);if(next!==at){const end=next<0?markup.length:next;addText(parent,markup.slice(at,end));at=end;continue;}
const endTag=matchAt(END_TAG,markup,at);const startTag=endTag?null:matchAt(START_TAG,markup,at);const comment=endTag||startTag?null:matchAt(COMMENT,markup,at)??matchAt(NO_ELEMENT,markup,at);if(endTag){const name=(endTag[1]).toLowerCase();let index=open.length-1;while(index>0&&open[index]?.name!==name){index-=1;}
if(index>0){open.length=index;}
at+=endTag[0].length;}else if(startTag){const tag=readTag(markup,at+startTag[0].length);if(!tag){break;}
start(open,(startTag[1]).toLowerCase(),tag);at=tag.end;}else if(comment){at+=comment[0].length;}else{addText(parent,'<');at+=1;}}
return top;}
function matchAt(pattern,markup,at){pattern.lastIndex=at;return pattern.exec(markup);}
function readTag(markup,from){const attributes=[];const names=new Set();let at=from;for(;;){const end=matchAt(TAG_END,markup,at);if(end){const close=at+end[0].length;return end[1]==='>'?{attributes,selfClosing:end[0].endsWith('/>'),end:close}:null;}
const attribute=matchAt(ATTRIBUTE,markup,at);if(!attribute||attribute[3]===''||attribute[5]===''){return null;}
const name=(attribute[1]).toLowerCase();if(!names.has(name)){names.add(name);attributes.push([name,decoded(attribute[2]??attribute[4]??attribute[6]??'')]);}
at+=attribute[0].length;}}
function start(open,name,tag){if(IGNORED.has(name)){return;}
const parent=open[open.length-1];const svg=parent.svg?!HTML_DRAWN.has(name):name==='svg';const drawn=DRAWN.get(name);let children=null;if(parent.children&&drawn!==undefined&&(HTML_DRAWN.has(name)?!parent.svg:svg)&&open.length<=MOST_ICON_DEPTH){const element={name:drawn,svg,attributes:[],children:[]};for(const[lower,value]of tag.attributes){const attribute=svg?SVG_CASED.get(lower)??lower:lower;if(DRAWING.test(attribute)&&!FOREIGN_URL.test(value)){element.attributes.push([attribute,value]);}}
parent.children.push(element);children=element.children;}
if(svg?!tag.selfClosing:!VOID.has(name)){open.push({name,svg,children});}}
function addText(parent,text){const{children}=parent;if(children){const last=children.length-1;if(typeof children[last]==='string'){children[last]+=decoded(text);}else{children.push(decoded(text));}}}
function decoded(text){return text.replace(REFERENCE,(reference,decimal,hex,name)=>{if(name!==undefined){return NAMED[name]??reference;}
const code=decimal!==undefined?Number.parseInt(decimal,10):Number.parseInt(hex??'',16);return code>0&&code<=0x10ffff&&(code<0xd800||code>0xdfff)?String.fromCodePoint(code):'\ufffd';});}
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
return{copyPart,drawIcon,fill,isNode,keepIcons,MOST_LEVEL,MOST_NODES,nodeId,readChildren};})();const GRID='[data-antilia-tree-grid]';const ROW='tr[data-key]';const TOGGLE='.antilia-tree-toggle';const ACTION='[data-antilia-tree-action]';const LINKS='a.antilia-tree-toggle, a.antilia-tree-content';const SORT='a.antilia-tree-grid-sort[href]';const OWN_CLICK='input, select, textarea, button, label, .antilia-col-resizer';const LEVEL_PATTERN=/^\d{1,2}$/;const HEIGHT_PATTERN=/^\d{1,4}(px|%|vh)$/;const UPDATED_CALL='antilia-tree-grid-node-updated';const focused=new Map();const levels=new Map();function gridOf(element){return element.closest(GRID);}
function isJson(grid){return grid.hasAttribute('data-antilia-tree-children');}
function allRowsOf(grid){return Array.from(grid.querySelectorAll(ROW)).filter((row)=>gridOf(row)===grid);}
function rowsOf(grid){return allRowsOf(grid).filter((row)=>!row.hidden);}
function levelOf(row){const written=row.getAttribute('aria-level')??'';if(!LEVEL_PATTERN.test(written)){return levels.get(row.id)??1;}
levels.set(row.id,Number(written));return Number(written);}
function send(row,event,fields={}){const grid=gridOf(row);const key=row.getAttribute('data-key');if(grid&&key!==null){window.Bails?.fire(grid,event,{key,...fields});}}
function focus(row){if(!row){return;}
const grid=gridOf(row);for(const each of grid?allRowsOf(grid):[]){each.tabIndex=each===row?0:-1;}
row.focus();}
function descendantsOf(grid,row){const rows=allRowsOf(grid);const after=rows.slice(rows.indexOf(row)+1);const end=after.findIndex((each)=>levelOf(each)<=levelOf(row));return end<0?after:after.slice(0,end);}
function lineageOf(grid,row){const keys=[row.getAttribute('data-key')??''];let level=levelOf(row);for(const each of allRowsOf(grid).slice(0,allRowsOf(grid).indexOf(row)).reverse()){if(levelOf(each)<level){level=levelOf(each);keys.unshift(each.getAttribute('data-key')??'');}}
return keys;}
function setIcon(grid,row){drawIcon(grid,row.querySelector('.antilia-tree-icon'),row.getAttribute('aria-expanded'));}
function build(grid,nodes,level,rows=[]){for(const node of nodes){if(rows.length>=MOST_NODES||level>MOST_LEVEL){break;}
const row=isNode(node)?copyPart(grid,'row').querySelector('tr'):null;if(!row){continue;}
fill(row,node.data,{key:node.key,level:String(level)});const branch=!node.leaf;row.className=branch?'antilia-tree-item antilia-tree-grid-row':'antilia-tree-item antilia-tree-grid-row antilia-tree-item--leaf';row.id=nodeId(grid,node.key);row.setAttribute('role','row');row.setAttribute('data-key',node.key);row.setAttribute('aria-level',String(level));row.tabIndex=-1;if(branch){row.setAttribute('aria-expanded',String(Array.isArray(node.children)));row.querySelector(TOGGLE)?.append(copyPart(grid,'toggle'));}
if(!branch||grid.hasAttribute('data-antilia-tree-select-branches')){row.setAttribute('aria-selected','false');}
row.querySelector('.antilia-tree-row')?.style.setProperty('--antilia-tree-level',String(level));keepIcons(row.querySelector('.antilia-tree-icon'),node);setIcon(grid,row);rows.push(row);build(grid,node.children??[],level+1,rows);}
return rows;}
function show(grid,changed){let closed=Infinity;for(const row of allRowsOf(grid)){const level=levelOf(row);if(level<=closed){closed=row.getAttribute('aria-expanded')==='false'?level:Infinity;row.hidden=false;}else{if(row===document.activeElement){focus(changed);}
row.hidden=true;}}
if(!rowsOf(grid).some((row)=>row.tabIndex===0)){allRowsOf(grid).forEach((row)=>(row.tabIndex=row===changed?0:-1));}}
function expand(grid,row,open){row.setAttribute('aria-expanded',String(open));setIcon(grid,row);const label=grid.getAttribute(open?'data-antilia-tree-collapse':'data-antilia-tree-expand');if(label){row.querySelector(`a${TOGGLE}`)?.setAttribute('aria-label',label);}
show(grid,row);}
function markSelected(grid){const key=grid.getAttribute('data-antilia-tree-selected');for(const row of allRowsOf(grid).filter((each)=>each.hasAttribute('aria-selected'))){const selected=row.getAttribute('data-key')===key;row.setAttribute('aria-selected',String(selected));row.classList.toggle('antilia-tree-item--selected',selected);}}
async function load(grid,row){const toggle=row.querySelector(TOGGLE);toggle?.classList.add('antilia-tree-toggle--loading');row.setAttribute('aria-busy','true');const nodes=await readChildren(grid.getAttribute('data-antilia-tree-children')??'',lineageOf(grid,row));toggle?.classList.remove('antilia-tree-toggle--loading');row.removeAttribute('aria-busy');if(!row.isConnected){return;}
if(nodes===null){expand(grid,row,false);send(row,'toggle',{expanded:'false'});return;}
row.setAttribute('data-antilia-tree-loaded','');const shown=new Set(allRowsOf(grid).map((each)=>each.getAttribute('data-key')));row.after(...build(grid,nodes,levelOf(row)+1).filter((each)=>!shown.has(each.getAttribute('data-key'))));markSelected(grid);show(grid,row);}
function toggle(row){const grid=gridOf(row);if(!grid||!isJson(grid)){send(row,'toggle');return;}
const open=row.getAttribute('aria-expanded')!=='true';expand(grid,row,open);send(row,'toggle',{expanded:String(open)});if(open&&!row.hasAttribute('data-antilia-tree-loaded')&&!row.hasAttribute('aria-busy')&&descendantsOf(grid,row).length===0){void load(grid,row);}}
function select(row){const grid=gridOf(row);if(grid&&isJson(grid)){if(grid.hasAttribute('data-antilia-tree-open-on-select')&&row.getAttribute('aria-expanded')==='false'){toggle(row);}
grid.setAttribute('data-antilia-tree-selected',row.getAttribute('data-key')??'');markSelected(grid);}
send(row,'select');}
function prepare(grid){const height=grid.getAttribute('data-antilia-height')??'';if(HEIGHT_PATTERN.test(height)){grid.style.height=height;}
for(const row of rowsOf(grid)){row.querySelector('.antilia-tree-row')?.style.setProperty('--antilia-tree-level',String(levelOf(row)));row.querySelectorAll(LINKS).forEach((link)=>(link.tabIndex=-1));}
const key=grid.id?focused.get(grid.id):undefined;if(key!==undefined){focused.delete(grid.id);focus(rowsOf(grid).find((row)=>row.getAttribute('data-key')===key));}}
function updated({id}){const row=document.getElementById(id);const grid=row&&gridOf(row);if(!(row instanceof HTMLTableRowElement)||!grid){return;}
const focusedRow=document.activeElement===row;if(row.hasAttribute('aria-level')){if(!rowsOf(grid).some((each)=>each.tabIndex===0)){row.tabIndex=0;}
return;}
const rows=allRowsOf(grid);let closed;let level=levelOf(row);for(const each of rows.slice(0,rows.indexOf(row)).reverse()){if(levelOf(each)<level){level=levelOf(each);closed=each.getAttribute('aria-expanded')==='false'?each:closed;}}
if(closed){descendantsOf(grid,closed).forEach((each)=>each.remove());closed.removeAttribute('data-antilia-tree-loaded');return;}
const at=rows.indexOf(row);[row,...descendantsOf(grid,row)].forEach((each)=>each.remove());const next=rowsOf(grid).find((each)=>rows.indexOf(each)>at)??rowsOf(grid).pop();if(focusedRow){focus(next);}else if(next&&!rowsOf(grid).some((each)=>each.tabIndex===0)){next.tabIndex=0;}}
function scan(root){const grids=Array.from(root.querySelectorAll(GRID));if(root instanceof HTMLElement&&root.matches(GRID)){grids.unshift(root);}
grids.forEach(prepare);}
function click(event){const target=event.target instanceof Element?event.target:null;if(!target||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey){return;}
const header=target.closest(SORT);const sorted=header&&gridOf(header);if(sorted){event.preventDefault();window.Bails?.fire(sorted,'sort',{key:header.getAttribute('data-antilia-sort')??''});return;}
const row=target.closest(ROW);if(!row||!gridOf(row)){return;}
const action=target.closest(ACTION);if(action&&row.contains(action)){event.preventDefault();send(row,'action',{action:action.getAttribute('data-antilia-tree-action')??''});return;}
const arrow=target.closest(TOGGLE);if(arrow&&row.hasAttribute('aria-expanded')&&(arrow instanceof HTMLAnchorElement||isJson(gridOf(row)))){event.preventDefault();if(isJson(gridOf(row))){focus(row);}
toggle(row);}else if(row.hasAttribute('aria-selected')&&!target.closest(OWN_CLICK)){event.preventDefault();select(row);}}
function keydown(event){const row=event.target instanceof HTMLTableRowElement&&event.target.matches(ROW)?event.target:null;const grid=row&&gridOf(row);if(!row||!grid||event.altKey||event.ctrlKey||event.metaKey){return;}
const rows=rowsOf(grid);const at=rows.indexOf(row);const level=levelOf(row);const expanded=row.getAttribute('aria-expanded');let handled=true;switch(event.key){case'ArrowDown':focus(rows[at+1]);break;case'ArrowUp':focus(rows[at-1]);break;case'Home':focus(rows[0]);break;case'End':focus(rows[rows.length-1]);break;case'ArrowRight':if(expanded==='false'){toggle(row);}else if(expanded==='true'&&rows[at+1]&&levelOf(rows[at+1])>level){focus(rows[at+1]);}
break;case'ArrowLeft':if(expanded==='true'){toggle(row);}else{focus(rows.slice(0,at).reverse().find((each)=>levelOf(each)<level));}
break;case'Enter':case' ':if(row.hasAttribute('aria-selected')){select(row);}else if(expanded!==null){toggle(row);}
break;default:handled=false;}
if(handled){event.preventDefault();}}
function start(){document.addEventListener('click',click);document.addEventListener('keydown',keydown);const bails=window.Bails;bails?.onNodeRemoving((element)=>{const active=document.activeElement;const row=active instanceof HTMLTableRowElement&&element.contains(active)?active:null;const grid=row&&gridOf(row);const key=row?.getAttribute('data-key');if(grid?.id&&key!=null){focused.set(grid.id,key);}});bails?.register(UPDATED_CALL,updated);bails?.onNodeAdded((element)=>scan(element));bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE??'/ajax/call/done',()=>scan(document));scan(document);}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
