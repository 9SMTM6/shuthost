FROM quay.io/podman/stable

RUN rpm --import https://packages.microsoft.com/keys/microsoft.asc && \
    rpm -Uvh https://packages.microsoft.com/config/rhel/9/packages-microsoft-prod.rpm && \
    dnf install -y podman-compose hostname file openssl powershell

WORKDIR /workspace

RUN mkdir -p coordinator_config data

COPY Containerfile .

COPY target/x86_64-unknown-linux-musl/debug/shuthost_coordinator target/x86_64-unknown-linux-musl/release/
