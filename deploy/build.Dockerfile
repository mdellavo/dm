# The toolchain for building dm-server for the server: a static x86_64 Linux binary.
# On Alpine, Rust targets musl and links statically, so the binary runs on any Linux
# without matching its C library. cmake and perl are for the C parts of the build
# (SQLite and the TLS library).
FROM --platform=linux/amd64 rust:1.97-alpine
RUN apk add --no-cache musl-dev build-base cmake perl
