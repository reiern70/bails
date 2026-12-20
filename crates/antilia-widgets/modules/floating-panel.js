/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/floating-panel.ts by widgets/scripts/build.mjs. Apache-2.0. */
const{modifiedIn}=(()=>{const MODIFIED_ATTRIBUTE='data-modified';const FIELDS='input, textarea, select';const UNVALUED=new Set(['button','submit','reset','image','hidden','file']);const SENDING_MS=1000;function says(element){const value=element.getAttribute(MODIFIED_ATTRIBUTE);return value===''||value==='true';}
function counts(node,part){for(let at=node;at!==null;at=at.parentElement){const value=at.getAttribute(MODIFIED_ATTRIBUTE);if(value==='false'||value==='auto'){return value==='auto';}
if(at===part){break;}}
return true;}
function edited(field){if(field instanceof HTMLInputElement){if(field.type==='checkbox'||field.type==='radio'){return field.checked!==field.defaultChecked;}
return!UNVALUED.has(field.type)&&field.value!==field.defaultValue;}
if(field instanceof HTMLTextAreaElement){return field.value!==field.defaultValue;}
if(field instanceof HTMLSelectElement){const options=Array.from(field.options);if(!field.multiple&&!options.some((option)=>option.defaultSelected)){return field.selectedIndex>0;}
return options.some((option)=>option.selected!==option.defaultSelected);}
return false;}
function modifiedIn(part){if(says(part)){return true;}
for(const mark of Array.from(part.querySelectorAll(`[${MODIFIED_ATTRIBUTE}]`))){if(says(mark)&&counts(mark.parentElement,part)){return true;}}
return Array.from(part.querySelectorAll(FIELDS)).some((field)=>counts(field,part)&&edited(field));}
function guardPage(modified){let sent=null;let sentAt=0;document.addEventListener('submit',(event)=>{sent=event;sentAt=performance.now();},true);window.addEventListener('beforeunload',(event)=>{const sending=sent!==null&&!sent.defaultPrevented&&performance.now()-sentAt<SENDING_MS;if(!sending&&modified()){event.preventDefault();event.returnValue='';}});}
return{modifiedIn};})();const FRAME='.antilia-floating-overlay';const WINDOW='.antilia-floating-overlay-window';const HEADER='[data-antilia-floating-draggable] .antilia-floating-panel-header';const CLOSE='a.antilia-floating-panel-close';const DRAGGING='antilia-floating-panel-dragging';const FIELD='input:not([type="hidden"]):not([disabled]), select:not([disabled]), textarea:not([disabled])';const ACTION=`button:not([disabled]), a[href]:not(${CLOSE})`;function offsetOf(moved){const[x,y]=moved.style.translate.split(' ').map((part)=>parseFloat(part)||0);return{x:x??0,y:y??0};}
function within(value,least,most){return Math.min(Math.max(value,least),Math.max(least,most));}
function moveBy(moved,header,dx,dy){const box=moved.getBoundingClientRect();const headerHeight=header.getBoundingClientRect().bottom-box.top;const root=document.documentElement;const x=within(box.left+dx,0,root.clientWidth-box.width)-box.left;const y=within(box.top+dy,0,root.clientHeight-headerHeight)-box.top;const offset=offsetOf(moved);const left=Math.round(offset.x+x);const top=Math.round(offset.y+y);if(Number.isFinite(left)&&Number.isFinite(top)){moved.style.translate=`${left}px ${top}px`;}}
function drag(event){const target=event.target instanceof Element?event.target:null;const header=target?.closest(HEADER);const moved=header?.closest(WINDOW);if(!header||!moved||event.button!==0||target?.closest(CLOSE)){return;}
const panel=header.parentElement;let lastX=event.clientX;let lastY=event.clientY;event.preventDefault();header.setPointerCapture?.(event.pointerId);panel?.classList.add(DRAGGING);const move=(step)=>{moveBy(moved,header,step.clientX-lastX,step.clientY-lastY);lastX=step.clientX;lastY=step.clientY;};const end=()=>{panel?.classList.remove(DRAGGING);header.removeEventListener('pointermove',move);for(const name of['pointerup','pointercancel','lostpointercapture']){header.removeEventListener(name,end);}};header.addEventListener('pointermove',move);for(const name of['pointerup','pointercancel','lostpointercapture']){header.addEventListener(name,end);}}
function focusIn(frame){const shown=frame.querySelector(WINDOW);if(shown?.contains(document.activeElement)){return;}
const first=shown?.querySelector(FIELD)??shown?.querySelector(ACTION)
??shown?.querySelector(CLOSE);first?.focus();}
function start(){document.addEventListener('pointerdown',drag);document.addEventListener('keydown',(event)=>{if(event.key!=='Escape'||event.defaultPrevented){return;}
const frames=document.querySelectorAll(FRAME);const frame=frames[frames.length-1];const close=frame?.querySelector(CLOSE);if(frame&&close){event.preventDefault();if(!modifiedIn(frame)){close.click();}}});window.Bails?.onNodeAdded((element)=>{const frame=element.matches(WINDOW)?element.closest(FRAME):element.querySelector(FRAME);const opened=element.matches(FRAME)?element:frame;if(opened){queueMicrotask(()=>focusIn(opened));}});document.querySelectorAll(FRAME).forEach(focusIn);}
start();
