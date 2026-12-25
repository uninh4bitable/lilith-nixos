# The Birthday shell and its helpers.
{ lib, rustPlatform, pkg-config, libpulseaudio, sqlite, pam, dbus, libxkbcommon, libglvnd, python3 }:
let
  programs = [ "birthday-shell" "birthday-display" "birthday-idle" "birthday-caffeine" "birthday-audio"
    "birthday-parasite" "birthdayctl" "lilithctl" ];
in
rustPlatform.buildRustPackage {
  pname = "birthday";
  version = "1";
  # The shell takes its default settings and key list from config/ at compile time.
  src = lib.fileset.toSource {
    root = ../src;
    fileset = lib.fileset.unions [ ../src/native ../src/config/birthday/shell ];
  };
  sourceRoot = "source/native";
  cargoLock.lockFile = ../src/native/Cargo.lock;
  cargoBuildFlags = lib.concatMap (p: [ "-p" p ]) programs;
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libpulseaudio sqlite pam dbus libxkbcommon libglvnd ];
  # Paths that only exist on Arch.
  postPatch = ''
    substituteInPlace birthday-shell/src/capture.rs --replace-fail /usr/bin/python3 ${python3}/bin/python3
    # The lock screen loads PAM at run time, by a name that only /usr/lib answers to: without this it never locks.
    substituteInPlace birthday-shell/src/pam.rs --replace-fail 'c"libpam.so.0"' 'c"${lib.getLib pam}/lib/libpam.so.0"'
    substituteInPlace birthday-shell/src/tray.rs \
      --replace-fail /usr/share/icons /run/current-system/sw/share/icons \
      --replace-fail /usr/share/pixmaps /run/current-system/sw/share/pixmaps
  '';
  doCheck = false;
  postInstall = "rm -rf $out/lib";
  meta = { license = lib.licenses.mit; mainProgram = "birthday-shell"; platforms = [ "x86_64-linux" ]; };
}
