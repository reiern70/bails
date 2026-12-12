/*
 * The dialog of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400), which
 * keeps the focus in the dialog, sends its close and hears whether the server took it, drags and folds it, and hears of
 * the elements an update brings and takes out, through Bails' adapter.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startDialogs } from './rendered/dialog.js';

startDialogs(bailsAdapter());
