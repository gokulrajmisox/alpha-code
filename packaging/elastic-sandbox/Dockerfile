FROM ubuntu:24.04
COPY alpha /usr/local/bin/alpha
RUN chmod 0555 /usr/local/bin/alpha && mkdir /workspace && chown 65532:65532 /workspace && chmod 700 /workspace && /usr/local/bin/alpha --version
USER 65532:65532
WORKDIR /workspace
