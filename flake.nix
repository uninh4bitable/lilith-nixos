{
  description = "Lilith + Birthday on NixOS";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # Zen is not in nixpkgs.
    zen-browser = {
      url = "github:0xc000022070/zen-browser-flake";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.home-manager.follows = "";
    };
  };

  outputs = { self, nixpkgs, zen-browser }:
    let
      system = "x86_64-linux";
      # What install.sh wrote down about the machine it ran on. Not in git.
      machine = { user = "tool"; hostName = "nixos"; timeZone = null; }
        // nixpkgs.lib.optionalAttrs (builtins.pathExists ./hosts/pc/machine.nix) (import ./hosts/pc/machine.nix);
      inherit (machine) user;
      overlay = import ./pkgs;
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ overlay ];
        config.allowUnfree = true;
      };
      specialArgs = { inherit user machine zen-browser; };
    in
    {
      overlays.default = overlay;

      packages.${system} = {
        inherit (pkgs) lilith birthday birthday-config birthday-session birthday-cursor birthday-greeter
          gallant-raster-term nuvio discord-phoenix;
      };

      nixosConfigurations.pc = nixpkgs.lib.nixosSystem {
        inherit specialArgs;
        modules = [ { nixpkgs.pkgs = pkgs; } ./modules ./hosts/pc ];
      };

      # In virtual machines: the desktop from login to lock screen, and install.sh on a minimal one.
      checks.${system} = {
        desktop = import ./tests/desktop.nix { inherit pkgs specialArgs; };
        panels = import ./tests/panels.nix { inherit pkgs specialArgs; };
        mechanics = import ./tests/mechanics.nix { inherit pkgs specialArgs; };
        keyring = import ./tests/keyring.nix { inherit pkgs specialArgs; };
        apps = import ./tests/apps.nix { inherit pkgs specialArgs; };
        install = import ./tests/install.nix { inherit pkgs nixpkgs zen-browser; };
      };
    };
}
