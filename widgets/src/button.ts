/* The buttons of antilia-widgets in the browser: the module of widgets/src/rendered/ with Bails' adapter. */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startButtons } from './rendered/button.js';

startButtons(bailsAdapter());
