# Discord Phoenix, Discord's own native client. nixpkgs has only the one on Chromium, whose switch to this one needs an
# updater that cannot write to the store. After nixpkgs' open pull request 600743 (MIT): when that is merged, this can go.
# A newer one: pkgs/discord-phoenix-update.sh.
{ lib, stdenvNoCC, fetchurl, brotli, buildFHSEnv, makeDesktopItem, dconf }:
let
  source = lib.importJSON ./discord-phoenix.json;
  inherit (source) version;
  app = stdenvNoCC.mkDerivation {
    pname = "discord-phoenix-unwrapped";
    inherit version;
    src = fetchurl { inherit (source) url hash; };
    nativeBuildInputs = [ brotli ];
    dontUnpack = true;
    dontBuild = true;
    dontFixup = true;
    # Some releases call the program Discord.
    installPhase = ''
      mkdir -p $out
      brotli -dc $src | tar -xf - --strip-components=1 -C $out files
      [ -x $out/bin/discord-phoenix ] || { test -x $out/bin/Discord && ln -s Discord $out/bin/discord-phoenix; }
    '';
  };
  # The name under which its windows appear.
  appId = "com.discord.libdiscord";
  desktopItem = makeDesktopItem {
    name = appId;
    desktopName = "Discord Phoenix";
    genericName = "Instant Messenger";
    exec = "discord-phoenix %u";
    icon = "discord";
    mimeTypes = [ "x-scheme-handler/discord" ];
    startupWMClass = appId;
    categories = [ "Network" "InstantMessaging" ];
  };
  # What of the system it has to see through its own /usr.
  shared = [ "cursors" "fonts" "hunspell" "icons" ];
in
buildFHSEnv {
  pname = "discord-phoenix";
  inherit version;
  targetPkgs = p: with p; [
    # linked
    alsa-lib at-spi2-core cairo cups.lib dbus.lib expat libgbm libx11 libxcomposite libxdamage libxext libxfixes
    libxkbcommon libxrandr nspr nss pango systemdLibs stdenv.cc.cc.lib
    # opened at run time, by the client, its media process and its web views
    curl.out fontconfig gdk-pixbuf glib gst_all_1.gstreamer gst_all_1.gst-plugins-base gst_all_1.gst-plugins-bad gtk3
    krb5.lib libglvnd libpulseaudio libva libxcb libxcursor pciutils pipewire speechd-minimal vulkan-loader wayland
    glib-networking gst_all_1.gst-libav gst_all_1.gst-plugins-good
    # data and helpers
    xdg-utils zenity gsettings-desktop-schemas mesa shared-mime-info tzdata.out xkeyboard-config
  ];
  runScript = "${app}/bin/discord-phoenix";
  profile = ''
    # It reads only the first link of the time zone.
    if [[ -L /.host-etc/localtime ]]; then ln -sfn "$(readlink /.host-etc/localtime)" /etc/localtime; fi
    export TZDIR=/usr/share/zoneinfo
    export GIO_EXTRA_MODULES=${dconf.lib}/lib/gio/modules:/usr/lib/gio/modules''${GIO_EXTRA_MODULES:+:$GIO_EXTRA_MODULES}
  '';
  extraBuildCommands = "for dir in ${toString shared}; do mkdir -p $out/usr/share/$dir; done";
  extraBwrapArgs = map (dir: "--ro-bind-try /run/current-system/sw/share/${dir} /usr/share/${dir}") shared;
  extraInstallCommands = "mkdir -p $out/share && ln -s ${desktopItem}/share/applications $out/share/applications";
  passthru = { inherit app; };
  meta = { license = lib.licenses.unfree; mainProgram = "discord-phoenix"; platforms = [ "x86_64-linux" ]; };
}
