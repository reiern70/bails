/* The popovers of antilia-widgets in the browser: the module of widgets/src/rendered/ with Bails' adapter. */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startPopovers } from './rendered/popover.js';

startPopovers(bailsAdapter());
