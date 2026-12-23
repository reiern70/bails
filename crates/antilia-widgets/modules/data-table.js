/* The browser side of the widgets of antilia-widgets, built from widgets/src/data-table.ts and widgets/src/rendered/ by widgets/scripts/build.mjs. Apache-2.0. */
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
return{bailsAdapter};})();const{startDataTable}=(()=>{var CALL_NAME=/^[a-z][a-z0-9.-]*$/;var ANSWER_MOST=4e6;var noServer=Object.freeze({name:"none",fire:()=>false,takes:()=>false,onNodeAdded:()=>()=>void 0,onNodeRemoving:()=>()=>void 0,onCall:()=>()=>void 0,register:(name)=>{checkCallName(name);return()=>void 0;},resourceUrl:()=>null,token:()=>null,headers:()=>Object.freeze({})});function checkCallName(name){if(typeof name!=="string"||!CALL_NAME.test(name)){throw new TypeError(`@antilia/rendered: "${String(name)}" is no name of a function an answer calls`);}}
function sameOrigin(url,document){if(url===null||url.trim()===""){return null;}
try{const resolved=new URL(url,document.baseURI);const page=new URL(document.URL);return(resolved.protocol==="http:"||resolved.protocol==="https:")&&resolved.origin===page.origin?url:null;}catch{return null;}}
var TABLE="data-antilia-table";var ACTION="data-dt-action";var UNCHECKED="data-dt-action-unchecked";var INDETERMINATE="data-dt-indeterminate";var MORE="ant-data-table-more";var ROW_BOX="input.ant-data-table-select";var PAGE_BOX="input.ant-data-table-select-page";var SELECTION="data-dt-selection";var SELECTED_CLASS="data-dt-selected-class";var CHOOSER="details.ant-data-table-column-chooser";var COLUMN="data-dt-column";var APPLY="data-dt-apply";var OVERLAY="caption.ant-data-table-overlay";var OVER_PAGE="ant-data-table-overlay-body";var WINDOW=".ant-data-table-overlay-window";var CLOSE="data-dt-close";var CHANGED="data-dt-changed";var BODY=".ant-data-table-body";var HEIGHT="data-dt-body-height";var HEIGHT_PATTERN=/^\d{1,4}(\.\d{1,4})?(px|%|rem|em|vh)$/;var ROWS="table.ant-data-table-rows";var COLGROUP="colgroup.ant-data-table-colgroup";var WIDTH="data-dt-width";var WIDTH_PATTERN=/^(\d{1,3}(\.\d{1,6})?%|\d{1,4}(\.\d{1,4})?(px|rem|em))$/;var FILL="data-dt-fill";var HEADERS="tr.ant-data-table-headers";var FILLER="ant-data-table-filler";var VALUE_MOST=256;var EVENT="action";var TOP="antilia-table-top";var ROWS_CALL="antilia-table-rows";var TEMPLATE="template.ant-data-table-row-template";var ROWS_URL="data-dt-rows";var FIRST="data-dt-first";var COUNT="data-dt-count";var ITEM_COUNT="data-dt-item-count";var RECOUNT="data-dt-recount";var POLL="data-dt-poll";var POLL_PATTERN=/^[1-9]\d{3,6}$/;var FIELD="data-dt-field";var CHECKED="data-dt-checked";var FILLS="data-dt-attr-";var FILLED={"aria-label":null,"aria-description":null,title:null,alt:["img","area","input"],value:["input","option","button","progress","meter"],href:["a","area"],"data-antilia-copy":null};var CLASS="data-dt-class";var CLASS_TOKEN=/^[A-Za-z][A-Za-z0-9_-]{0,63}$/;var LINK_SCHEMES=["mailto:","tel:"];var ROWS_ERROR="tr.ant-data-table-rows-error";var ACTION_DISABLED="ant-data-table-action-disabled";var UNAVAILABLE="data-dt-unavailable";var COUNT_MOST=1e3;var TEXT_MOST=1e3;var started=new WeakMap();function tableOf(element){return element.closest(`table[${TABLE}]`);}
function keyOf(element,table){const row=element.closest("tr[data-key]");return row&&tableOf(row)===table?row.getAttribute("data-key"):null;}
function send(page,element,action,value=null){const table=tableOf(element);if(!table||!action||!page.adapter.takes(table,EVENT)||value!==null&&value.length>VALUE_MOST){return false;}
const key=keyOf(element,table);const fields={action,...key===null?{}:{key},...value===null?{}:{value}};return page.adapter.fire(table,EVENT,fields);}
function disabled(element){return element.getAttribute("aria-disabled")==="true";}
function clicked(page,event){const target=event.target;closeChoosers(page,target instanceof Node?target:null);if(!(target instanceof Element)){return;}
const column=target.closest(`${CHOOSER} [${COLUMN}]`);if(column&&tableOf(column)){column.setAttribute("aria-pressed",String(column.getAttribute("aria-pressed")!=="true"));updateChooser(column.closest(CHOOSER));return;}
const element=target.closest(`[${ACTION}]`);if(!element||element instanceof HTMLInputElement||element instanceof HTMLSelectElement||!tableOf(element)){return;}
if(disabled(element)){event.preventDefault();return;}
const chooser=element.hasAttribute(APPLY)?element.closest(CHOOSER):null;if(send(page,element,element.getAttribute(ACTION),chooser?chosen(chooser):null)){event.preventDefault();if(chooser){chooser.open=false;}}}
function changed(page,event){const field=event.target;if(field instanceof HTMLSelectElement&&field.hasAttribute(ACTION)&&tableOf(field)&&!disabled(field)){send(page,field,field.getAttribute(ACTION),field.value);return;}
if(!(field instanceof HTMLInputElement)||field.type!=="checkbox"||!field.hasAttribute(ACTION)){return;}
select(field);const action=field.checked?field.getAttribute(ACTION):field.getAttribute(UNCHECKED)??field.getAttribute(ACTION);send(page,field,action);}
function rowsOf(table){return Array.from(table.querySelectorAll("tr[data-key]")).filter((row)=>tableOf(row)===table);}
function boxOf(row){return Array.from(row.querySelectorAll(ROW_BOX)).find((box)=>box.closest("tr")===row)??null;}
function select(box){const table=tableOf(box);if(!table||!(box.matches(ROW_BOX)||box.matches(PAGE_BOX))){return;}
const rows=rowsOf(table);const boxes=rows.map(boxOf);if(box.matches(PAGE_BOX)){boxes.forEach((each)=>{if(each){each.checked=box.checked;}});}else if(box.checked&&table.getAttribute(SELECTION)==="one"){boxes.forEach((each)=>{if(each&&each!==box){each.checked=false;}});}
const classes=(table.getAttribute(SELECTED_CLASS)??"selected").split(/\s+/).filter(Boolean);rows.forEach((row,index)=>{const checked=boxes[index]?.checked??false;classes.forEach((name)=>row.classList.toggle(name,checked));});markPage(table,boxes);}
function markPage(table,boxes){const page=Array.from(table.querySelectorAll(PAGE_BOX)).find((each)=>tableOf(each)===table);if(page){const shown=boxes.filter((each)=>each!==null);const checked=shown.filter((each)=>each.checked).length;page.checked=shown.length>0&&checked===shown.length;page.indeterminate=checked>0&&checked<shown.length;}}
function chosen(chooser){return Array.from(chooser.querySelectorAll(`[${COLUMN}][aria-pressed="true"]`)).map((column)=>column.getAttribute(COLUMN)).join(",");}
function updateChooser(chooser){const apply=chooser.querySelector(`button[${APPLY}]`);if(apply){apply.disabled=chooser.querySelector(`[${COLUMN}][aria-pressed="true"]`)===null;}}
function closeChoosers(page,target){for(const chooser of page.document.querySelectorAll(`table[${TABLE}] ${CHOOSER}[open]`)){if(!target||!chooser.contains(target)){chooser.open=false;}}}
function changedIn(element){if(element.querySelector(`[${CHANGED}]`)){return true;}
return Array.from(element.querySelectorAll("input, select, textarea")).some((field)=>{if(field instanceof HTMLInputElement&&(field.type==="checkbox"||field.type==="radio")){return field.checked!==field.defaultChecked;}
if(field instanceof HTMLSelectElement){const options=Array.from(field.options);const preset=options.some((option)=>option.defaultSelected);return options.some((option,index)=>option.selected!==(option.defaultSelected||!preset&&!field.multiple&&index===0));}
return field.value!==field.defaultValue;});}
function pressed(page,event){const target=event.target;if(event.key!=="Escape"||!(target instanceof Element)||!tableOf(target)){return;}
const chooser=target.closest(CHOOSER);if(chooser?.open){event.preventDefault();chooser.open=false;chooser.querySelector("summary")?.focus();return;}
const overlay=target.closest(OVERLAY);if(overlay&&!overlay.hidden){event.preventDefault();if(!changedIn(overlay)){send(page,overlay,overlay.getAttribute(CLOSE));}}}
function place(root){for(const box of root.querySelectorAll(`table[${TABLE}] > ${OVERLAY}:not([hidden]) > ${WINDOW}`)){const table=tableOf(box);if(!table||box.parentElement.classList.contains(OVER_PAGE)){continue;}
const margin=16;const highest=Math.max(margin,table.offsetHeight-box.offsetHeight-margin);box.style.top=`${Math.min(Math.max(margin, margin - table.getBoundingClientRect().top), highest)}px`;}}
function mark(root){for(const box of root.querySelectorAll(`table[${TABLE}] input[type="checkbox"][${ACTION}]`)){box.indeterminate=box.hasAttribute(INDETERMINATE);}}
function seen(page,entries){for(const entry of entries){const table=tableOf(entry.target);if(!entry.isIntersecting||!table||page.loading.has(table)||!entry.target.isConnected){continue;}
if(templateOf(table)){load(page,table,true);continue;}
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
function bodyOf(table){const body=Array.from(table.querySelectorAll(BODY)).find((each)=>tableOf(each)===table);const rows=body?.querySelector(ROWS);return body&&rows?{body,rows}:null;}
function headersOf(table){const row=Array.from(table.querySelectorAll(HEADERS)).find((each)=>tableOf(each)===table);return row?Array.from(row.cells):[];}
function colsOf(table,selector=COLGROUP){const colgroup=Array.from(table.children).find((each)=>each.matches(selector));return colgroup?Array.from(colgroup.children).filter((each)=>each instanceof HTMLTableColElement):[];}
function heightOf(table,value){if(value===null||!HEIGHT_PATTERN.test(value)){return"";}
if(!value.endsWith("%")){return value;}
const parent=table.parentElement;const height=parent.clientHeight;table.style.display="none";const without=parent.clientHeight;table.style.removeProperty("display");return without===height&&height>0?`${height * parseFloat(value) / 100}px`:"";}
function measure(table,body,rows,fill2=table.hasAttribute(FILL)){const cols=colsOf(rows,"colgroup");const saved=cols.map((col)=>col.style.width);const width=rows.style.width;cols.forEach((col)=>col.style.removeProperty("width"));body.style.width=`${table.parentElement?.clientWidth ?? 0}px`;rows.style.width=fill2?"":"max-content";rows.style.tableLayout="auto";const copies=rows.createTHead().insertRow();for(const header of headersOf(table)){const copy=header.cloneNode(true);copy.removeAttribute("id");copy.querySelectorAll("[id]").forEach((element)=>element.removeAttribute("id"));copies.appendChild(copy);}
const widths=Array.from(copies.cells).map((cell)=>cell.getBoundingClientRect().width);copies.parentElement.remove();rows.style.removeProperty("table-layout");rows.style.width=width;body.style.removeProperty("width");cols.forEach((col,index)=>col.style.width=saved[index]);return widths;}
function measureColumns(cells,fill2){const table=cells.length>0?tableOf(cells[0]):null;const found=table?bodyOf(table):null;if(!table||!found){return[];}
const headers=headersOf(table);const widths=measure(table,found.body,found.rows,fill2??table.hasAttribute(FILL));return cells.map((cell)=>widths[headers.indexOf(cell)]??cell.getBoundingClientRect().width);}
function size(page,table){const cols=colsOf(table);const widths=cols.map((col)=>col.getAttribute(WIDTH));const fill2=table.hasAttribute(FILL);if(widths.some((width)=>width!==null)){cols.forEach((col,index)=>{const width=widths[index];col.style.width=width!==null&&WIDTH_PATTERN.test(width)?width:"";});table.style.tableLayout="fixed";}else{const found=bodyOf(table);if(cols.length>0&&found&&!page.fitted.has(table)&&rowsOf(table).length>0){page.fitted.add(table);const measured=measure(table,found.body,found.rows);const total=measured.reduce((sum,width)=>sum+width,0);cols.forEach((col,index)=>{const width=measured[index]??0;col.style.width=fill2?`${total > 0 ? width / total * 100 : 0}%`:`${width}px`;});table.style.tableLayout="fixed";table.style.width=fill2?"100%":`${total}px`;}}
if(fill2){table.style.width=fillWidth(table,widths);}}
var FILLER_LEAST=48;function fillWidth(table,widths){const headers=headersOf(table);const last=widths.length-1;if(last<1||widths[last]!==null||!headers[last]?.classList.contains(FILLER)){return"100%";}
const pixels=widths.slice(0,last).map((width)=>width?.match(/^(\d{1,4}(?:\.\d{1,4})?)px$/));if(!pixels.every((match)=>match)){return"100%";}
const style=table.ownerDocument.defaultView.getComputedStyle(table);const spacing=style.borderCollapse==="collapse"?0:(parseFloat(style.borderSpacing)||0)*(widths.length+1);const total=pixels.reduce((sum,match)=>sum+Number(match[1]),0)+FILLER_LEAST+spacing;return`max(100%, ${Math.round(total)}px)`;}
function layout(page,table){size(page,table);const found=bodyOf(table);if(!found){return;}
const{body,rows}=found;const classes=`${table.className} ant-data-table-rows`.trim();if(rows.className!==classes){rows.className=classes;}
const height=heightOf(table,body.getAttribute(HEIGHT));if(height===""){body.style.removeProperty("height");}else{body.style.height=height;}
const headers=headersOf(table);const widths=headers.map((header)=>header.getBoundingClientRect().width);const last=headers.length-1;if(last>=0&&headers[last].classList.contains(FILLER)){widths[last]=Math.max(0,widths[last]-(body.offsetWidth-body.clientWidth));}
colsOf(rows,"colgroup").forEach((col,index)=>{col.style.width=index<widths.length?`${widths[index]}px`:"";});const style=table.ownerDocument.defaultView.getComputedStyle(table);const spacing=style.borderCollapse==="collapse"?0:parseFloat(style.borderSpacing)||0;rows.style.borderSpacing=style.borderSpacing;rows.style.marginLeft=`${-spacing}px`;rows.style.width=`${widths.reduce((sum, width) => sum + width, 0) + spacing * (widths.length + 1)}px`;}
function laidOut(page){return Array.from(page.document.querySelectorAll(`table[${TABLE}]`)).filter((table)=>table.hasAttribute(FILL)||bodyOf(table)!==null||colsOf(table).length>0);}
function arrange(page){const tables=laidOut(page);tables.forEach((table)=>layout(page,table));if(page.resizing){page.resizing.disconnect();for(const table of tables.filter((each)=>bodyOf(each)!==null)){page.resizing.observe(table);headersOf(table).forEach((header)=>page.resizing.observe(header));}}}
function isObject(value){return typeof value==="object"&&value!==null&&!Array.isArray(value);}
function isCount(value,least){return typeof value==="number"&&Number.isInteger(value)&&value>=least;}
function rowOf(sent){if(!isObject(sent)){return null;}
const{key,number,selected,data,hiddenActions,disabledActions}=sent;if(typeof key!=="string"||key===""||Array.from(key).length>VALUE_MOST||!isObject(data)||number!==void 0&&!isCount(number,1)||selected!==void 0&&typeof selected!=="boolean"||hiddenActions!==void 0&&!(Array.isArray(hiddenActions)&&hiddenActions.every((each)=>typeof each==="string"))||disabledActions!==void 0&&!(isObject(disabledActions)&&Object.values(disabledActions).every((each)=>typeof each==="string"))){return null;}
return{key,number:number??null,selected:selected??null,data,hidden:hiddenActions??[],disabled:new Map(Object.entries(disabledActions??{}).map(([name,reason])=>[name,cut(reason)]))};}
function answerOf(sent,most){if(!isObject(sent)||!Array.isArray(sent.rows)||sent.rows.length>COUNT_MOST||!isCount(sent.itemCount,0)||sent.currentPage!==void 0&&!isCount(sent.currentPage,0)||sent.footer!==void 0&&sent.footer!==null&&!isObject(sent.footer)||sent.top!==void 0&&typeof sent.top!=="boolean"){return null;}
const rows=sent.rows.map(rowOf);if(rows.some((row)=>row===null)){return null;}
return{rows:rows.slice(0,Math.max(0,most)),itemCount:sent.itemCount,currentPage:sent.currentPage??null,footer:sent.footer,top:sent.top===true};}
function cut(text){return text.length>TEXT_MOST?Array.from(text).slice(0,TEXT_MOST).join(""):text;}
function textOf(value){if(typeof value==="string"){return cut(value);}
return typeof value==="number"&&Number.isFinite(value)||typeof value==="boolean"?String(value):"";}
function valueAt(data,path){let value=data;for(const name of path.split(".")){if(typeof value!=="object"||value===null||!Object.hasOwn(value,name)){return void 0;}
value=value[name];}
return value;}
function rowValue(row,path){switch(path){case"@number":return row.number;case"@key":return row.key;case"@selected":return row.selected===true;default:return valueAt(row.data,path);}}
function numberOr(value,otherwise){return value!==null&&/^-?\d+(\.\d+)?$/.test(value)?Number(value):otherwise;}
function setFilled(element,name,text){const on=FILLED[name];const tag=element.localName;if(on===void 0||on!==null&&!on.includes(tag)){return;}
if(name==="href"){if(linkOf(text,element.ownerDocument)===null){element.removeAttribute(name);}else{element.setAttribute(name,text);}
return;}
if(name==="value"&&(tag==="progress"||tag==="meter")){const value=numberOr(text,NaN);const least=tag==="meter"?numberOr(element.getAttribute("min"),0):0;if(value>=least&&value<=numberOr(element.getAttribute("max"),1)){element.setAttribute(name,text);}else{element.removeAttribute(name);}
return;}
element.setAttribute(name,text);}
function linkOf(url,document){try{if(LINK_SCHEMES.includes(new URL(url,document.baseURI).protocol)){return url;}}catch{return null;}
return sameOrigin(url,document);}
function fill(element,of){for(const field of element.querySelectorAll(`[${FIELD}]`)){field.textContent=textOf(of(field.getAttribute(FIELD)));}
for(const each of element.querySelectorAll(`[${CLASS}]`)){const token=textOf(of(each.getAttribute(CLASS)));if(CLASS_TOKEN.test(token)){each.classList.add(token);}}
const filling=Object.keys(FILLED).map((name)=>`[${FILLS}${name}]`).join(", ");for(const each of element.querySelectorAll(filling)){for(const name of Object.keys(FILLED)){const pattern=each.getAttribute(`${FILLS}${name}`);if(pattern!==null){setFilled(each,name,cut(pattern.replace(/\{\{\s*([^{}\s]+)\s*\}\}/g,(_,path)=>textOf(of(path)))));}}}
for(const box of element.querySelectorAll(`input[${CHECKED}]`)){box.checked=box.defaultChecked=of(box.getAttribute(CHECKED))===true;}}
function restrict(copy,row){for(const element of Array.from(copy.querySelectorAll(`[${ACTION}]`))){const action=element.getAttribute(ACTION);const hidden=row.hidden.includes(action);const reason=row.disabled.get(action);if(!hidden&&reason===void 0){continue;}
if(element.getAttribute(UNAVAILABLE)==="text"){element.replaceWith(...Array.from(element.childNodes));}else if(hidden){element.remove();}else{element.setAttribute("aria-disabled","true");element.classList.add(ACTION_DISABLED);if(reason){element.setAttribute("title",reason);element.setAttribute("aria-description",reason);}}}}
function templateOf(table){return Array.from(table.querySelectorAll(TEMPLATE)).find((each)=>tableOf(each)===table)??null;}
function selectedClasses(table){return(table.getAttribute(SELECTED_CLASS)??"selected").split(/\s+/).filter(Boolean);}
var origins=new WeakMap();function copyOf(template,row,index,classes){const source=Array.from(template.content.children).find((each)=>each.localName==="tr");if(!source){return null;}
const copy=template.ownerDocument.importNode(source,true);const sources=source.querySelectorAll("*");copy.querySelectorAll("*").forEach((each,at)=>origins.set(each,sources[at]));origins.set(copy,source);copy.setAttribute("data-key",row.key);if(row.number!==null){copy.setAttribute("data-number",String(row.number));}
fill(copy,(path)=>rowValue(row,path));restrict(copy,row);copy.classList.add(index%2===0?"even":"odd");const box=boxOf(copy);if(box){box.checked=box.defaultChecked=row.selected;}
classes.forEach((name)=>copy.classList.toggle(name,row.selected));return copy;}
function isSelected(row,classes){return boxOf(row)?.checked??classes.every((name)=>row.classList.contains(name));}
function markPageBox(table){const boxes=rowsOf(table).map(boxOf).filter((box)=>box!==null);const pageBox=Array.from(table.querySelectorAll(PAGE_BOX)).find((box)=>tableOf(box)===table);if(pageBox){const checked=boxes.filter((box)=>box.checked).length;pageBox.defaultChecked=boxes.length>0&&checked===boxes.length;pageBox.toggleAttribute(INDETERMINATE,checked>0&&checked<boxes.length);}}
function count(template,name){const value=template.getAttribute(name);return value!==null&&/^\d{1,15}$/.test(value)?Number(value):null;}
function windowOf(table,template,more){const first=count(template,FIRST)??0;const size2=Math.min(COUNT_MOST,Math.max(1,count(template,COUNT)??COUNT_MOST));const shown=rowsOf(table).length;return more?{first:first+shown,count:size2}:{first,count:Math.min(COUNT_MOST,Math.max(size2,shown))};}
function errorOf(table){return Array.from(table.querySelectorAll(ROWS_ERROR)).find((each)=>tableOf(each)===table)??null;}
function failed(table){table.removeAttribute("aria-busy");const error=errorOf(table);if(error){error.hidden=false;}}
function show(page,table,template,answer,more){table.removeAttribute("aria-busy");const body=template.parentElement;const classes=selectedClasses(table);const shown=rowsOf(table);const selected=new Set(shown.filter((row)=>isSelected(row,classes)).map((row)=>row.getAttribute("data-key")));const last=Array.from(body.children).find((each)=>each.matches(`tr.${MORE}`))??null;const before=more?shown.length:0;const kept=new Map(more?[]:shown.map((row)=>[row.getAttribute("data-key"),row]));const gone=new Set(more?[]:shown);let at=more?last:shown[0]??last;answer.rows.forEach((row,index)=>{const copy=copyOf(template,{...row,selected:row.selected??selected.has(row.key)},before+index,classes);if(!copy){return;}
const old=kept.get(row.key);kept.delete(row.key);const placed=old&&adopt(old,copy)?old:copy;if(placed===old){gone.delete(old);rewrite(old,copy);}
if(placed===at){at=at.nextElementSibling;return;}
if(old===at){at=at.nextElementSibling;}
body.insertBefore(placed,at);});gone.forEach((row)=>row.remove());markPageBox(table);if(last&&rowsOf(table).length>=answer.itemCount){unwatch(page,last);last.remove();}
const footer=Array.from(table.querySelectorAll("tfoot > tr.ant-data-table-footer")).find((each)=>tableOf(each)===table);if(footer&&answer.footer!==void 0){fill(footer,(path)=>valueAt(answer.footer,path));}
const error=errorOf(table);if(error){error.hidden=true;}
const items=count(template,ITEM_COUNT);const size2=count(template,COUNT);const current=size2?Math.floor((count(template,FIRST)??0)/size2):null;if(more||items!==null&&items!==answer.itemCount||current!==null&&answer.currentPage!==null&&answer.currentPage!==current){template.setAttribute(ITEM_COUNT,String(answer.itemCount));send(page,template,template.getAttribute(RECOUNT));}
if(answer.top&&table.getBoundingClientRect().top<0){table.scrollIntoView({block:"start"});}
updated(page);}
function load(page,table,more=false){const template=templateOf(table);if(!template||more&&page.fetching.has(table)){return;}
page.fetching.get(table)?.abort();const asked=windowOf(table,template,more);const url=page.adapter.resourceUrl(template.getAttribute(ROWS_URL)??"",asked);if(url===null){page.fetching.delete(table);failed(table);return;}
const controller=new AbortController();page.fetching.set(table,controller);table.setAttribute("aria-busy","true");const ours=()=>page.fetching.get(table)===controller;fetch(url,{signal:controller.signal,credentials:"same-origin",cache:"no-store",headers:{...page.adapter.headers(),Accept:"application/json"}}).then((response)=>{const length=Number(response.headers.get("Content-Length")??0);if(!response.ok||!/^application\/json\b/i.test(response.headers.get("Content-Type")??"")||length>ANSWER_MOST){throw new Error(`the rows were not answered: ${response.status}`);}
return response.text();}).then((text)=>{if(text.length>ANSWER_MOST){throw new Error("the rows answered are too long");}
const answer=answerOf(JSON.parse(text),asked.count);if(!answer){throw new Error("the rows answered are of another shape");}
if(ours()){page.fetching.delete(table);if(table.isConnected){show(page,table,template,answer,more);}}}).catch(()=>{if(ours()){page.fetching.delete(table);failed(table);}});}
function lengthOf(value){try{return JSON.stringify(value)?.length??Infinity;}catch{return Infinity;}}
function adopt(shown,copy){if(origins.has(shown)){return origins.get(shown)===origins.get(copy);}
const ours=[shown,...shown.querySelectorAll("*")];const theirs=[copy,...copy.querySelectorAll("*")];if(ours.length!==theirs.length||ours.some((each,at)=>each.localName!==theirs[at].localName||each.childElementCount!==theirs[at].childElementCount||each.getAttribute(ACTION)!==theirs[at].getAttribute(ACTION))){return false;}
ours.forEach((each,at)=>{const origin=origins.get(theirs[at]);if(origin){origins.set(each,origin);}});return true;}
function removeUpTo(from,to){for(let next=from;next&&next!==to;){const gone=next;next=gone.nextSibling;gone.remove();}}
function rewrite(shown,copy){for(const name of shown.getAttributeNames()){if(!copy.hasAttribute(name)){shown.removeAttribute(name);}}
for(const name of copy.getAttributeNames()){const value=copy.getAttribute(name);if(name!=="style"&&shown.getAttribute(name)!==value){shown.setAttribute(name,value);}}
let next=shown.firstChild;for(const child of Array.from(copy.childNodes)){const origin=child instanceof Element?origins.get(child):void 0;const like=origin&&Array.from(shown.children).find((each)=>origins.get(each)===origin);if(like){removeUpTo(next,like);rewrite(like,child);next=like.nextSibling;}else if(child instanceof Text&&next instanceof Text){if(next.data!==child.data){next.data=child.data;}
next=next.nextSibling;}else{shown.insertBefore(child,next);}}
removeUpTo(next,null);if(shown instanceof HTMLInputElement&&copy instanceof HTMLInputElement){shown.checked=copy.checked;if(shown.value!==copy.value){shown.value=copy.value;}}else if(shown instanceof HTMLTextAreaElement&&copy instanceof HTMLTextAreaElement){shown.value=copy.value;}else if(shown instanceof HTMLOptionElement&&copy instanceof HTMLOptionElement){shown.selected=copy.selected;}}
function replaceRow(page,table,template,row){const rows=rowsOf(table);const shown=rows.find((each)=>each.getAttribute("data-key")===row.key);if(!shown){return;}
const kept=Number(shown.getAttribute("data-number"));const copy=copyOf(template,{...row,number:row.number??(kept>=1?kept:null),selected:row.selected??isSelected(shown,selectedClasses(table))},rows.indexOf(shown),selectedClasses(table));if(copy){if(adopt(shown,copy)){rewrite(shown,copy);}else{shown.replaceWith(copy);}
markPageBox(table);updated(page);}}
function rowsCalled(page,sent){const{id,answer,row}=isObject(sent)?sent:{};const table=typeof id==="string"?page.document.getElementById(id):null;const template=table&&tableOf(table)===table?templateOf(table):null;if(!table||!template){return;}
if(row!==void 0){const read2=lengthOf(row)>ANSWER_MOST?null:rowOf(row);if(read2){replaceRow(page,table,template,read2);}else{failed(table);}
return;}
if(answer===void 0){load(page,table);return;}
page.fetching.get(table)?.abort();page.fetching.delete(table);const read=lengthOf(answer)>ANSWER_MOST?null:answerOf(answer,windowOf(table,template,false).count);if(read){show(page,table,template,read,false);}else{failed(table);}}
function poll(page,table,template){const every=template.getAttribute(POLL);if(page.polls.has(table)||every===null||!POLL_PATTERN.test(every)){return;}
page.polls.set(table,setTimeout(()=>{page.polls.delete(table);if(table.isConnected){if(!page.fetching.has(table)){load(page,table);}
poll(page,table,template);}},Number(every)));}
function scan(page){for(const table of page.document.querySelectorAll(`table[${TABLE}]`)){const template=templateOf(table);if(!template){continue;}
if(sameOrigin(template.getAttribute(ROWS_URL),page.document)===null){failed(table);continue;}
if(table.getAttribute("aria-busy")==="true"&&!page.fetching.has(table)){load(page,table);}
poll(page,table,template);}}
function updated(page){mark(page.document);for(const table of page.document.querySelectorAll(`table[${TABLE}]`)){const boxes=rowsOf(table).map(boxOf);if(boxes.some((box)=>box!==null)){markPage(table,boxes);}}
refocus(page);watch(page,page.document);arrange(page);place(page.document);page.document.querySelectorAll(`table[${TABLE}] ${CHOOSER}`).forEach(updateChooser);scan(page);}
function startDataTable(adapter,document=window.document){const running=started.get(document);if(running){return running;}
const view=document.defaultView??window;const page={adapter,document,loading:new WeakSet(),observer:null,focused:null,resizing:null,fitted:new WeakSet(),listening:new AbortController(),fetching:new Map(),polls:new Map()};if(typeof view.IntersectionObserver==="function"){page.observer=new view.IntersectionObserver((entries)=>seen(page,entries));}
if(typeof view.ResizeObserver==="function"){page.resizing=new view.ResizeObserver((entries)=>{for(const table of new Set(entries.map(({target})=>tableOf(target)))){if(table?.isConnected){layout(page,table);}}});}
const{signal}=page.listening;document.addEventListener("click",(event)=>clicked(page,event),{signal});document.addEventListener("change",(event)=>changed(page,event),{signal});document.addEventListener("focusin",(event)=>focused(page,event),{signal});document.addEventListener("keydown",(event)=>pressed(page,event),{signal});const unsubscribe=[adapter.register(TOP,(sent)=>top(page,sent)),adapter.register(ROWS_CALL,(sent)=>rowsCalled(page,sent)),adapter.onCall((call,phase)=>{if(phase==="done"){const table=tableOf(call.element);if(table){page.loading.delete(table);}
updated(page);}}),adapter.onNodeRemoving((element)=>unwatch(page,element))];mark(document);watch(page,document);arrange(page);place(document);scan(page);const stop=()=>{if(started.get(document)===stop){started.delete(document);page.listening.abort();page.observer?.disconnect();page.resizing?.disconnect();page.fetching.forEach((each)=>each.abort());page.fetching.clear();page.polls.forEach((each)=>clearTimeout(each));unsubscribe.forEach((each)=>each());}};started.set(document,stop);return stop;}
return{startDataTable};})();const MORE='_antilia-more';const MORE_ROW='tr.ant-data-table-more';const ADDED_CALL='antilia-table-added';const MOST_SENT=1024;const RECOUNT='_antilia-recount';const CANCEL='caption.ant-data-table-overlay [data-dt-action="_antilia-close-overlay"]';function focusQuestion(element){const cancel=element.querySelector(CANCEL);if(cancel){queueMicrotask(()=>cancel.focus());}}
function shown(table){return{shown:String(rowsOf(table,'tr[data-key]').length),more:rowsOf(table,MORE_ROW).length>0?'1':'0'};}
function rowsOf(table,selector){return Array.from(table.querySelectorAll(selector)).filter((row)=>row.closest('table[data-antilia-table]')===table);}
function showing(table){const rows=rowsOf(table,'tr[data-key]');const last=rows.at(-1)?.getAttribute('data-key')??'';return last.length>MOST_SENT?{}:{shown:String(rows.length),last};}
function added(target){const table=typeof target?.id==='string'?document.getElementById(target.id):null;const box=table&&document.getElementById(`${table.id}:rows`);if(!table||!box||box.parentElement!==table){return;}
const own=(row)=>!box.contains(row);const last=rowsOf(table,MORE_ROW).find(own);const keys=new Set(rowsOf(table,'tr[data-key]').filter(own).map((row)=>row.getAttribute('data-key')));for(const row of rowsOf(table,'tr[data-key]')){if(!own(row)&&!keys.has(row.getAttribute('data-key'))){last?.before(row);}}
if(!box.querySelector(MORE_ROW)){last?.remove();}
box.remove();}
function rowsVeiled(adapter){return{...adapter,fire(table,event,fields){if(fields?.action===RECOUNT){return adapter.fire(table,event,{...fields,...shown(table)});}
const sent=fields?.action===MORE?{...fields,...showing(table)}:fields;const own=fields?.key!==undefined||fields?.action===MORE;const rows=own&&table.id?document.getElementById(`${table.id}-rows`):null;return rows&&window.Bails
?window.Bails.fire(table,event,sent,rows)
:adapter.fire(table,event,sent);}};}
bailsAdapter().onNodeAdded(focusQuestion);focusQuestion(document);bailsAdapter().register(ADDED_CALL,(sent)=>added(sent));document.addEventListener('dragstart',(event)=>{const target=event.target instanceof Element?event.target:(event.target)?.parentElement;if(target?.closest('a.ant-data-table-sort, a.ant-data-table-sort-arrows')){event.preventDefault();}});startDataTable(rowsVeiled(bailsAdapter()));
