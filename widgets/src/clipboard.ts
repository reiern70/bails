/*
 * The copy buttons of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400),
 * which hears of the elements an update brings through Bails' adapter.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startClipboard } from './rendered/clipboard.js';

startClipboard(bailsAdapter());
