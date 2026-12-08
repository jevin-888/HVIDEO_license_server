# 构建阶段：国内镜像（Docker + Apt 仅阿里云 + Cargo rsproxy）
FROM docker.m.daocloud.io/library/rust:bookworm AS builder
RUN rm -f /etc/apt/sources.list.d/debian.sources; \
    echo 'deb http://mirrors.aliyun.com/debian/ bookworm main' > /etc/apt/sources.list && \
    echo 'deb http://mirrors.aliyun.com/debian/ bookworm-updates main' >> /etc/apt/sources.list && \
    echo 'deb http://mirrors.aliyun.com/debian-security bookworm-security main' >> /etc/apt/sources.list && \
    apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && \
    echo 'deb https://mirrors.aliyun.com/debian/ bookworm main' > /etc/apt/sources.list && \
    echo 'deb https://mirrors.aliyun.com/debian/ bookworm-updates main' >> /etc/apt/sources.list && \
    echo 'deb https://mirrors.aliyun.com/debian-security bookworm-security main' >> /etc/apt/sources.list && \
    apt-get update && apt-get install -y pkg-config default-libmysqlclient-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /app
RUN mkdir -p .cargo && printf '%s\n' \
  '[source.crates-io]' \
  'replace-with = "rsproxy"' \
  '' \
  '[source.rsproxy]' \
  'registry = "sparse+https://rsproxy.cn/index/"' \
  > .cargo/config.toml
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY tests ./tests
COPY scripts/init-db.sql ./scripts/init-db.sql
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target cargo test --release --locked && cargo build --release --locked && cp target/release/license-server /app/license-server
# Keep the production-tested client ABI. Debian 10.11.18 returns empty strings with this driver.
# Immutable Debian archive artifact, independently SHA256-verified (linux/amd64).
RUN curl --fail --location --retry 3 https://snapshot.debian.org/file/b40a9db312a417568511c46ff90fa1a6ccff6c2a -o /tmp/libmariadb3.deb && \
    echo 'aa87d5811fc656fd12117eadf8781c8c36b6ebd4049b77cba5bf4abaabc3df3f  /tmp/libmariadb3.deb' | sha256sum -c -

# 运行阶段（仅阿里云源）
FROM docker.m.daocloud.io/library/debian:bookworm-slim
RUN rm -f /etc/apt/sources.list.d/debian.sources; \
    echo 'deb http://mirrors.aliyun.com/debian/ bookworm main' > /etc/apt/sources.list && \
    echo 'deb http://mirrors.aliyun.com/debian/ bookworm-updates main' >> /etc/apt/sources.list && \
    echo 'deb http://mirrors.aliyun.com/debian-security bookworm-security main' >> /etc/apt/sources.list && \
    apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && \
    echo 'deb https://mirrors.aliyun.com/debian/ bookworm main' > /etc/apt/sources.list && \
    echo 'deb https://mirrors.aliyun.com/debian/ bookworm-updates main' >> /etc/apt/sources.list && \
    echo 'deb https://mirrors.aliyun.com/debian-security bookworm-security main' >> /etc/apt/sources.list && \
    apt-get update && apt-get install -y ca-certificates libmariadb3 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /tmp/libmariadb3.deb /tmp/libmariadb3.deb
RUN dpkg -i /tmp/libmariadb3.deb && rm /tmp/libmariadb3.deb
COPY --from=builder /app/license-server /usr/local/bin/
EXPOSE 8080
ENV SERVER_PORT=8080
CMD ["license-server"]
