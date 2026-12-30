/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/drag.ts by widgets/scripts/build.mjs. Apache-2.0. */
const DRAG='data-antilia-drag';const DROP='data-antilia-drop';const ONTO='data-antilia-onto';const AREA='[data-antilia-drag-area]';const EVENT='antilia-drop';const TYPE='application/x-antilia-drag';const DRAGGED='antilia-dragged';const PLACES=['antilia-drop-on','antilia-drop-before','antilia-drop-after','antilia-drop-left','antilia-drop-right'];let dragged=null;let shown=null;function placeOf(target){const place=target instanceof Element?target.closest(`[${DROP}]`):null;if(!dragged||!place||dragged.contains(place)||place.closest(AREA)!==dragged.closest(AREA)){return null;}
return place;}
function isInRow(place){const next=(element)=>element?.nextElementSibling??element?.previousElementSibling??null;const other=(next(place)??next(place.parentElement))?.getBoundingClientRect();const box=place.getBoundingClientRect();return other!==undefined&&other.top<box.bottom&&box.top<other.bottom;}
function sideOf(place,event){const box=place.getBoundingClientRect();if(!isInRow(place)){return event.clientY<box.top+box.height/2?['before',PLACES[1]]:['after',PLACES[2]];}
const left=event.clientX<box.left+box.width/2;const first=left===(getComputedStyle(place).direction!=='rtl');return[first?'before':'after',left?PLACES[3]:PLACES[4]];}
function show(place,name=PLACES[0]){if(shown!==place||!place?.classList.contains(name)){shown?.classList.remove(...PLACES);place?.classList.add(name);shown=place;}}
function end(){show(null);dragged?.classList.remove(DRAGGED);dragged=null;}
document.addEventListener('dragstart',(event)=>{const target=event.target;const source=target instanceof Element?target.closest(`[${DRAG}]`):null;if(!source||!event.dataTransfer||(target!==source&&(target).closest('[draggable="true"]')!==source)){return;}
end();dragged=source;event.dataTransfer.clearData();event.dataTransfer.setData(TYPE,'');event.dataTransfer.effectAllowed='move';if(target!==source){const box=source.getBoundingClientRect();event.dataTransfer.setDragImage(source,event.clientX-box.left,event.clientY-box.top);}
setTimeout(()=>dragged?.classList.add(DRAGGED));});document.addEventListener('dragover',(event)=>{if(!dragged){return;}
const place=placeOf(event.target);if(!place){show(null);return;}
event.preventDefault();if(event.dataTransfer){event.dataTransfer.dropEffect='move';}
show(place,place.getAttribute(DROP)==='beside'?sideOf(place,event)[1]:undefined);});document.addEventListener('drop',(event)=>{const place=placeOf(event.target);const id=dragged?.getAttribute(DRAG);if(!place||id===null||id===undefined){end();return;}
event.preventDefault();const fields={id};if(place.getAttribute(DROP)==='beside'){fields['side']=sideOf(place,event)[0];}
const branch=place.getAttribute(ONTO);if(branch!==null){fields['onto']=branch;}
end();window.Bails?.fire(place,EVENT,fields);});document.addEventListener('dragend',end);
