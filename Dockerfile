FROM node:24-trixie-slim AS web
WORKDIR /src
RUN npm install -g pnpm@12.29.0
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.base.json ./
COPY packages/core packages/core
COPY apps/web apps/web
COPY apps/native apps/native
COPY apps/roku/package.json apps/roku/
COPY apps/desktop/package.json apps/desktop/
COPY apps/tv/package.json apps/tv/
RUN pnpm install --frozen-lockfile --filter "@mako/web..." --filter "@mako/native..." && pnpm --filter @mako/web build && pnpm --filter @mako/native tv

FROM rust:1-trixie AS server
WORKDIR /src
COPY server server
COPY --from=web /src/apps/web/dist apps/web/dist
COPY --from=web /src/apps/native/dist apps/native/dist
RUN cargo build --release --locked --manifest-path server/Cargo.toml

# Finds commercials in recordings. Debian does not have it.
FROM debian:trixie-slim AS comskip
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git build-essential autoconf automake libtool pkg-config libargtable2-dev libavformat-dev libavcodec-dev libavutil-dev libswscale-dev
RUN git init -q /src && cd /src && git fetch -q --depth 1 https://github.com/erikkaashoek/Comskip.git 9d10ec8e126b207e1eed3ddea550c6add48c4241 && git checkout -q FETCH_HEAD \
  && ./autogen.sh && ./configure --enable-gui=no && make -j4 comskip && strip comskip

FROM debian:trixie-slim
# The VA drivers let AMD and Intel graphics convert video. Intel's exist for x86 only.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata ffmpeg libargtable2-0 mesa-va-drivers \
  && if [ "$(dpkg --print-architecture)" = amd64 ]; then apt-get install -y --no-install-recommends intel-media-va-driver; fi \
  && rm -rf /var/lib/apt/lists/* && mkdir /data && chown 1000:1000 /data
COPY --from=comskip /src/comskip /usr/local/bin/comskip
COPY --from=server /src/server/target/release/mako /usr/local/bin/mako
ENV MAKO_DATA=/data
USER 1000:1000
VOLUME /data
EXPOSE 8470 8471
CMD ["mako"]
