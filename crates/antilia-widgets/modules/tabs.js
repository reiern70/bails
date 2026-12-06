/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/tabs.ts by widgets/scripts/build.mjs. Apache-2.0. */
const HOST='data-antilia-tabs';const SELECT='select';const EVENT='data-bails-on-select';const LIST='antilia-tabs-list';const TAB='antilia-tab';const BUTTON='antilia-tab-button';const PANELS='antilia-tabs-panels';const PANEL='antilia-tabs-panel';const OVERFLOW='antilia-tabs-overflow';const OVERFLOW_BUTTON='antilia-tabs-overflow-button';const SUBMENU='antilia-menu-submenu';const ENTRY='antilia-menu-submenu-link';const CURRENT_CLASSES='data-current-classes';const LOAD='data-load';const MENU_X='--antilia-menu-x';const MENU_Y='--antilia-menu-y';const MENU_MAX_HEIGHT='--antilia-menu-max-height';const MARGIN=4;const choosing=new WeakMap();const taken=new WeakSet();let open=null;const looked=new Set();let looking=false;function rootOf(node){return node instanceof Element?node.closest(`[${HOST}]`):null;}
function listOf(root){return root.querySelector(`:scope > .${LIST}`);}
function linksOf(root){return Array.from(root.querySelectorAll(`:scope > .${LIST} > .${TAB} > a.${BUTTON}`));}
function keyOf(link){return link.parentElement?.getAttribute('data-tab')??'';}
function linkOf(root,key){return linksOf(root).find((link)=>keyOf(link)===key);}
function shownOf(root){const link=linksOf(root).find((each)=>each.getAttribute('aria-selected')==='true');return link?keyOf(link):'';}
function panelsOf(root){return Array.from(root.querySelectorAll(`:scope > .${PANELS} > .${PANEL}`));}
function menuOf(root){const container=root.querySelector(`:scope > .${LIST} > .${OVERFLOW}`);const button=container?.querySelector(`.${OVERFLOW_BUTTON}`);const menu=container?.querySelector(`.${SUBMENU}`);return container&&button&&menu?{container,button,menu}:null;}
function entriesOf(menu){return Array.from(menu.querySelectorAll(`a.${ENTRY}`));}
function vertical(root){return listOf(root)?.getAttribute('aria-orientation')==='vertical';}
function show(root,key){for(const link of linksOf(root)){const chosen=keyOf(link)===key;link.setAttribute('aria-selected',String(chosen));link.tabIndex=chosen?0:-1;link.parentElement?.toggleAttribute('data-selected',chosen);const panel=document.getElementById(link.getAttribute('aria-controls')??'');if(panel){panel.hidden=!chosen;}}
const parts=menuOf(root);if(parts){const current=(parts.container.getAttribute(CURRENT_CLASSES)??'').split(/\s+/).filter(Boolean);for(const entry of entriesOf(parts.menu)){const chosen=entry.getAttribute('data-tab')===key;for(const name of current){entry.classList.toggle(name,chosen);}
if(chosen){entry.setAttribute('aria-current','true');}else{entry.removeAttribute('aria-current');}}}}
function reveal(root,link){const list=listOf(root);const tab=link.parentElement;if(!list||!tab){return;}
const container=menuOf(root)?.container;const end=container&&!container.hidden?container.getBoundingClientRect():null;const box=list.getBoundingClientRect();const at=tab.getBoundingClientRect();if(vertical(root)){const bottom=end?end.top:box.bottom;if(at.top<box.top){list.scrollTop-=box.top-at.top;}else if(at.bottom>bottom){list.scrollTop+=at.bottom-bottom;}}else if(getComputedStyle(list).direction==='rtl'){const left=end?end.right:box.left;if(at.right>box.right){list.scrollLeft+=at.right-box.right;}else if(at.left<left){list.scrollLeft-=left-at.left;}}else{const right=end?end.left:box.right;if(at.left<box.left){list.scrollLeft-=box.left-at.left;}else if(at.right>right){list.scrollLeft+=at.right-right;}}}
function choose(root,key,focus){const link=linkOf(root,key);if(!link){return;}
const from=shownOf(root);if(focus){link.focus({preventScroll:true});}
reveal(root,link);if(key===from){return;}
show(root,key);const panel=document.getElementById(link.getAttribute('aria-controls')??'');if(panel?.hasAttribute(LOAD)){panel.setAttribute('aria-busy','true');}
const state=choosing.get(root)??{pending:0,back:from,refused:false};if(state.pending===0){state.back=from;state.refused=false;}
state.pending+=1;choosing.set(root,state);if(!window.Bails?.fire(root,SELECT,{tab:key,from})){state.pending-=1;state.refused=true;settle(root,state);}}
function settle(root,state){if(state.pending>0||!state.refused){return;}
state.refused=false;const refused=linksOf(root).find((link)=>link===document.activeElement);const menu=menuOf(root);const inMenu=menu!==null&&menu.container.contains(document.activeElement);show(root,state.back);for(const panel of panelsOf(root)){panel.removeAttribute('aria-busy');}
const back=linkOf(root,state.back);if(back){if(refused||inMenu){back.focus({preventScroll:true});}
reveal(root,back);}}
function field(call,name){const found=call.ep.find((each)=>each.name===name);return found===undefined?'':String(found.value);}
function taking(_event,call){if(call?.e===SELECT&&call.element instanceof Element&&call.element.hasAttribute(HOST)){taken.add(call);const state=choosing.get(call.element);if(state){state.back=field(call,'tab');}}}
function done(_event,call){if(call?.e!==SELECT||!(call.element instanceof HTMLElement)||!call.element.hasAttribute(HOST)){return;}
const state=choosing.get(call.element);if(!state){return;}
state.pending=Math.max(0,state.pending-1);if(!taken.has(call)){state.refused=true;}
settle(call.element,state);}
function openMenu(root,at){const parts=menuOf(root);if(!parts){return;}
if(open&&open.menu!==parts.menu){closeMenu(false);}
const{button,menu}=parts;menu.hidden=false;button.setAttribute('aria-expanded','true');open={root,menu};place(button,menu);const entries=entriesOf(menu);const current=entries.find((entry)=>entry.getAttribute('aria-current')==='true');const targets={none:undefined,first:entries[0],last:entries.at(-1),current:current??entries[0]};targets[at]?.focus();}
function place(button,menu){const around=button.getBoundingClientRect();menu.style.setProperty(MENU_MAX_HEIGHT,'none');const width=menu.offsetWidth;const height=menu.offsetHeight;const below=window.innerHeight-around.bottom-MARGIN;const above=around.top-MARGIN;const x=Math.max(MARGIN,around.left+width>window.innerWidth-MARGIN?around.right-width:around.left);let y=around.bottom;let room=below;if(height>below&&above>below){room=above;y=Math.max(MARGIN,around.top-height);}
menu.style.setProperty(MENU_X,`${Math.round(x)}px`);menu.style.setProperty(MENU_Y,`${Math.round(y)}px`);menu.style.setProperty(MENU_MAX_HEIGHT,`${Math.max(0, Math.floor(room))}px`);}
function closeMenu(focus){if(!open){return;}
const{root,menu}=open;open=null;menu.hidden=true;const button=menuOf(root)?.button;button?.setAttribute('aria-expanded','false');if(focus){button?.focus();}}
function measure(root){const list=listOf(root);const container=menuOf(root)?.container;if(!list||!container||!root.isConnected){return;}
const{scrollLeft,scrollTop}=list;container.hidden=true;const overflows=vertical(root)
?list.scrollHeight>list.clientHeight+1
:list.scrollWidth>list.clientWidth+1;container.hidden=!overflows;list.scrollLeft=scrollLeft;list.scrollTop=scrollTop;if(!overflows&&open?.root===root){closeMenu(false);}}
function look(root){looked.add(root);if(!looking){looking=true;requestAnimationFrame(()=>{looking=false;const roots=Array.from(looked);looked.clear();roots.forEach(measure);});}}
const sizes=typeof ResizeObserver==='function'
?new ResizeObserver((entries)=>{for(const entry of entries){const root=rootOf(entry.target);if(root){look(root);}}})
:null;function start(root){const list=listOf(root);if(!list){return;}
if(sizes){sizes.observe(list);for(const tab of list.querySelectorAll(`:scope > .${TAB}, :scope > .${OVERFLOW}`)){sizes.observe(tab);}}
measure(root);const shown=linkOf(root,shownOf(root));if(shown){reveal(root,shown);}}
function added(element){const around=rootOf(element);const roots=new Set(around?[around]:[]);for(const root of element.querySelectorAll(`[${HOST}]`)){roots.add(root);}
roots.forEach(start);}
function removing(element){if(open&&element.contains(open.menu)){open=null;}
if(!sizes){return;}
const roots=element.hasAttribute(HOST)
?[element]
:Array.from(element.querySelectorAll(`[${HOST}]`));for(const root of roots){for(const watched of root.querySelectorAll(`:scope > .${LIST}, :scope > .${LIST} > *`)){sizes.unobserve(watched);}}}
function plain(event){return event.button===0&&!event.metaKey&&!event.ctrlKey&&!event.shiftKey&&!event.altKey;}
document.addEventListener('click',(event)=>{const target=event.target instanceof Element?event.target:null;if(open&&!open.menu.contains(target)&&!menuOf(open.root)?.button.contains(target)){closeMenu(false);}
const root=rootOf(target);if(!root||event.defaultPrevented){return;}
const parts=menuOf(root);if(parts&&parts.button.contains(target)){event.preventDefault();if(open?.menu===parts.menu){closeMenu(true);}else{openMenu(root,event.detail===0?'current':'none');}
return;}
const link=target?.closest(`a.${BUTTON}, a.${ENTRY}`);if(!link||!root.hasAttribute(EVENT)||!plain(event)||rootOf(link)!==root){return;}
const key=link.classList.contains(ENTRY)?(link.getAttribute('data-tab')??''):keyOf(link);if(!linkOf(root,key)){return;}
event.preventDefault();if(link.classList.contains(ENTRY)){closeMenu(false);}
choose(root,key,true);});document.addEventListener('keydown',(event)=>{const target=event.target instanceof HTMLElement?event.target:null;const root=rootOf(target);if(!root||!target||event.defaultPrevented||event.altKey||event.ctrlKey||event.metaKey){return;}
const parts=menuOf(root);if(parts&&target===parts.button){if(event.key==='ArrowDown'||event.key==='ArrowUp'){event.preventDefault();openMenu(root,event.key==='ArrowDown'?'first':'last');}else if(event.key==='Escape'&&open?.menu===parts.menu){event.preventDefault();closeMenu(true);}
return;}
if(parts&&target.classList.contains(ENTRY)&&parts.menu.contains(target)){const entries=entriesOf(parts.menu);const at=entries.indexOf(target);const to={ArrowDown:(at+1)%entries.length,ArrowUp:(at-1+entries.length)%entries.length,Home:0,End:entries.length-1};if(event.key in to){event.preventDefault();entries[to[event.key]]?.focus();}else if(event.key==='Escape'){event.preventDefault();event.stopPropagation();closeMenu(true);}else if(event.key==='Tab'){closeMenu(false);}else if(event.key===' '){event.preventDefault();target.click();}
return;}
if(!target.classList.contains(BUTTON)||target.getAttribute('role')!=='tab'){return;}
const links=linksOf(root);const at=links.indexOf(target);if(at<0){return;}
const down=vertical(root);const rtl=!down&&getComputedStyle(target).direction==='rtl';const next=down?'ArrowDown':rtl?'ArrowLeft':'ArrowRight';const previous=down?'ArrowUp':rtl?'ArrowRight':'ArrowLeft';let to=-1;if(event.key===next){to=(at+1)%links.length;}else if(event.key===previous){to=(at-1+links.length)%links.length;}else if(event.key==='Home'){to=0;}else if(event.key==='End'){to=links.length-1;}
const link=links[to];if(!link){return;}
event.preventDefault();if(root.hasAttribute(EVENT)){choose(root,keyOf(link),true);}else{link.focus();}});window.addEventListener('scroll',(event)=>{if(open&&!(event.target instanceof Node&&open.menu.contains(event.target))){closeMenu(false);}},true);window.addEventListener('resize',()=>closeMenu(false));const client=window.Bails;if(client){const{Topic}=client.Event;client.Event.subscribe(Topic.AJAX_CALL_SUCCESS,taking);client.Event.subscribe(Topic.AJAX_CALL_DONE,done);client.onNodeAdded(added);client.onNodeRemoving(removing);}
for(const root of document.querySelectorAll(`[${HOST}]`)){start(root);}
