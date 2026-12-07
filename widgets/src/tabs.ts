/*
 * The tabs of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400), which
 * sends the tabs' select and hears of the server's answer, and of the elements an update brings and takes out, through
 * Bails' adapter.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startTabs } from '@antilia/rendered/tabs';

startTabs(bailsAdapter());
