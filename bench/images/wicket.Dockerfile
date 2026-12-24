# The Wicket side of the benchmarks (#38), its classes and its libraries on the smallest image of Temurin's Java 21.
FROM eclipse-temurin:21-jre-alpine
ARG MAIN
ENV MAIN=$MAIN
COPY lib /app/lib
COPY classes /app/classes
ENTRYPOINT ["sh", "-c", "exec java -cp '/app/classes:/app/lib/*' $MAIN"]
