# HP Victus 15-fa0xxx: i5-12450H with its iGPU on the panel, GTX 1650 Mobile asleep until it is asked for.
{ config, lib, pkgs, machine, ... }:
{
  # The disks, as the installation of this machine found them. install.sh puts it here; it is not in git.
  imports = lib.optional (builtins.pathExists ./hardware-configuration.nix) ./hardware-configuration.nix;

  networking.hostName = machine.hostName;
  time.timeZone = machine.timeZone;

  boot.loader = {
    # Few generations: each has a kernel on the EFI partition.
    systemd-boot = { enable = true; configurationLimit = 4; editor = false; };
    efi.canTouchEfiVariables = true;
    timeout = 3;
  };
  boot.initrd.availableKernelModules = [ "nvme" "xhci_pci" "usb_storage" "usbhid" "sd_mod" ];
  boot.initrd.kernelModules = [ "i915" ];
  boot.kernelModules = [ "kvm-intel" ];
  hardware.cpu.intel.updateMicrocode = true;
  nixpkgs.hostPlatform = "x86_64-linux";

  hardware.graphics.extraPackages = [ pkgs.intel-media-driver ];
  services.xserver.videoDrivers = [ "nvidia" ];
  hardware.nvidia = {
    open = true;
    modesetting.enable = true;
    nvidiaSettings = false;
    # Off while nothing uses it (what nvidia-rtd3.conf and 80-nvidia-runtime-pm.rules did).
    powerManagement.enable = true;
    powerManagement.finegrained = true;
    prime = {
      offload = { enable = true; enableOffloadCmd = true; offloadCmdMainProgram = "prime-run"; };
      intelBusId = "PCI:0@0:2:0";
      nvidiaBusId = "PCI:1@0:0:0";
    };
  };

  # The Redragon peripherals are set up through hidraw.
  services.udev.extraRules = ''
    SUBSYSTEM=="hidraw", ATTRS{idVendor}=="3554", MODE="0666"
  '';
}
