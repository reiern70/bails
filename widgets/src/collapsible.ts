/* The collapsible panels of antilia-widgets in the browser: the module of widgets/src/rendered/ with Bails' adapter. */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startCollapsibles } from './rendered/collapsible.js';

startCollapsibles(bailsAdapter());
