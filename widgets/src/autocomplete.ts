/*
 * The auto-completes and chips of antilia-widgets in the browser (#229): the module of Advanced Widgets'
 * @antilia/rendered (#400), which asks for the choices at the URLs Bails' adapter makes, and hears of the elements an
 * update brings and of the changes the server takes through it.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startAutocompletes } from '@antilia/rendered/autocomplete';

startAutocompletes(bailsAdapter());
