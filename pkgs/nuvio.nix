# Nuvio ships its own Java and unpacks native libraries at run time, which look for the usual /usr/lib:
# it gets one of its own (buildFHSEnv).
{ lib, stdenvNoCC, fetchurl, dpkg, buildFHSEnv }:
let
  version = "0.1.45-beta";
  app = stdenvNoCC.mkDerivation {
    pname = "nuvio-unwrapped";
    inherit version;
    src = fetchurl {
      url = "https://github.com/NuvioMedia/NuvioDesktop/releases/download/${version}/Nuvio-Linux-x86_64-${version}.deb";
      hash = "sha256-P45sCII6v7EpXZ0F6siwS6gW6KDOqD3bTsC8Ujt/zj8=";
    };
    nativeBuildInputs = [ dpkg ];
    dontBuild = true;
    dontFixup = true;
    installPhase = "mkdir -p $out && cp -r opt usr $out/";
  };
in
buildFHSEnv {
  pname = "nuvio";
  inherit version;
  # The player (libplayer_bridge.so) needs GTK 3, Cairo, WebKit and mpv; SDL2 is for game controllers.
  targetPkgs = p: with p; [
    gtk3 cairo pango gdk-pixbuf SDL2
    alsa-lib brotli bzip2 expat fontconfig freetype glib glib-networking libGL libbsd libpng
    libx11 libxcomposite libxext libxi libxrender libxtst mpv-unwrapped stdenv.cc.cc.lib webkitgtk_4_1 xdg-utils zlib
    gst_all_1.gstreamer gst_all_1.gst-plugins-base gst_all_1.gst-plugins-good gst_all_1.gst-libav
  ];
  runScript = "${app}/opt/nuvio/bin/Nuvio";
  extraInstallCommands = ''
    mkdir -p $out/share/applications $out/share/icons/hicolor/512x512/apps
    cp ${app}/opt/nuvio/lib/Nuvio.png $out/share/icons/hicolor/512x512/apps/nuvio.png
    sed -E 's|^Exec=[^ ]+|Exec=nuvio|; s|^Icon=.*|Icon=nuvio|' ${app}/usr/share/applications/nuvio.desktop > $out/share/applications/nuvio.desktop
  '';
  meta = { license = lib.licenses.gpl3Plus; mainProgram = "nuvio"; platforms = [ "x86_64-linux" ]; };
}
