/*
 * The upload fields of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which starts uploads at the URL Bails' adapter makes and sends the page's token in the headers it gives.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startUploader } from '@antilia/rendered/uploader';

startUploader(bailsAdapter());
