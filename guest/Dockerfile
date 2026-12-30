FROM ubuntu:26.04

ENV container container

RUN apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y \
      dbus systemd systemd-sysv libpam-systemd openssh-server sudo locales \
      iproute2 iputils-ping net-tools curl wget ca-certificates gnupg man-db vim-tiny less unzip zstd rsync \
      build-essential pkg-config mold clang cmake python3 \
      git git-lfs gh jq ripgrep tmux \
      postgresql && \
    apt-get clean && rm -rf /var/lib/apt/lists/*

RUN locale-gen en_US.UTF-8

# `container machine run` opens non-login shells with no locale, so set both here.
RUN sed -i '1i export LANG="${LANG:-en_US.UTF-8}" PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"' /etc/bash.bashrc
COPY tmux.conf /etc/tmux.conf

# Each machine generates its own identity on first boot.
RUN rm -f /etc/ssh/ssh_host_* && : > /etc/machine-id && \
    mkdir -p /var/lib/dbus && ln -sf /etc/machine-id /var/lib/dbus/machine-id

RUN systemctl set-default multi-user.target && \
    systemctl mask \
      dev-hugepages.mount \
      sys-fs-fuse-connections.mount \
      systemd-update-utmp.service \
      systemd-tmpfiles-setup.service \
      console-getty.service
