/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/tree-grid.ts by widgets/scripts/build.mjs. Apache-2.0. */
const GRID='[data-antilia-tree-grid]';const ROW='tr[data-key]';const TOGGLE='a.antilia-tree-toggle';const LINKS='a.antilia-tree-toggle, a.antilia-tree-content';const OWN_CLICK='input, select, textarea, button, label, .antilia-col-resizer';const LEVEL_PATTERN=/^\d{1,2}$/;const HEIGHT_PATTERN=/^\d{1,4}$/;const focused=new Map();function gridOf(element){return element.closest(GRID);}
function rowsOf(grid){return Array.from(grid.querySelectorAll(ROW)).filter((row)=>gridOf(row)===grid);}
function levelOf(row){const level=row.getAttribute('aria-level')??'';return LEVEL_PATTERN.test(level)?Number(level):1;}
function send(row,event){const grid=gridOf(row);const key=row.getAttribute('data-key');if(grid&&key!==null){window.Bails?.fire(grid,event,{key});}}
function focus(row){if(!row){return;}
const grid=gridOf(row);for(const each of grid?rowsOf(grid):[]){each.tabIndex=each===row?0:-1;}
row.focus();}
function prepare(grid){const height=grid.getAttribute('data-antilia-height')??'';if(HEIGHT_PATTERN.test(height)){grid.style.height=`${height}px`;}
for(const row of rowsOf(grid)){row.querySelector('.antilia-tree-row')?.style.setProperty('--antilia-tree-level',String(levelOf(row)));row.querySelectorAll(LINKS).forEach((link)=>(link.tabIndex=-1));}
const key=grid.id?focused.get(grid.id):undefined;if(key!==undefined){focused.delete(grid.id);focus(rowsOf(grid).find((row)=>row.getAttribute('data-key')===key));}}
function scan(root){const grids=Array.from(root.querySelectorAll(GRID));if(root instanceof HTMLElement&&root.matches(GRID)){grids.unshift(root);}
grids.forEach(prepare);}
function click(event){const target=event.target instanceof Element?event.target:null;const row=target?.closest(ROW);if(!target||!row||!gridOf(row)||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey){return;}
if(target.closest(TOGGLE)){event.preventDefault();send(row,'toggle');}else if(row.hasAttribute('aria-selected')&&!target.closest(OWN_CLICK)){event.preventDefault();send(row,'select');}}
function keydown(event){const row=event.target instanceof HTMLTableRowElement&&event.target.matches(ROW)?event.target:null;const grid=row&&gridOf(row);if(!row||!grid||event.altKey||event.ctrlKey||event.metaKey){return;}
const rows=rowsOf(grid);const at=rows.indexOf(row);const level=levelOf(row);const expanded=row.getAttribute('aria-expanded');let handled=true;switch(event.key){case'ArrowDown':focus(rows[at+1]);break;case'ArrowUp':focus(rows[at-1]);break;case'Home':focus(rows[0]);break;case'End':focus(rows[rows.length-1]);break;case'ArrowRight':if(expanded==='false'){send(row,'toggle');}else if(expanded==='true'&&rows[at+1]&&levelOf(rows[at+1])>level){focus(rows[at+1]);}
break;case'ArrowLeft':if(expanded==='true'){send(row,'toggle');}else{focus(rows.slice(0,at).reverse().find((each)=>levelOf(each)<level));}
break;case'Enter':case' ':if(row.hasAttribute('aria-selected')){send(row,'select');}else if(expanded!==null){send(row,'toggle');}
break;default:handled=false;}
if(handled){event.preventDefault();}}
function start(){document.addEventListener('click',click);document.addEventListener('keydown',keydown);const bails=window.Bails;bails?.onNodeRemoving((element)=>{const active=document.activeElement;const row=active instanceof HTMLTableRowElement&&element.contains(active)?active:null;const grid=row&&gridOf(row);const key=row?.getAttribute('data-key');if(grid?.id&&key!=null){focused.set(grid.id,key);}});bails?.onNodeAdded((element)=>scan(element));bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE??'/ajax/call/done',()=>scan(document));scan(document);}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
