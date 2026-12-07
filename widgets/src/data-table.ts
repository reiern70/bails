/*
 * The data tables of antilia-widgets in the browser (#229): the module of Advanced Widgets' @antilia/rendered (#400),
 * which sends their actions as the table's event and which the server calls as `antilia-table-top({ id })`.
 */

import { bailsAdapter } from '@antilia/rendered/adapters/bails';
import { startDataTable } from '@antilia/rendered/data-table';

startDataTable(bailsAdapter());
