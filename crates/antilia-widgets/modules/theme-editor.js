/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/theme-editor.ts by widgets/scripts/build.mjs. Apache-2.0. */
const PROBE_ATTRIBUTE='data-antilia-theme-probe';const NAMES_ATTRIBUTE='data-antilia-theme-names';const EVENT='computed';const START_FIELD='start';const PREFIX='--antilia-theme-';const NAME_PATTERN=/^[a-z][a-z-]{0,31}$/;const START_PATTERN=/^[a-z0-9-]{1,64}$/;const MOST_NAMES=40;const LONGEST_VALUE=240;const WRITTEN_COLOR=/^(#[0-9a-f]{6}|rgba\(\d{1,3}, \d{1,3}, \d{1,3}, (0|1|0?\.\d+)\))$/;const sent=new Map();let painter;function canvas(){if(painter===undefined){const element=document.createElement('canvas');element.width=1;element.height=1;painter=element.getContext('2d',{willReadFrequently:true});}
return painter;}
function color(value){const context=canvas();if(!context||!value){return null;}
context.fillStyle='#000000';context.fillStyle=value;const onBlack=String(context.fillStyle);context.fillStyle='#ffffff';context.fillStyle=value;if(String(context.fillStyle)!==onBlack){return null;}
if(WRITTEN_COLOR.test(onBlack)){return onBlack;}
context.clearRect(0,0,1,1);context.fillRect(0,0,1,1);const[red,green,blue,alpha]=context.getImageData(0,0,1,1).data;const opacity=Math.round((alpha/255)*1000)/1000;return opacity===1?`rgb(${red}, ${green}, ${blue})`:`rgba(${red}, ${green}, ${blue}, ${opacity})`;}
function send(probe){const start=probe.getAttribute(PROBE_ATTRIBUTE)??'';if(sent.get(probe)===start||!START_PATTERN.test(start)){return;}
sent.set(probe,start);const style=window.getComputedStyle(probe);const fields={[START_FIELD]:start};const names=(probe.getAttribute(NAMES_ATTRIBUTE)??'').split(' ').filter((name)=>NAME_PATTERN.test(name));for(const name of names.slice(0,MOST_NAMES)){const value=style.getPropertyValue(PREFIX+name).trim();if(value&&value.length<=LONGEST_VALUE){fields[name]=color(value)??value;}}
window.Bails?.fire(probe,EVENT,fields);}
function scan(){for(const[probe,start]of sent){if(!probe.isConnected||probe.getAttribute(PROBE_ATTRIBUTE)!==start){sent.delete(probe);}}
document.querySelectorAll(`[${PROBE_ATTRIBUTE}]`).forEach(send);}
function start(){const bails=window.Bails;bails?.onNodeAdded(()=>scan());bails?.Event?.subscribe(bails.Event.Topic?.AJAX_CALL_DONE??'/ajax/call/done',()=>scan());scan();}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
