/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/time-field.ts by widgets/scripts/build.mjs. Apache-2.0. */
const FIELD='[data-antilia-timefield]';const NATIVE=':scope > input.antilia-datepicker-native';const HOUR='input.antilia-datepicker-hour';const MINUTE='input.antilia-datepicker-minute';const PERIOD='button.antilia-datepicker-period';const NUMBER=/^\d{1,2}$/;function clockOf(element){if(!(element instanceof Element)){return null;}
const field=element.closest(FIELD);if(!field){return null;}
const native=field.querySelector(NATIVE);const hour=field.querySelector(HOUR);const minute=field.querySelector(MINUTE);if(!native||!hour||!minute){return null;}
return{field,native,hour,minute,period:field.querySelector(PERIOD)};}
function numberOf(input,min,max){const text=input.value.trim();if(!NUMBER.test(text)){return null;}
const number=Number(text);return number>=min&&number<=max?number:null;}
function digits(number){return String(number).padStart(2,'0');}
function timeOf(clock){const pm=clock.period?.getAttribute('data-period')==='pm';const hour=clock.period?numberOf(clock.hour,1,12):numberOf(clock.hour,0,23);const minute=numberOf(clock.minute,0,59);if(hour===null||minute===null){return'';}
const hours=clock.period?(hour%12)+(pm?12:0):hour;return`${digits(hours)}:${digits(minute)}`;}
function commit(clock,change){const time=timeOf(clock);if(clock.native.value!==time){clock.native.value=time;clock.native.dispatchEvent(new Event('input',{bubbles:true}));}
if(change){clock.native.dispatchEvent(new Event('change',{bubbles:true}));}}
function own(event){const target=event.target;const clock=clockOf(target);return clock&&(target===clock.hour||target===clock.minute)?clock:null;}
function typed(event){const clock=own(event);if(clock){event.stopPropagation();commit(clock,event.type==='change');}}
function click(event){const target=event.target instanceof Element?event.target.closest(PERIOD):null;const clock=clockOf(target);const period=clock?.period;if(!clock||!period||target!==period||period.disabled){return;}
event.preventDefault();event.stopPropagation();const pm=period.getAttribute('data-period')!=='pm';period.setAttribute('data-period',pm?'pm':'am');period.textContent=clock.field.getAttribute(pm?'data-pm':'data-am')??'';commit(clock,true);}
function start(){document.addEventListener('input',typed,true);document.addEventListener('change',typed,true);document.addEventListener('click',click,true);}
if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',start,{once:true});}else{start();}
