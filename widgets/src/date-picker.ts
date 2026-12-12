/*
 * The date pickers of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400),
 * which hears of the elements an update brings and of the changes the server takes through Bails' adapter.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startDatePickers } from './rendered/date-picker.js';

startDatePickers(bailsAdapter());
