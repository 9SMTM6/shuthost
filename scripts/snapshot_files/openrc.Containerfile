FROM docker.io/heywoodlh/openrc:latest

RUN apk update && apk add curl patch file

# The container is booted with `sleep infinity`, so the OpenRC boot runlevel never
# runs. Provide a minimal interfaces file so the `networking` service (pulled in by
# the host agent's `depend() { need net; }`) can start when the agent is installed.
RUN printf 'auto lo\niface lo inet loopback\n' > /etc/network/interfaces

WORKDIR /workspace

COPY target/x86_64-unknown-linux-musl/debug/shuthost_coordinator .
