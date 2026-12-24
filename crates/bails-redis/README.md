# bails-redis

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in Redis, on one node
or a cluster, and carries what the servers push to the pages between them, so a push reaches a page whatever server
it is connected to.

A `redis://` URL is not encrypted. Over a network, turn on the feature `tls` and use a `rediss://` URL, which checks the
server's certificate and never falls back; without the feature it does not connect.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
