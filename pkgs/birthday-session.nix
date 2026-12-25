# What the login starts: the first time on a clean home it puts the palette and the cursor in place.
{ lib, writeShellScript, runCommand, birthday-config, birthday, glib, gsettings-desktop-schemas, gtk3 }:
let
  # gsettings finds nothing without them.
  schemas = lib.concatMapStringsSep ":" (p: "${p}/share/gsettings-schemas/${p.name}") [ gsettings-desktop-schemas gtk3 ];
  start = writeShellScript "birthday-session" ''
    export XDG_DATA_DIRS="${schemas}''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
    conf=''${XDG_CONFIG_HOME:-$HOME/.config}/lilith cache=''${XDG_CACHE_HOME:-$HOME/.cache}/birthday
    mkdir -p "$conf" "$cache"
    [ -e "$conf/palette" ] || install -m644 ${birthday-config}/seed/palette "$conf/palette"
    [ -e "$cache/app-theme.json" ] || install -m644 ${birthday-config}/seed/app-theme.json "$cache/app-theme.json"
    if [ ! -e "$conf/parasite" ] && [ ! -e "''${XDG_STATE_HOME:-$HOME/.local/state}/birthday-parasite" ]; then
      # A cursor that fails must not keep anyone out.
      PATH=${lib.makeBinPath [ birthday glib ]}:$PATH ${birthday-config}/scripts/parasite.sh enable loop 24 || true
    fi
    exec ${birthday-config}/config/lilith/session.sh "$@"
  '';
in
runCommand "birthday-session" { passthru.providedSessions = [ "birthday" ]; } ''
  mkdir -p $out/share/wayland-sessions
  cat > $out/share/wayland-sessions/birthday.desktop << EOF
  [Desktop Entry]
  Name=Lilith (Birthday)
  Comment=Lilith infinite-canvas compositor with the Birthday shell
  Exec=${start}
  Type=Application
  DesktopNames=Lilith
  EOF
''
