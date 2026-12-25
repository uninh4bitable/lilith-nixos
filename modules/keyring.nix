# The keyring that programs keep their logins in: oo7, started by D-Bus when one asks for a secret and not before.
# services.oo7 of NixOS would start it at login and put it into PAM.
{ lib, pkgs, ... }:
let
  credential = "oo7.keyring-encryption-password";
  # The password of the keyring, made once: a random one, sealed by systemd for this user on this machine (with the TPM
  # where there is one). Nothing that exists is replaced: a new password would not open an old keyring.
  makeKey = pkgs.writeShellScript "oo7-key" ''
    set -euo pipefail
    umask 077
    store=''${XDG_CONFIG_HOME:-$HOME/.config}/credstore.encrypted
    [ ! -e "$store/${credential}" ] || exit 0
    for old in "''${XDG_DATA_HOME:-$HOME/.local/share}"/keyrings/*.keyring "''${XDG_DATA_HOME:-$HOME/.local/share}"/keyrings/v1/*.keyring; do
      if [ -e "$old" ]; then echo "$old is there but not its password: move it away to begin a new one" >&2; exit 1; fi
    done
    mkdir -p "$store"
    new=$(mktemp "$store/.new.XXXXXX")
    trap 'rm -f "$new"' EXIT
    head -c 32 /dev/urandom | base64 -w0 | systemd-creds --user --name=${credential} encrypt - - > "$new"
    [ -s "$new" ]
    ln "$new" "$store/${credential}"
  '';
in
{
  services.dbus.packages = [
    (pkgs.writeTextDir "share/dbus-1/services/org.freedesktop.secrets.service" ''
      [D-BUS Service]
      Name=org.freedesktop.secrets
      Exec=${pkgs.coreutils}/bin/false
      SystemdService=oo7-daemon.service
    '')
  ];
  systemd.packages = [ pkgs.oo7-server ];
  systemd.user.services = {
    oo7-key = {
      description = "Makes the password of the keyring where there is none";
      path = [ pkgs.systemd ];
      serviceConfig = { Type = "oneshot"; ExecStart = makeKey; };
    };
    oo7-daemon = {
      requires = [ "oo7-key.service" ];
      after = [ "oo7-key.service" ];
      environment = { TOKIO_WORKER_THREADS = "1"; MALLOC_ARENA_MAX = "1"; };
      # The password on its input spares it the wait for a login helper.
      serviceConfig.ExecStart = [
        ""
        "${pkgs.runtimeShell} -c 'exec ${pkgs.oo7-server}/libexec/oo7-daemon --login < \"$CREDENTIALS_DIRECTORY/${credential}\"'"
      ];
    };
  };
}
