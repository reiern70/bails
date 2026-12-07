/*
 * The menu of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400), which opens
 * and places its submenus and walks them by the keys, and hears of the elements an update brings and takes out, through
 * Bails' adapter.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startMenu } from '@antilia/rendered/menu';

startMenu(bailsAdapter());
