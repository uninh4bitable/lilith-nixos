# The machine that this is installed on. What only that one has stays out of git: its disks, its name, and in local/
# its drivers and devices.
{ lib, machine, ... }:
{
  # The disks, as the installation of this machine found them. install.sh puts it here.
  imports = lib.optional (builtins.pathExists ./hardware-configuration.nix) ./hardware-configuration.nix
    ++ lib.optional (builtins.pathExists ./local/default.nix) ./local;

  networking.hostName = machine.hostName;
  time.timeZone = machine.timeZone;

  boot.loader = {
    # Few generations: each has a kernel on the EFI partition.
    systemd-boot = { enable = true; configurationLimit = 4; editor = false; };
    efi.canTouchEfiVariables = true;
    timeout = 3;
  };
  boot.initrd.availableKernelModules = [ "nvme" "xhci_pci" "usb_storage" "usbhid" "sd_mod" ];
  nixpkgs.hostPlatform = "x86_64-linux";
}
