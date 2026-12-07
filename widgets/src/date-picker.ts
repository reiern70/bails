/*
 * The date pickers of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which hears of the elements an update brings and of the changes the server takes through Bails' adapter.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startDatePickers } from '@antilia/rendered/date-picker';

startDatePickers(bailsAdapter());
