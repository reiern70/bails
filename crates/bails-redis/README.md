# bails-redis

Keeps the page states and the sessions of a [Bails](https://crates.io/crates/bails) application in Redis, on one node
or a cluster, and carries what the servers push to the pages between them, so a push reaches a page whatever server
it is connected to.

With the feature `tls`, it connects to a `rediss://` URL with TLS.

[The repository](https://github.com/reiern70/bails) · Licensed under the Apache License, Version 2.0.
