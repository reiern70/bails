/* The scroll bars of antilia-widgets in the browser (#329): the module of Advanced Widgets' @antilia/rendered with Bails' adapter. */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startScrollbars } from '@antilia/rendered/scrollbar';

startScrollbars(bailsAdapter());
