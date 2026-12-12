/*
 * The notifications of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400),
 * which hears of the elements an update brings and takes out, and of the calls of an answer, through Bails' adapter.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startNotifications } from './rendered/notifications.js';

startNotifications(bailsAdapter());
