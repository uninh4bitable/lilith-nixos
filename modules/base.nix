# The system under the desktop. Nothing here that the desktop does not need.
{ lib, pkgs, user, ... }:
{
  nix = {
    settings = {
      experimental-features = [ "nix-command" "flakes" ];
      auto-optimise-store = true;
      trusted-users = [ "@wheel" ];
    };
    gc = { automatic = true; dates = "weekly"; options = "--delete-older-than 14d"; };
    channel.enable = false;
  };
  # A generation that is gone leaves the boot menu too, not only the store.
  systemd.services.nix-gc.postStart = "/nix/var/nix/profiles/system/bin/switch-to-configuration boot";

  # What NixOS adds by itself and nobody here uses.
  environment.defaultPackages = [ ];
  documentation = { nixos.enable = false; doc.enable = false; info.enable = false; };
  programs.command-not-found.enable = false;
  services.speechd.enable = false;
  boot.enableContainers = false;
  xdg.sounds.enable = false;

  boot.kernelPackages = pkgs.linuxPackages_zen;
  boot.kernelParams = [ "quiet" "zswap.enabled=0" ];
  # NixOS adds a loglevel of its own after these, and the last one counts.
  boot.consoleLogLevel = lib.mkDefault 3;
  zramSwap = { enable = true; algorithm = "zstd"; memoryMax = 4 * 1024 * 1024 * 1024; priority = 100; };

  networking.networkmanager.enable = true;
  # Nothing waits for the network at boot.
  systemd.services.NetworkManager-wait-online.enable = false;
  # Nor for NetworkManager to find its devices, which holds back the login screen: that it runs is enough.
  systemd.services.NetworkManager.serviceConfig.Type = "exec";
  hardware.bluetooth.enable = true;
  hardware.enableRedistributableFirmware = true;

  services.dbus.implementation = "broker";
  services.upower.enable = true;
  services.power-profiles-daemon.enable = true;
  security.polkit.enable = true;

  services.pipewire = {
    enable = true;
    alsa.enable = true;
    pulse.enable = true;
    wireplumber.enable = true;
  };
  services.pulseaudio.enable = false;
  # Lets the threads that carry the sound run before everything else: without it a busy processor is heard.
  security.rtkit.enable = true;

  i18n.defaultLocale = "en_US.UTF-8";
  console.keyMap = "us";

  users.users.${user} = {
    isNormalUser = true;
    uid = 1000;
    extraGroups = [ "wheel" "networkmanager" "gamemode" ];
    shell = pkgs.zsh;
  };

  system.stateVersion = "27.05";
}
