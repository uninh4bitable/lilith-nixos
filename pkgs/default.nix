# Only what nixpkgs does not have, or has without our patches.
final: prev: {
  lilith-wlroots = final.callPackage ./lilith-wlroots.nix { };
  lilith-fcft = final.callPackage ./lilith-fcft.nix { };
  lilith-parts = final.callPackage ./lilith-parts.nix { };
  lilith = final.callPackage ./lilith.nix { };
  birthday = final.callPackage ./birthday.nix { };
  birthday-config = final.callPackage ./birthday-config.nix { };
  birthday-session = final.callPackage ./birthday-session.nix { };
  birthday-cursor = final.callPackage ./birthday-cursor.nix { };
  birthday-greeter = final.callPackage ./birthday-greeter.nix { };
  gallant-raster-term = final.callPackage ./gallant.nix { };
  nuvio = final.callPackage ./nuvio.nix { };
  discord-phoenix = final.callPackage ./discord-phoenix.nix { };
}
