FROM busybox AS package

COPY ./goreleaser-dist /tmp/goreleaser-dist

ARG TARGETARCH
RUN set -eux; \
    case "${TARGETARCH}" in \
      amd64) export RUST_TARGET_TRIPLE=x86_64-unknown-linux-musl;; \
      arm64) export RUST_TARGET_TRIPLE=aarch64-unknown-linux-musl;; \
      *) exit 1;; \
    esac; \
    ls -liah /tmp/goreleaser-dist/ \
    && install -m 0755 /tmp/goreleaser-dist/globetrotter_${RUST_TARGET_TRIPLE}/globetrotter \
	/usr/bin/globetrotter
# An image whose binary cannot start fails the build.
RUN globetrotter --version

FROM scratch
COPY --from=package /usr/bin/globetrotter /usr/local/bin/globetrotter
ENTRYPOINT ["/usr/local/bin/globetrotter"]
