/*
 * The copy buttons of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which hears of the elements an update brings through Bails' adapter.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startClipboard } from '@antilia/rendered/clipboard';

startClipboard(bailsAdapter());
