/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/notifications.ts by widgets/scripts/build.mjs. Apache-2.0. */
const HOST='data-antilia-notifications';const LIVE='data-antilia-notifications-live';const INCOMING='data-antilia-notifications-incoming';const TEMPLATE='data-antilia-notification';const NOTIFICATION='antilia-notification';const CLOSE='antilia-notification-close';const TITLE='antilia-notification-title';const BODY='antilia-notification-body';const COUNTDOWN='antilia-notification-countdown';const TIMED='antilia-notification-timed';const PAUSED='antilia-notification-paused';const LEAVING='antilia-notification-leaving';const DURATION='--antilia-notification-timeout';const LEAVE=200;const LEVELS=new Set(['success','info','warning','error']);const MAX=5;const PENDING=50;const SHOW='antilia.notifications.show';const shown=new WeakMap();const listened=new WeakSet();let hosts=[];let pending=[];let flushing=false;let made=0;function notificationOf(node){return node instanceof Element?node.closest(`.${NOTIFICATION}`):null;}
function liveOf(host){return host.querySelector(`:scope > [${LIVE}]`);}
function atBottom(host){return(host.getAttribute(HOST)??'').startsWith('bottom');}
function maxOf(host){const max=Number(host.dataset.max);return Number.isInteger(max)&&max>0?max:MAX;}
function pausesOnHover(host){return host.dataset.pauseOnHover!=='false';}
function hostOf(element){return element.closest(`[${HOST}]`);}
function start(root){const found=new Set();if(root instanceof Element){const around=hostOf(root);if(around){found.add(around);}}
root.querySelectorAll(`[${HOST}]`).forEach((host)=>found.add(host));found.forEach((host)=>{const live=liveOf(host);if(!live){return;}
if(!hosts.includes(host)){hosts.push(host);}
listen(live);const incoming=Array.from(host.querySelectorAll(`[${INCOMING}] > .${NOTIFICATION}`));place(host,live,incoming);});}
function place(host,live,notifications){if(notifications.length===0){return;}
if(atBottom(host)){live.append(...notifications);}else{live.prepend(...notifications);}
notifications.forEach((element)=>begin(element,host));trim(host,live);}
function begin(element,host){if(shown.has(element)){return;}
element.querySelectorAll(`button.${CLOSE}`).forEach((button)=>{button.type='button';});const time=Number(element.dataset.timeout);const remaining=Number.isFinite(time)&&time>0?time:0;const notification={element,remaining,started:0,timer:undefined,hovered:false,focused:element.contains(document.activeElement),closed:false};shown.set(element,notification);if(remaining>0){element.classList.add(TIMED);element.style.setProperty(DURATION,`${remaining}ms`);element.querySelector(`.${COUNTDOWN}`)?.removeAttribute('hidden');}
run(notification,host);}
function staying(host,live){const all=Array.from(live.children).filter((child)=>child instanceof HTMLElement&&shown.has(child)&&!shown.get(child)?.closed);return atBottom(host)?all:all.reverse();}
function trim(host,live){const all=staying(host,live);all.slice(0,Math.max(0,all.length-maxOf(host))).forEach((element)=>{const notification=shown.get(element);if(notification){close(notification);}});}
function run(notification,host){const waits=notification.focused||(notification.hovered&&host!==null&&pausesOnHover(host));if(notification.closed||notification.remaining<=0||notification.timer!==undefined||waits){return;}
notification.element.classList.remove(PAUSED);notification.started=Date.now();notification.timer=window.setTimeout(()=>close(notification),notification.remaining);}
function pause(notification,host){const waits=notification.focused||(notification.hovered&&host!==null&&pausesOnHover(host));if(notification.timer===undefined||!waits){return;}
window.clearTimeout(notification.timer);notification.timer=undefined;notification.remaining=Math.max(0,notification.remaining-(Date.now()-notification.started));notification.element.classList.add(PAUSED);}
function stop(notification){notification.closed=true;if(notification.timer!==undefined){window.clearTimeout(notification.timer);notification.timer=undefined;}}
function close(notification){if(notification.closed){return;}
stop(notification);const element=notification.element;const focused=element.contains(document.activeElement);element.classList.add(LEAVING);element.removeAttribute('role');if(focused){focusAfter(element);}
window.setTimeout(()=>element.remove(),LEAVE);}
function focusAfter(element){const siblings=Array.from(element.parentElement?.children??[]);const at=siblings.indexOf(element);const button=(sibling)=>sibling.classList.contains(LEAVING)?null:sibling.querySelector(`.${CLOSE}`);const next=siblings.slice(at+1).map(button).find((found)=>found!==null)??siblings.slice(0,Math.max(0,at)).reverse().map(button).find((found)=>found!==null);if(next){next.focus();}else if(document.activeElement instanceof HTMLElement&&element.contains(document.activeElement)){document.activeElement.blur();}}
function listen(live){if(listened.has(live)){return;}
listened.add(live);const of=(event)=>{const element=notificationOf(event.target);const notification=element&&live.contains(element)?shown.get(element):undefined;return notification&&!notification.closed?notification:undefined;};live.addEventListener('click',(event)=>{const notification=of(event);if(notification&&event.target instanceof Element&&event.target.closest(`.${CLOSE}`)){event.preventDefault();close(notification);}});live.addEventListener('keydown',(event)=>{const notification=of(event);if(notification&&event.key==='Escape'){event.preventDefault();event.stopPropagation();close(notification);}});live.addEventListener('focusin',(event)=>{const notification=of(event);if(notification){notification.focused=true;pause(notification,hostOf(live));}});live.addEventListener('focusout',(event)=>{const notification=of(event);if(notification&&!notification.element.contains(event.relatedTarget)){notification.focused=false;run(notification,hostOf(live));}});live.addEventListener('pointerover',(event)=>{const notification=of(event);if(notification&&!notification.element.contains(event.relatedTarget)){notification.hovered=true;pause(notification,hostOf(live));}});live.addEventListener('pointerout',(event)=>{const notification=of(event);if(notification&&!notification.element.contains(event.relatedTarget)){notification.hovered=false;run(notification,hostOf(live));}});}
function removing(element){const notifications=element.classList.contains(NOTIFICATION)
?[element]
:Array.from(element.querySelectorAll(`.${NOTIFICATION}`));notifications.forEach((node)=>{const notification=shown.get(node);if(notification){stop(notification);}});if(element.hasAttribute(HOST)||element.querySelector(`[${HOST}]`)){hosts=hosts.filter((host)=>!element.contains(host));}}
function read(sent){if(typeof sent!=='object'||sent===null){return null;}
const{type,title,body,timeout}=sent;const text=(value)=>(value===undefined||value===null?'':String(value));const notification={level:typeof type==='string'&&LEVELS.has(type)?type:'info',title:text(title),body:text(body),timeout:typeof timeout==='number'&&Number.isFinite(timeout)&&timeout>=0?Math.round(timeout):undefined};return notification.title===''&&notification.body===''?null:notification;}
function show(sent){const notification=read(sent);if(!notification){return;}
pending.push(notification);if(pending.length>PENDING){pending=pending.slice(-PENDING);}
if(!flushing){flushing=true;queueMicrotask(flush);}}
function flush(){flushing=false;const sent=pending;pending=[];hosts=hosts.filter((host)=>host.isConnected);const host=hosts.at(-1);const live=host?liveOf(host):null;if(!host||!live){console.error(`${SHOW}: the page has no notifications to show it in, antilia_widgets::Notifications`);return;}
const elements=sent.slice(-maxOf(host)).map((notification)=>fromTemplate(host,notification)).filter((element)=>element!==null);place(host,live,atBottom(host)?elements:elements.reverse());}
function fromTemplate(host,sent){const template=host.querySelector(`:scope > template[${TEMPLATE}="${sent.level}"]`);const copy=template?.content.firstElementChild?.cloneNode(true);if(!(copy instanceof HTMLElement)){console.error(`${SHOW}: the notifications have no template of the level ${sent.level}`);return null;}
made+=1;copy.id=`${host.id || 'antilia-notifications'}~${made}`;const title=copy.querySelector(`.${TITLE}`);if(title){if(sent.title!==''){title.textContent=sent.title;}
title.id=`${copy.id}-title`;copy.setAttribute('aria-labelledby',title.id);}
const body=copy.querySelector(`.${BODY}`);if(sent.body===''){body?.remove();}else if(body){body.textContent=sent.body;}
if(sent.timeout!==undefined){copy.dataset.timeout=String(sent.timeout);}
return copy;}
const client=window.Bails;if(client){client.register(SHOW,show);client.onNodeAdded(start);client.onNodeRemoving(removing);}
start(document);
