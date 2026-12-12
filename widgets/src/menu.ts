/*
 * The menu of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400), which opens
 * and places its submenus and walks them by the keys, and hears of the elements an update brings and takes out, through
 * Bails' adapter.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startMenu } from './rendered/menu.js';

startMenu(bailsAdapter());
