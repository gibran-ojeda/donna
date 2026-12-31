# Compila y revisa Emily para Windows desde WSL. El .exe se ejecuta en Windows.
FROM rust:1.101-slim-trixie
ARG DENY=cargo-deny-0.22.3-x86_64-unknown-linux-musl
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git gcc-mingw-w64-x86-64 zip \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add x86_64-pc-windows-gnu \
 && rustup component add clippy rustfmt llvm-tools
RUN curl -fsSLo /tmp/deny.tgz "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/$DENY.tar.gz" \
 && echo "f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c  /tmp/deny.tgz" | sha256sum -c \
 && tar -xzf /tmp/deny.tgz -C /usr/local/bin --strip-components=1 "$DENY/cargo-deny" \
 && rm /tmp/deny.tgz
ENV CARGO_BUILD_TARGET=x86_64-pc-windows-gnu \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
    CARGO_TARGET_DIR=/compilado
WORKDIR /tech/emily
