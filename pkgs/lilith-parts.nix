# Real Wall, Chronos, the black hole and the limbs: Rust, linked into the compositor as one archive.
{ rustPlatform, libglvnd }:
rustPlatform.buildRustPackage {
  pname = "lilith-parts";
  version = "1";
  src = ../src/native;
  cargoLock.lockFile = ../src/native/Cargo.lock;
  cargoBuildFlags = [ "-p" "lilith-parts" ];
  buildInputs = [ libglvnd ];
  doCheck = false;
  installPhase = ''
    runHook preInstall
    install -Dm644 "$(find target -name liblilith_parts.a -path '*release*' -not -path '*/deps/*' | head -n1)" $out/lib/liblilith_parts.a
    install -Dm644 -t $out/include real-wall/include/real_wall.h black-hole/include/black_hole.h \
      spatial/include/spatial.h limb/include/limb.h
    runHook postInstall
  '';
}
