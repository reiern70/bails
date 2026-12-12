/* The scroll bars of antilia-widgets in the browser (#329): the module of widgets/src/rendered/ with Bails' adapter. */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startScrollbars } from './rendered/scrollbar.js';

startScrollbars(bailsAdapter());
