/*
 * The auto-completes and chips of antilia-widgets in the browser (#229): the module of
 * widgets/src/rendered/ (#400), which asks for the choices at the URLs Bails' adapter makes, and hears of the elements an
 * update brings and of the changes the server takes through it.
 */

import { bailsAdapter } from './rendered/adapters/bails.js';
import { startAutocompletes } from './rendered/autocomplete.js';

startAutocompletes(bailsAdapter());
