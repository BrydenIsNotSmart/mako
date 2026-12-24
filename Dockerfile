FROM node:24-trixie-slim AS web
WORKDIR /src
RUN npm install -g pnpm@12.29.0
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.base.json ./
COPY packages/core packages/core
COPY apps/web apps/web
COPY apps/native/package.json apps/native/
COPY apps/roku/package.json apps/roku/
RUN pnpm install --frozen-lockfile --filter "@mako/web..." && pnpm --filter @mako/web build

FROM rust:1-trixie AS server
WORKDIR /src
COPY server server
COPY --from=web /src/apps/web/dist apps/web/dist
RUN cargo build --release --locked --manifest-path server/Cargo.toml

FROM debian:trixie-slim
# The VA drivers let AMD and Intel graphics convert video. Intel's exist for x86 only.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata ffmpeg mesa-va-drivers \
  && if [ "$(dpkg --print-architecture)" = amd64 ]; then apt-get install -y --no-install-recommends intel-media-va-driver; fi \
  && rm -rf /var/lib/apt/lists/* && mkdir /data && chown 1000:1000 /data
COPY --from=server /src/server/target/release/mako /usr/local/bin/mako
ENV MAKO_DATA=/data
USER 1000:1000
VOLUME /data
EXPOSE 8470 8471
CMD ["mako"]
