/* The collapsible panels of antilia-widgets in the browser: the module of Advanced Widgets' @antilia/rendered with Bails' adapter. */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startCollapsibles } from '@antilia/rendered/collapsible';

startCollapsibles(bailsAdapter());
