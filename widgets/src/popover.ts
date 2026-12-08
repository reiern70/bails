/* The popovers of antilia-widgets in the browser: the module of Advanced Widgets' @antilia/rendered with Bails' adapter. */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startPopovers } from '@antilia/rendered/popover';

startPopovers(bailsAdapter());
