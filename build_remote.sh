#!/bin/sh
docker run --rm -v /opt/license-server:/app -v cargo-cache:/usr/local/cargo/registry -w /app docker.1ms.run/library/rust:bookworm sh -c 'apt-get install -y -q libmariadb-dev pkg-config; cargo build --release; cp target/release/license-server /tmp/ls-new' > /tmp/build.log 2>&1
echo "exit:$?" >> /tmp/build.log
