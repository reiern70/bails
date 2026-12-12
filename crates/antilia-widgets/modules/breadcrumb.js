/* Bails' own browser side of the widgets of antilia-widgets, built from widgets/src/breadcrumb.ts by widgets/scripts/build.mjs. Apache-2.0. */
const MORE_BUTTON='.antilia-breadcrumb-more-button';const MORE='.antilia-breadcrumb-more';const COLLAPSED='data-antilia-collapsed';function click(event){const target=event.target;const button=target instanceof Element?target.closest(MORE_BUTTON):null;const more=button?.closest(MORE);const list=more?.parentElement;if(!(more instanceof HTMLElement)||!list){return;}
event.preventDefault();let first=null;for(const crumb of Array.from(list.children)){if(crumb instanceof HTMLElement&&crumb.hasAttribute(COLLAPSED)){crumb.removeAttribute(COLLAPSED);crumb.hidden=false;first??=crumb;}}
more.hidden=true;const focusable=first?.querySelector('a[href], button');if(focusable){focusable.focus();}else if(first){first.tabIndex=-1;first.focus();}}
document.addEventListener('click',click);
