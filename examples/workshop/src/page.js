/*
 * The workshop's own script: it gives the reservations' calls the visitor's time zone, as the browser names it, under
 * the name the reserve links' attributes give (`dynamic_params("zone")`). The page loads it as a module, after the
 * client, which it finds as `window.Bails`; the client calls the function when a reservation is queued, and sends what
 * it returns.
 */
Bails.parameters('zone', () => ({ zone: Intl.DateTimeFormat().resolvedOptions().timeZone }));
