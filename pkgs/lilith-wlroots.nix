# wlroots 0.19 with our patches. They change its ABI: only Lilith may link to it.
{ lib, wlroots_0_19 }:
assert lib.assertMsg (wlroots_0_19.version == "0.19.3")
  "the patches in src/compositor/wlroots are for wlroots 0.19.3, nixpkgs has ${wlroots_0_19.version}";
wlroots_0_19.overrideAttrs (old: {
  pname = "lilith-wlroots";
  # As in the Arch build: DRM and libinput only, no nested X11 backend, no examples.
  outputs = [ "out" ];
  postFixup = "";
  mesonFlags = (old.mesonFlags or [ ]) ++ [
    "-Dexamples=false" "-Dbackends=drm,libinput" "-Drenderers=gles2,vulkan" "-Dallocators=gbm"
    "-Dsession=enabled" "-Dcolor-management=enabled"
  ];
  patches = (old.patches or [ ]) ++ import ./patches.nix { inherit lib; } ../src/compositor/wlroots/patches;
})
