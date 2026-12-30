# O sistema mais antigo em que o pacote abre: um programa compilado num sistema novo não roda nos anteriores.
FROM ubuntu:22.04
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates cmake g++ libfontconfig-dev make pkg-config \
    && rm -rf /var/lib/apt/lists/*
