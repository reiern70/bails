/*
 * The upload fields of antilia-widgets in the browser (#229): the module of widgets/src/rendered/ (#400),
 * which starts uploads at the URL Bails' adapter makes and sends the page's token in the headers it gives.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startUploader } from './rendered/uploader.js';

startUploader(bailsAdapter());
