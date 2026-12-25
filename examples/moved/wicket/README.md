# The library, in Wicket

The application of [`examples/moved`](../) before it moved, written for it from scratch with Apache Wicket 10. It is a Maven
project of its own: Cargo does not know it, and CI does not build it. Run its tests after a change here; they need Java 17 or
newer, and Maven:

```sh
cd examples/moved/wicket
mvn test
mvn jetty:run     # http://localhost:8080/
```

Maven writes into `target/moved-wicket` of the repository. The librarian signs in as `librarian` with the password `quiet
please`.

Apache Wicket is a trademark of the Apache Software Foundation, which has no part in this example.
