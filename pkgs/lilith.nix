# Lilith: upstream at a pinned commit, our patches, our config (same steps as scripts/lilith/build.sh
# of the Arch repository).
{ lib, stdenv, fetchFromGitHub, pkg-config, wayland-scanner, wayland, wayland-protocols, libxkbcommon
, libinput, libdrm, pixman, libglvnd, libxcb, libxcb-wm, lilith-wlroots, lilith-fcft, lilith-parts, tllist }:
stdenv.mkDerivation {
  pname = "lilith";
  version = "1-rofacale";
  src = fetchFromGitHub {
    owner = "ohto121";
    repo = "lilith";
    rev = "4acbf2871316dce751a5448ea799953bf0bd3ad8";
    hash = "sha256-4t72pMfCoZeRrSKhUrUngAkizQpyyD50o1FhG04R9V4=";
  };
  patches = import ./patches.nix { inherit lib; } ../src/compositor/lilith/patches;
  postPatch = ''
    cp ${../src/compositor/lilith/config.h} config.h
    cp ${../src/compositor/lilith/config}/*.h config/
    cp ${lilith-parts}/lib/liblilith_parts.a ${lilith-parts}/include/*.h .
  '';
  strictDeps = true;
  nativeBuildInputs = [ pkg-config wayland-scanner ];
  buildInputs = [
    wayland wayland-protocols libxkbcommon libinput libdrm pixman libglvnd libxcb libxcb-wm
    lilith-wlroots lilith-fcft tllist
  ];
  enableParallelBuilding = true;
  makeFlags = [ "PREFIX=${placeholder "out"}" "CC=${stdenv.cc.targetPrefix}cc" "WAYLAND_SCANNER=wayland-scanner" ];
  preBuild = ''makeFlagsArray+=(CFLAGS="-O2 -pipe")'';
  # The session entry is ours (modules/desktop.nix), not upstream's.
  postInstall = "rm -rf $out/share/wayland-sessions";
  meta = { license = lib.licenses.gpl3Plus; mainProgram = "lilith"; platforms = [ "x86_64-linux" ]; };
}
