/*
 * The notifications of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which hears of the elements an update brings and takes out, and of the calls of an answer, through Bails' adapter.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startNotifications } from '@antilia/rendered/notifications';

startNotifications(bailsAdapter());
