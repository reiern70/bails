/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/data-table.ts by widgets/scripts/build.mjs. Apache-2.0. */
const TABLE='data-antilia-table';const ACTION='data-dt-action';const UNCHECKED='data-dt-action-unchecked';const INDETERMINATE='data-dt-indeterminate';const ON_ACTION='data-bails-on-action';const MORE='ant-data-table-more';const EVENT='action';const TOP='antilia-table-top';function tableOf(element){return element.closest(`table[${TABLE}]`);}
function keyOf(element,table){const row=element.closest('tr[data-key]');return row&&tableOf(row)===table?row.getAttribute('data-key'):null;}
function send(element,action){const table=tableOf(element);if(!table||!action||!table.hasAttribute(ON_ACTION)){return false;}
const fields={action};const key=keyOf(element,table);if(key!==null){fields.key=key;}
return window.Bails?.fire(table,EVENT,fields)??false;}
function disabled(element){return element.getAttribute('aria-disabled')==='true';}
document.addEventListener('click',(event)=>{const target=event.target;const element=target instanceof Element?target.closest(`[${ACTION}]`):null;if(!element||element instanceof HTMLInputElement||!tableOf(element)){return;}
if(disabled(element)){event.preventDefault();return;}
if(send(element,element.getAttribute(ACTION))){event.preventDefault();}});document.addEventListener('change',(event)=>{const input=event.target;if(!(input instanceof HTMLInputElement)||input.type!=='checkbox'||!input.hasAttribute(ACTION)){return;}
const action=input.checked?input.getAttribute(ACTION):(input.getAttribute(UNCHECKED)??input.getAttribute(ACTION));send(input,action);});function mark(root){for(const box of root.querySelectorAll(`table[${TABLE}] input[type="checkbox"][${ACTION}]`)){box.indeterminate=box.hasAttribute(INDETERMINATE);}}
const loading=new WeakSet();const observer=typeof IntersectionObserver==='function'
?new IntersectionObserver((entries)=>{for(const entry of entries){const table=tableOf(entry.target);if(!entry.isIntersecting||!table||loading.has(table)||!entry.target.isConnected){continue;}
const link=entry.target.querySelector(`[${ACTION}]`);if(link&&send(link,link.getAttribute(ACTION))){loading.add(table);}}})
:null;function watch(root){if(!observer){return;}
for(const row of root.querySelectorAll(`table[${TABLE}] tr.${MORE}`)){observer.unobserve(row);observer.observe(row);}}
function unwatch(element){if(!observer){return;}
const rows=element.matches(`tr.${MORE}`)?[element]:Array.from(element.querySelectorAll(`tr.${MORE}`));for(const row of rows){observer.unobserve(row);}}
let focused=null;document.addEventListener('focusin',(event)=>{const target=event.target;const table=target instanceof Element?tableOf(target):null;focused=target instanceof Element&&table&&table.id!==''
?{element:target,table:table.id,key:keyOf(target,table),action:target.getAttribute(ACTION)}
:null;});function refocus(){const last=focused;if(!last||(last.element.isConnected&&!disabled(last.element))){return;}
const active=document.activeElement;if(active&&active!==document.body&&active!==last.element&&active.isConnected){return;}
const table=document.getElementById(last.table);if(!table||tableOf(table)!==table){return;}
let target=null;if(last.action!==null){const like=Array.from(table.querySelectorAll(`[${ACTION}]`)).filter((element)=>element.getAttribute(ACTION)===last.action&&tableOf(element)===table&&!disabled(element));target=like.find((element)=>last.key!==null&&keyOf(element,table)===last.key)??like[0]??null;}
if(!target){target=table;if(!table.hasAttribute('tabindex')){table.tabIndex=-1;}}
target.focus({preventScroll:true});}
function top(id){const table=typeof id==='string'?document.getElementById(id):null;if(table&&table.getBoundingClientRect().top<0){table.scrollIntoView({block:'start'});}}
function updated(){mark(document);refocus();watch(document);}
const client=window.Bails;if(client){client.register(TOP,top);client.Event.subscribe(client.Event.Topic.AJAX_CALL_DONE??'/ajax/call/done',(_event,call)=>{if(call?.element instanceof Element){const table=tableOf(call.element);if(table){loading.delete(table);}}
updated();});client.onNodeRemoving(unwatch);}
mark(document);watch(document);
